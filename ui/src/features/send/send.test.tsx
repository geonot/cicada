import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  AdapterProvider,
  WasmCoreAdapter,
  WebPlatformAdapter,
  type ClipboardAdapter,
  type FetchFn,
  type Network,
  type PlatformAdapter,
  type PrefsStorage,
  type QrAdapter,
} from "../../adapters";
import { App } from "../../App";
import { I18nProvider } from "../../i18n";
import { WalletProvider, walletFingerprint } from "../../wallet";
import { DEFAULT_ENDPOINTS, DEFAULT_RELAYER_URL, NETWORKS } from "../home/networks";
import { txHistoryPrefKey } from "./tracker";

const WASM_BYTES = new Uint8Array(
  readFileSync(resolve(process.cwd(), "../packages/wasm/pkg/cicada_wasm_bg.wasm")),
);

const PHRASE_A =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const PHRASE_B = "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong";
const VAULT_PASSPHRASE = "correct horse battery staple";

const RECIPIENT_EVM = "0x1111111111111111111111111111111111111111";
const RECIPIENT_SOL = "11111111111111111111111111111111";
const RECIPIENT_BTC = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";

const TX_HASH_EVM = `0x${"ab".repeat(32)}`;
const TX_HASH_GASLESS = `0x${"cd".repeat(32)}`;

class MemoryPrefs implements PrefsStorage {
  readonly store = new Map<string, string>();
  async get(key: string): Promise<string | null> {
    return this.store.get(key) ?? null;
  }
  async set(key: string, value: string): Promise<void> {
    this.store.set(key, value);
  }
  async delete(key: string): Promise<void> {
    this.store.delete(key);
  }
}

interface Gate {
  promise: Promise<undefined>;
  resolve(): void;
}

function createGate(): Gate {
  let resolveFn!: (value: undefined) => void;
  const promise = new Promise<undefined>((res) => {
    resolveFn = res;
  });
  return {
    promise,
    resolve: () => resolveFn(undefined),
  };
}

interface RpcRequestBody {
  id: string;
  method: string;
  params?: unknown[];
}

interface MockRpcConfig {
  tokens?: Record<string, { units: string; frozen?: boolean }>;
  native?: Partial<Record<Network, string>>;
  /** Base fee per gas (wei hex) per EVM network — can be mutated mid-test to simulate re-quote. */
  baseFeeHex?: Partial<Record<Network, string>>;
  tipHex?: Partial<Record<Network, string>>;
  gasEstimateHex?: string;
  nonceHex?: string;
  /** Optional gate that pauses eth_sendRawTransaction / relayer submission. */
  broadcastGate?: Gate;
  /** Sequence of EVM receipt responses per tx hash; last item repeats. */
  receipts?: Record<string, (null | { status: string; blockNumber: string })[]>;
  /** Custom tx hash returned by on-chain broadcast. */
  broadcastTxHash?: string;
  /** Custom tx hash returned by relayer. */
  relayerTxHash?: string;
}

function hexUint256(decimalStr: string): string {
  return `0x${BigInt(decimalStr).toString(16).padStart(64, "0")}`;
}

function hexQuantity(decimalStr: string): string {
  return `0x${BigInt(decimalStr).toString(16)}`;
}

function networkForUrl(url: string): Network | null {
  for (const net of NETWORKS) {
    const base = DEFAULT_ENDPOINTS[net].replace(/\/$/, "");
    if (url === base || url.startsWith(`${base}/`)) {
      return net;
    }
  }
  return null;
}

function createMockNetwork(config: MockRpcConfig) {
  let broadcastCalls = 0;
  let relayerCalls = 0;
  let statusCalls = 0;
  const relayerPayloads: unknown[] = [];
  const receiptCursor = new Map<string, number>();

  const fetchImpl: FetchFn = async (input, init) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;

    if (url === DEFAULT_RELAYER_URL) {
      relayerCalls += 1;
      if (config.broadcastGate) {
        await config.broadcastGate.promise;
      }
      const payload = typeof init?.body === "string" ? JSON.parse(init.body) : null;
      relayerPayloads.push(payload);
      return new Response(
        JSON.stringify({ txid: config.relayerTxHash ?? TX_HASH_GASLESS }),
        { status: 200, headers: { "content-type": "application/json" } },
      );
    }

    const network = networkForUrl(url);
    if (!network) {
      throw new Error(`Unexpected RPC URL: ${url}`);
    }

    const rawBody = typeof init?.body === "string" ? init.body : "[]";
    const parsed: RpcRequestBody | RpcRequestBody[] = JSON.parse(rawBody);
    const isBatch = Array.isArray(parsed);
    const requests = isBatch ? parsed : [parsed];

    const responses: unknown[] = [];
    for (const req of requests) {
      if (req.id.startsWith("bal:")) {
        const tokenId = req.id.slice("bal:".length);
        const entry = config.tokens?.[tokenId];
        if (network === "solana") {
          const mint = (req.params?.[1] as { mint?: string } | undefined)?.mint ?? "";
          if (!entry || BigInt(entry.units) === 0n) {
            responses.push({ jsonrpc: "2.0", id: req.id, result: { value: [] } });
          } else {
            responses.push({
              jsonrpc: "2.0",
              id: req.id,
              result: {
                value: [
                  {
                    account: {
                      data: {
                        parsed: {
                          info: {
                            mint,
                            state: entry.frozen ? "frozen" : "initialized",
                            tokenAmount: { amount: entry.units },
                          },
                        },
                      },
                    },
                  },
                ],
              },
            });
          }
          continue;
        }
        responses.push({
          jsonrpc: "2.0",
          id: req.id,
          result: hexUint256(entry?.units ?? "0"),
        });
        continue;
      }

      if (req.id.startsWith("native:")) {
        const rawNative = config.native?.[network] ?? "0";
        if (network === "solana") {
          responses.push({ jsonrpc: "2.0", id: req.id, result: { value: Number(rawNative) } });
        } else {
          responses.push({ jsonrpc: "2.0", id: req.id, result: hexQuantity(rawNative) });
        }
        continue;
      }

      if (req.id.startsWith("nonce:")) {
        responses.push({ jsonrpc: "2.0", id: req.id, result: config.nonceHex ?? "0x5" });
        continue;
      }

      if (req.id.startsWith("block:")) {
        const baseFee = config.baseFeeHex?.[network] ?? "0x3b9aca00"; // 1 gwei
        responses.push({
          jsonrpc: "2.0",
          id: req.id,
          result: { baseFeePerGas: baseFee },
        });
        continue;
      }

      if (req.id.startsWith("tip:")) {
        const tip = config.tipHex?.[network] ?? "0x3b9aca00"; // 1 gwei
        responses.push({ jsonrpc: "2.0", id: req.id, result: tip });
        continue;
      }

      if (req.id.startsWith("gas:")) {
        responses.push({ jsonrpc: "2.0", id: req.id, result: config.gasEstimateHex ?? "0xc350" }); // 50,000 gas
        continue;
      }

      if (req.id.startsWith("send:")) {
        broadcastCalls += 1;
        if (config.broadcastGate) {
          await config.broadcastGate.promise;
        }
        responses.push({
          jsonrpc: "2.0",
          id: req.id,
          result: config.broadcastTxHash ?? TX_HASH_EVM,
        });
        continue;
      }

      if (req.id.startsWith("status:")) {
        statusCalls += 1;
        const txHash = (req.params?.[0] as string | undefined) ?? "";
        const seq = config.receipts?.[txHash];
        if (!seq || seq.length === 0) {
          responses.push({ jsonrpc: "2.0", id: req.id, result: null });
        } else {
          const idx = receiptCursor.get(txHash) ?? 0;
          const item = seq[Math.min(idx, seq.length - 1)] ?? null;
          receiptCursor.set(txHash, idx + 1);
          responses.push({ jsonrpc: "2.0", id: req.id, result: item });
        }
        continue;
      }

      responses.push({
        jsonrpc: "2.0",
        id: req.id,
        error: { code: -32601, message: `Unhandled RPC id ${req.id}` },
      });
    }

    return new Response(JSON.stringify(isBatch ? responses : responses[0]), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  };

  return {
    fetchImpl,
    get broadcastCalls() {
      return broadcastCalls;
    },
    get relayerCalls() {
      return relayerCalls;
    },
    get statusCalls() {
      return statusCalls;
    },
    relayerPayloads,
  };
}

function createPlatform(
  fetchImpl: FetchFn,
  prefs: PrefsStorage,
  options?: {
    indexedDb?: IDBFactory;
    dbName?: string;
    clipboardText?: string;
    qrText?: string | null;
  },
): PlatformAdapter {
  const base = new WebPlatformAdapter({
    indexedDb: options?.indexedDb ?? new IDBFactory(),
    dbName: options?.dbName ?? `cicada-send-${Math.random().toString(36).slice(2)}`,
    prefs,
    fetch: fetchImpl,
  });

  const clipboard: ClipboardAdapter = {
    async writeText() {},
    async readText() {
      return options?.clipboardText ?? "";
    },
  };

  const qr: QrAdapter = {
    async canScan() {
      return options?.qrText !== undefined;
    },
    async scan() {
      return options?.qrText ?? null;
    },
  };

  return {
    kind: base.kind,
    storage: base.storage,
    prefs: base.prefs,
    biometrics: base.biometrics,
    deepLinks: base.deepLinks,
    fetch: base.fetch,
    clipboard,
    qr,
  };
}

async function seedUnlockedWallet(
  phrase: string,
  fetchImpl: FetchFn,
  prefs: PrefsStorage,
  platformOptions?: {
    indexedDb?: IDBFactory;
    dbName?: string;
    clipboardText?: string;
    qrText?: string | null;
  },
) {
  const core = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
  await core.initialize();
  await core.restore(phrase);
  const sealed = await core.seal(VAULT_PASSPHRASE, "mobile");

  const platform = createPlatform(fetchImpl, prefs, platformOptions);
  await platform.storage.setVault(sealed);
  const walletId = await walletFingerprint(await core.address("eth"));
  return { core, platform, walletId };
}

function renderApp(core: WasmCoreAdapter, platform: PlatformAdapter, autoLockMs = 60_000) {
  return render(
    <I18nProvider locale="en">
      <AdapterProvider core={core} platform={platform}>
        <WalletProvider initialAutoLockMs={autoLockMs} initialBackupVerified={true}>
          <App />
        </WalletProvider>
      </AdapterProvider>
    </I18nProvider>,
  );
}

async function openSendFromHome(expectedBalance: string) {
  await waitFor(() => {
    expect(screen.getByTestId("usd-total").textContent).toBe(expectedBalance);
  });
  fireEvent.click(screen.getByTestId("home-send"));
  expect(screen.getByTestId("send-entry")).toBeTruthy();
}

afterEach(() => {
  cleanup();
  window.localStorage.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("Send dollars: recipient, amount, plan, confirm, re-auth, sign, submit, track", () => {
  it("completes the happy path: recipient -> amount -> plan -> confirm -> re-auth -> sign -> submit -> pending -> confirmed", async () => {
    const net = createMockNetwork({
      tokens: { "ethereum:usdt": { units: "25000000" } }, // $25.00 USDT (non-gasless on-chain)
      native: { ethereum: "100000000000000000" }, // 0.1 ETH
      receipts: {
        [TX_HASH_EVM]: [null, { status: "0x1", blockNumber: "0x100" }],
      },
    });
    const prefs = new MemoryPrefs();
    const { core, platform, walletId } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    renderApp(core, platform);

    await openSendFromHome("$25.00");

    // Enter recipient and amount
    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    // Confirm screen displays exact recipient, amount, network, fee in USD + native units, and total
    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    expect(screen.getByTestId("confirm-recipient").textContent).toBe(RECIPIENT_EVM);
    expect(screen.getByTestId("confirm-amount").textContent).toBe("$10.00");
    expect(screen.getByTestId("confirm-networks").textContent).toContain("Ethereum");
    expect(screen.getByTestId("confirm-fee").textContent).toContain("ETH");
    expect(screen.getByTestId("confirm-fee").textContent).toContain("$");
    expect(screen.getByTestId("confirm-total").textContent).toContain("$10.");

    // Signing is a separate explicit step after confirm — zero broadcasts so far
    expect(net.broadcastCalls).toBe(0);
    fireEvent.click(screen.getByTestId("confirm-proceed"));

    // Re-auth screen
    expect(screen.getByTestId("send-reauth")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    // Submitted and initially pending
    await waitFor(() => {
      expect(screen.getByTestId("send-track")).toBeTruthy();
    });
    expect(net.broadcastCalls).toBe(1);
    expect(screen.getByTestId("tracked-transfers").textContent).toContain(TX_HASH_EVM);
    expect(screen.getByTestId("tx-status-badge").textContent).toBe("Pending");

    // Poll transitions pending -> confirmed
    fireEvent.click(screen.getByRole("button", { name: "Check status" }));
    await waitFor(() => {
      expect(screen.getByTestId("tx-status-badge").textContent).toBe("Confirmed");
    });
    expect(screen.getByTestId("tracked-transfers").textContent).toContain("Block #256");

    // Non-secret history persisted via PlatformAdapter.prefs, never raw localStorage
    const storedHistory = await prefs.get(txHistoryPrefKey(walletId));
    expect(storedHistory).toContain(TX_HASH_EVM);
    expect(storedHistory).not.toContain(VAULT_PASSPHRASE);
    expect(storedHistory).not.toContain(PHRASE_A);
    expect(window.localStorage.length).toBe(0);

    await core.lock();
  });

  it("supports single-leg gasless transfer via pasted/scanned cicada:pay URI without auto-submitting", async () => {
    const net = createMockNetwork({
      tokens: { "base:usdc": { units: "30000000" } }, // $30.00 gasless USDC on Base
      receipts: {
        [TX_HASH_GASLESS]: [{ status: "0x1", blockNumber: "0x20" }],
      },
    });
    const prefs = new MemoryPrefs();

    // Generate a real signed cicada:pay URI from a recipient wallet
    const recipientCore = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
    await recipientCore.initialize();
    await recipientCore.restore(PHRASE_B);
    const recipientEvm = await recipientCore.address("eth");
    const payUri = await recipientCore.createPayRequest({
      rails: [{ network: "evm", address: recipientEvm }],
      amount: "12.50",
      name: "Alice",
      memo: "Lunch",
    });
    await recipientCore.lock();

    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs, {
      clipboardText: payUri,
      qrText: payUri,
    });
    renderApp(core, platform);

    await openSendFromHome("$30.00");

    // Paste from PlatformAdapter.clipboard — prefills amount/preview, never auto-submits
    fireEvent.click(screen.getByRole("button", { name: "Paste" }));
    await waitFor(() => {
      expect(screen.getByTestId("pay-request-preview").textContent).toContain("Alice");
    });
    expect((screen.getByLabelText("Amount (USD)") as HTMLInputElement).value).toBe("12.50");
    expect(screen.queryByTestId("send-confirm")).toBeNull();
    expect(net.relayerCalls).toBe(0);

    // Clear and test Scan QR via PlatformAdapter.qr — also never auto-submits
    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: "" } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Scan QR" }));
    await waitFor(() => {
      expect((screen.getByLabelText("Amount (USD)") as HTMLInputElement).value).toBe("12.50");
    });
    expect(screen.queryByTestId("send-confirm")).toBeNull();

    // Proceed to Confirm — single gasless leg with $0.00 fee
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));
    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    expect(screen.getByTestId("confirm-recipient").textContent).toContain("Alice");
    expect(screen.getByTestId("confirm-recipient").textContent).toContain(recipientEvm);
    expect(screen.getByTestId("confirm-fee").textContent).toContain("Gasless");
    expect(screen.getByTestId("confirm-total").textContent).toBe("$12.50");

    // Confirm -> re-auth -> signUsdAuthorization -> relayer POST -> confirmed
    fireEvent.click(screen.getByTestId("confirm-proceed"));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    await waitFor(() => {
      expect(screen.getByTestId("tx-status-badge").textContent).toBe("Confirmed");
    });
    expect(net.relayerCalls).toBe(1);
    expect(net.broadcastCalls).toBe(0);
    expect(net.relayerPayloads[0]).toMatchObject({ token: "base:usdc" });

    await core.lock();
  });

  it("executes a multi-leg mixed send (gasless Base USDC + on-chain Ethereum USDT)", async () => {
    const net = createMockNetwork({
      tokens: {
        "base:usdc": { units: "6000000" }, // $6.00 gasless
        "ethereum:usdt": { units: "8000000" }, // $8.00 on-chain
      },
      native: { ethereum: "100000000000000000" }, // 0.1 ETH
      receipts: {
        [TX_HASH_GASLESS]: [{ status: "0x1", blockNumber: "0x10" }],
        [TX_HASH_EVM]: [{ status: "0x1", blockNumber: "0x11" }],
      },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    renderApp(core, platform);

    await openSendFromHome("$14.00");

    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    const legsBox = screen.getByTestId("confirm-legs").textContent ?? "";
    expect(legsBox).toContain("base:usdc");
    expect(legsBox).toContain("Gasless");
    expect(legsBox).toContain("ethereum:usdt");
    expect(legsBox).toContain("ETH");

    fireEvent.click(screen.getByTestId("confirm-proceed"));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    await waitFor(() => {
      const badges = screen.getAllByTestId("tx-status-badge");
      expect(badges).toHaveLength(2);
      expect(badges.every((b) => b.textContent === "Confirmed")).toBe(true);
    });
    expect(net.relayerCalls).toBe(1);
    expect(net.broadcastCalls).toBe(1);

    await core.lock();
  });

  it("rejects invalid addresses, wrong-network addresses, and unsupported chains", async () => {
    const net = createMockNetwork({
      tokens: { "base:usdc": { units: "20000000" } },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    renderApp(core, platform);

    await openSendFromHome("$20.00");

    const recipientField = screen.getByLabelText("Recipient");
    const networkSelect = screen.getByLabelText("Recipient network");
    const amountField = screen.getByLabelText("Amount (USD)");
    const reviewBtn = screen.getByRole("button", { name: "Review send" });

    fireEvent.change(amountField, { target: { value: "5.00" } });

    // 1. Invalid address
    fireEvent.change(recipientField, { target: { value: "not-a-valid-address" } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("invalid_address");
    });

    // 2. Wrong network: Solana address when EVM network is selected
    fireEvent.change(networkSelect, { target: { value: "evm" } });
    fireEvent.change(recipientField, { target: { value: RECIPIENT_SOL } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.getAttribute("data-error-code")).toBe("wrong_network");
      expect(alert.textContent).toContain("Solana");
      expect(alert.textContent).toContain("EVM");
    });

    // 3. Unsupported chain: Bitcoin address in Auto-detect mode
    fireEvent.change(networkSelect, { target: { value: "auto" } });
    fireEvent.change(recipientField, { target: { value: RECIPIENT_BTC } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.getAttribute("data-error-code")).toBe("unsupported_chain");
      expect(alert.textContent).toContain("Bitcoin");
    });

    expect(screen.queryByTestId("send-confirm")).toBeNull();
    await core.lock();
  });

  it("rejects float-precision traps (0.1+0.2), too many decimals, negatives, zero, NaN, and exponents, while preserving exact decimal arithmetic", async () => {
    const net = createMockNetwork({
      tokens: {
        "base:usdc": { units: "100000" }, // $0.10
        "arbitrum:usdc": { units: "200000" }, // $0.20
      },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    const diagnoseSpy = vi.spyOn(core, "diagnoseSend");
    renderApp(core, platform);

    await openSendFromHome("$0.30");

    const recipientField = screen.getByLabelText("Recipient");
    const amountField = screen.getByLabelText("Amount (USD)");
    const reviewBtn = screen.getByRole("button", { name: "Review send" });
    fireEvent.change(recipientField, { target: { value: RECIPIENT_EVM } });

    const invalidAmounts = ["0.1+0.2", "1.1234567", "-5", "0", "0.00", "NaN", "1e2", "Infinity"];
    for (const bad of invalidAmounts) {
      fireEvent.change(amountField, { target: { value: bad } });
      fireEvent.click(reviewBtn);
      await waitFor(() => {
        expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("invalid_amount");
      });
    }
    expect(diagnoseSpy).not.toHaveBeenCalled();

    // Exact decimal sum ($0.10 + $0.20 = $0.30 without IEEE-754 drift 0.30000000000000004)
    fireEvent.change(amountField, { target: { value: "0.30" } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    expect(screen.getByTestId("confirm-amount").textContent).toBe("$0.30");
    expect(screen.getByTestId("confirm-total").textContent).toBe("$0.30");
    expect(diagnoseSpy).toHaveBeenCalledTimes(1);

    await core.lock();
  });

  it("shows shortfall and gas diagnosis for frozen/insufficient funds and missing gas, blocking sign", async () => {
    const net = createMockNetwork({
      tokens: {
        "base:usdc": { units: "5000000" }, // $5.00 spendable
        "ethereum:usdt": { units: "20000000" }, // $20.00 blocked on gas (no Ethereum ETH)
        "solana:usdc": { units: "50000000", frozen: true }, // $50.00 frozen (unspendable)
      },
      native: {}, // zero gas anywhere
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    renderApp(core, platform);

    await openSendFromHome("$25.00");

    const recipientField = screen.getByLabelText("Recipient");
    const amountField = screen.getByLabelText("Amount (USD)");
    const reviewBtn = screen.getByRole("button", { name: "Review send" });

    // 1. Needs gas on Ethereum ($5 gasless available, $20 on Ethereum needs ETH gas)
    fireEvent.change(recipientField, { target: { value: RECIPIENT_EVM } });
    fireEvent.change(amountField, { target: { value: "15.00" } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      const diag = screen.getByTestId("send-diagnosis");
      expect(diag.getAttribute("data-diagnosis-reason")).toBe("needs_gas");
      expect(diag.textContent).toContain("Ethereum");
      expect(diag.textContent).toContain("ETH");
    });
    expect(screen.queryByTestId("send-confirm")).toBeNull();

    // 2. Frozen $50.00 Solana USDC is NOT spendable — asking for $30.00 gives insufficient_funds
    fireEvent.change(amountField, { target: { value: "30.00" } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      const diag = screen.getByTestId("send-diagnosis");
      expect(diag.getAttribute("data-diagnosis-reason")).toBe("insufficient_funds");
    });
    expect(screen.queryByTestId("send-confirm")).toBeNull();

    // 3. Sending to Solana fails with insufficient_funds/no_shared_rail (frozen Solana USDC excluded)
    fireEvent.change(recipientField, { target: { value: RECIPIENT_SOL } });
    fireEvent.change(amountField, { target: { value: "5.00" } });
    fireEvent.click(reviewBtn);
    await waitFor(() => {
      const diag = screen.getByTestId("send-diagnosis");
      expect(diag.getAttribute("data-diagnosis-reason")).toBe("no_shared_rail");
    });
    expect(screen.queryByTestId("send-confirm")).toBeNull();

    await core.lock();
  });

  it("rejects wrong passphrase at re-auth with bad_passphrase, performing zero sign and zero broadcast calls", async () => {
    const net = createMockNetwork({
      tokens: { "ethereum:usdt": { units: "20000000" } },
      native: { ethereum: "100000000000000000" },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    const signTxSpy = vi.spyOn(core, "signTransaction");
    const signAuthSpy = vi.spyOn(core, "signUsdAuthorization");
    renderApp(core, platform);

    await openSendFromHome("$20.00");

    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    fireEvent.click(screen.getByTestId("confirm-proceed"));

    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: "wrong passphrase" } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    await waitFor(() => {
      expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("bad_passphrase");
    });
    expect(signTxSpy).not.toHaveBeenCalled();
    expect(signAuthSpy).not.toHaveBeenCalled();
    expect(net.broadcastCalls).toBe(0);
    expect(net.relayerCalls).toBe(0);

    await core.lock();
  });

  it("enforces idempotency on double-click / double-submit: broadcasts at most once", async () => {
    const broadcastGate = createGate();
    const net = createMockNetwork({
      tokens: { "ethereum:usdt": { units: "20000000" } },
      native: { ethereum: "100000000000000000" },
      broadcastGate,
      receipts: {
        [TX_HASH_EVM]: [{ status: "0x1", blockNumber: "0x42" }],
      },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    const signTxSpy = vi.spyOn(core, "signTransaction");
    renderApp(core, platform);

    await openSendFromHome("$20.00");

    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    fireEvent.click(screen.getByTestId("confirm-proceed"));

    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    const submitBtn = screen.getByTestId("sign-submit");
    const form = submitBtn.closest("form");
    expect(form).not.toBeNull();

    // Fire repeated rapid clicks & form submits synchronously while the first submission is in flight
    fireEvent.click(submitBtn);
    fireEvent.click(submitBtn);
    if (form) {
      fireEvent.submit(form);
      fireEvent.submit(form);
    }

    await waitFor(() => {
      expect(net.broadcastCalls).toBe(1);
    });
    broadcastGate.resolve();

    await waitFor(() => {
      expect(screen.getByTestId("send-track")).toBeTruthy();
    });
    expect(signTxSpy).toHaveBeenCalledTimes(1);
    expect(net.broadcastCalls).toBe(1);

    await core.lock();
  });

  it("forces re-confirmation when the quote/fee changes between confirm and sign", async () => {
    const config: MockRpcConfig = {
      tokens: { "ethereum:usdt": { units: "20000000" } },
      native: { ethereum: "100000000000000000" },
      baseFeeHex: { ethereum: "0x3b9aca00" }, // 1 gwei initially
      receipts: {
        [TX_HASH_EVM]: [{ status: "0x1", blockNumber: "0x55" }],
      },
    };
    const net = createMockNetwork(config);
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    const signTxSpy = vi.spyOn(core, "signTransaction");
    renderApp(core, platform);

    await openSendFromHome("$20.00");

    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    const initialFeeText = screen.getByTestId("confirm-fee").textContent;
    fireEvent.click(screen.getByTestId("confirm-proceed"));

    // Network gas spikes between confirm and sign (1 gwei -> 50 gwei)
    config.baseFeeHex = { ethereum: "0xba43b7400" };

    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    // Returned to Confirm with re-quote notice and updated fee; nothing signed or broadcast
    await waitFor(() => {
      expect(screen.getByTestId("requote-notice")).toBeTruthy();
    });
    expect(screen.getByTestId("confirm-fee").textContent).not.toBe(initialFeeText);
    expect(signTxSpy).not.toHaveBeenCalled();
    expect(net.broadcastCalls).toBe(0);

    // Re-confirm updated quote -> re-auth -> now signs & broadcasts once
    fireEvent.click(screen.getByTestId("confirm-proceed"));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    await waitFor(() => {
      expect(screen.getByTestId("send-track")).toBeTruthy();
    });
    expect(signTxSpy).toHaveBeenCalledTimes(1);
    expect(net.broadcastCalls).toBe(1);

    await core.lock();
  });

  it("aborts cleanly on wallet auto-lock without leaking plan state or signing", async () => {
    const net = createMockNetwork({
      tokens: { "ethereum:usdt": { units: "20000000" } },
      native: { ethereum: "100000000000000000" },
    });
    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs);
    const signTxSpy = vi.spyOn(core, "signTransaction");
    renderApp(core, platform, 350);

    await openSendFromHome("$20.00");

    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    fireEvent.click(screen.getByTestId("confirm-proceed"));
    expect(screen.getByTestId("send-reauth")).toBeTruthy();

    // Wait for inactivity auto-lock to fire
    await waitFor(
      () => {
        expect(screen.getByRole("heading", { name: "Unlock wallet" })).toBeTruthy();
      },
      { timeout: 2_000 },
    );
    expect(core.isUnlocked()).toBe(false);
    expect(signTxSpy).not.toHaveBeenCalled();
    expect(net.broadcastCalls).toBe(0);

    // Unlocking returns to Home (not stale confirm/reauth screen)
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));
    await waitFor(() => {
      expect(screen.getByTestId("home-send")).toBeTruthy();
    });
    expect(screen.queryByTestId("send-confirm")).toBeNull();
    expect(screen.queryByTestId("send-reauth")).toBeNull();

    await core.lock();
  });

  it("restores pending transfer status after remount from PlatformAdapter cache and isolates by wallet fingerprint", async () => {
    const indexedDb = new IDBFactory();
    const dbName = `cicada-remount-${Math.random().toString(36).slice(2)}`;
    const prefs = new MemoryPrefs();

    const net = createMockNetwork({
      tokens: { "ethereum:usdt": { units: "25000000" } },
      native: { ethereum: "100000000000000000" },
      receipts: {
        // First two status checks return null (pending), third returns confirmed
        [TX_HASH_EVM]: [null, null, { status: "0x1", blockNumber: "0x99" }],
      },
    });

    const seededA = await seedUnlockedWallet(PHRASE_A, net.fetchImpl, prefs, { indexedDb, dbName });
    const firstRender = renderApp(seededA.core, seededA.platform);

    await openSendFromHome("$25.00");
    fireEvent.change(screen.getByLabelText("Recipient"), { target: { value: RECIPIENT_EVM } });
    fireEvent.change(screen.getByLabelText("Amount (USD)"), { target: { value: "10.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Review send" }));

    await waitFor(() => {
      expect(screen.getByTestId("send-confirm")).toBeTruthy();
    });
    fireEvent.click(screen.getByTestId("confirm-proceed"));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByTestId("sign-submit"));

    await waitFor(() => {
      expect(screen.getByTestId("tx-status-badge").textContent).toBe("Pending");
    });

    // Simulate page reload / full remount with the same persisted vault & prefs
    firstRender.unmount();

    const remountedPlatform = createPlatform(net.fetchImpl, prefs, { indexedDb, dbName });
    const secondRender = renderApp(seededA.core, remountedPlatform);

    await waitFor(() => {
      const recent = screen.getByTestId("recent-transfers");
      expect(recent.textContent).toContain(TX_HASH_EVM);
      expect(screen.getByTestId("home-tx-status").textContent).toBe("Pending");
    });

    // Polling updates the restored pending transfer to Confirmed
    fireEvent.click(screen.getByRole("button", { name: "Check status" }));
    await waitFor(() => {
      expect(screen.getByTestId("home-tx-status").textContent).toBe("Confirmed");
    });
    expect(screen.getByTestId("recent-transfers").textContent).toContain("Block #153");

    secondRender.unmount();
    await seededA.core.lock();

    // Wallet B sharing the same PlatformAdapter.prefs must NOT see Wallet A's transfers
    const seededB = await seedUnlockedWallet(PHRASE_B, net.fetchImpl, prefs);
    renderApp(seededB.core, seededB.platform);
    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$25.00");
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByTestId("recent-transfers")).toBeNull();
    expect(window.localStorage.length).toBe(0);

    await seededB.core.lock();
  });
});
