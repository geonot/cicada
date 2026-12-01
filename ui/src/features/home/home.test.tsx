import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  AdapterProvider,
  WasmCoreAdapter,
  WebPlatformAdapter,
  type FetchFn,
  type Network,
  type PrefsStorage,
} from "../../adapters";
import { App } from "../../App";
import { I18nProvider } from "../../i18n";
import { WalletProvider, walletFingerprint } from "../../wallet";
import { balanceCachePrefKey, writeBalanceCache } from "./cache";
import { DEFAULT_ENDPOINTS, NETWORKS } from "./networks";

const WASM_BYTES = new Uint8Array(readFileSync(resolve(process.cwd(), "../packages/wasm/pkg/cicada_wasm_bg.wasm")));
const PHRASE_A =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const PHRASE_B =
  "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong";
const VAULT_PASSPHRASE = "correct horse battery staple";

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

interface MockNetworkPlan {
  /** Token units by token id (e.g. "base:usdc": "10000000"). */
  tokens?: Record<string, { units: string; frozen?: boolean }>;
  /** Native gas balance in base units (decimal string, e.g. "50000000000000000"). */
  native?: Partial<Record<Network, string>>;
  /** Networks whose RPC call rejects or returns HTTP 500. */
  failNetworks?: Network[];
  /** Optional gate per network to control response timing for incremental load tests. */
  gates?: Partial<Record<Network, Promise<undefined>>>;
  /** Custom endpoint URLs mapped back to network names. */
  endpoints?: Partial<Record<Network, string>>;
}

function hexUint256(decimalStr: string): string {
  return `0x${BigInt(decimalStr).toString(16).padStart(64, "0")}`;
}

function hexQuantity(decimalStr: string): string {
  return `0x${BigInt(decimalStr).toString(16)}`;
}

function networkForUrl(url: string, overrides?: Partial<Record<Network, string>>): Network | null {
  for (const net of NETWORKS) {
    const base = (overrides?.[net] ?? DEFAULT_ENDPOINTS[net]).replace(/\/$/, "");
    if (url === base || url.startsWith(`${base}/`)) {
      return net;
    }
  }
  return null;
}

function createMockFetch(plan: MockNetworkPlan) {
  const callsByHost = new Map<string, Set<Network>>();
  const requestedUrls: string[] = [];

  const fetchImpl: FetchFn = async (input, init) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    requestedUrls.push(url);
    const network = networkForUrl(url, plan.endpoints);
    if (!network) {
      throw new Error(`unexpected RPC URL: ${url}`);
    }

    const host = new URL(url).host;
    const seen = callsByHost.get(host) ?? new Set<Network>();
    seen.add(network);
    callsByHost.set(host, seen);

    const gate = plan.gates?.[network];
    if (gate) {
      await gate;
    }

    if (plan.failNetworks?.includes(network)) {
      throw new Error(`${network} RPC unreachable`);
    }

    const rawBody = typeof init?.body === "string" ? init.body : "[]";
    const parsed: RpcRequestBody | RpcRequestBody[] = JSON.parse(rawBody);
    const isBatch = Array.isArray(parsed);
    const requests = isBatch ? parsed : [parsed];

    const responses = requests.map((req) => {
      if (req.id.startsWith("bal:")) {
        const tokenId = req.id.slice("bal:".length);
        const entry = plan.tokens?.[tokenId];
        if (network === "solana") {
          const mint = (req.params?.[1] as { mint?: string } | undefined)?.mint ?? "";
          if (!entry || BigInt(entry.units) === 0n) {
            return { jsonrpc: "2.0", id: req.id, result: { value: [] } };
          }
          return {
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
          };
        }
        return {
          jsonrpc: "2.0",
          id: req.id,
          result: hexUint256(entry?.units ?? "0"),
        };
      }

      if (req.id.startsWith("native:")) {
        const rawNative = plan.native?.[network] ?? "0";
        if (network === "solana") {
          return {
            jsonrpc: "2.0",
            id: req.id,
            result: { value: Number(rawNative) },
          };
        }
        return {
          jsonrpc: "2.0",
          id: req.id,
          result: hexQuantity(rawNative),
        };
      }

      return { jsonrpc: "2.0", id: req.id, error: { code: -32601, message: "unknown method" } };
    });

    return new Response(JSON.stringify(isBatch ? responses : responses[0]), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  };

  return { fetchImpl, callsByHost, requestedUrls };
}

async function seedUnlockedWallet(phrase: string, fetchImpl: FetchFn, prefs: PrefsStorage) {
  const core = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
  await core.initialize();
  await core.restore(phrase);
  const sealed = await core.seal(VAULT_PASSPHRASE, "mobile");

  const platform = new WebPlatformAdapter({
    indexedDb: new IDBFactory(),
    dbName: `cicada-home-${Math.random().toString(36).slice(2)}`,
    prefs,
    fetch: fetchImpl,
  });
  await platform.storage.setVault(sealed);
  const walletId = await walletFingerprint(await core.address("eth"));
  return { core, platform, walletId };
}

function renderApp(core: WasmCoreAdapter, platform: WebPlatformAdapter) {
  return render(
    <I18nProvider locale="en">
      <AdapterProvider core={core} platform={platform}>
        <WalletProvider initialAutoLockMs={60_000} initialBackupVerified={true}>
          <App />
        </WalletProvider>
      </AdapterProvider>
    </I18nProvider>,
  );
}

function setOnline(online: boolean) {
  Object.defineProperty(window.navigator, "onLine", {
    configurable: true,
    value: online,
  });
}

afterEach(() => {
  cleanup();
  setOnline(true);
  window.localStorage.clear();
  vi.restoreAllMocks();
});

describe("Home USD balance: incremental load, offline cache, failures, and endpoints", () => {
  it("loads incrementally without ever flashing $0.00, isolates per-network hosts (P-1), and shows gas + token breakdown", async () => {
    const baseGate = createGate();
    const solanaGate = createGate();
    const othersGate = createGate();

    const gates: Partial<Record<Network, Promise<undefined>>> = {
      base: baseGate.promise,
      solana: solanaGate.promise,
      ethereum: othersGate.promise,
      arbitrum: othersGate.promise,
      optimism: othersGate.promise,
      polygon: othersGate.promise,
      avalanche: othersGate.promise,
      bsc: othersGate.promise,
      tron: othersGate.promise,
    };

    const mock = createMockFetch({
      tokens: {
        "base:usdc": { units: "12500000" }, // $12.50
        "solana:usdc": { units: "7500000" }, // $7.50
      },
      native: {
        base: "50000000000000000", // 0.05 ETH
        solana: "250000000", // 0.25 SOL
      },
      gates,
    });

    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, mock.fetchImpl, prefs);
    renderApp(core, platform);

    // Explicitly shows loading state before any network responds — never $0.00
    expect(await screen.findByTestId("balance-loading")).toBeTruthy();
    expect(screen.queryByTestId("usd-total")).toBeNull();
    expect(screen.queryByText("$0.00")).toBeNull();

    // First wave: non-holding networks resolve with 0 -> STILL loading, NEVER flashes $0.00
    othersGate.resolve();
    await waitFor(() => {
      expect(screen.getByTestId("balance-loading").textContent).toContain("7/9");
    });
    expect(screen.queryByTestId("usd-total")).toBeNull();
    expect(screen.queryByText("$0.00")).toBeNull();

    // Base responds -> partial total ($12.50) renders immediately while Solana is still pending
    baseGate.resolve();
    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$12.50");
    });
    expect(screen.getByTestId("balance-updating").textContent).toContain("8/9");
    expect(screen.queryByText("$0.00")).toBeNull();

    // Solana responds -> total updates to $20.00 and loading completes
    solanaGate.resolve();
    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$20.00");
    });
    await waitFor(() => {
      expect(screen.queryByTestId("balance-updating")).toBeNull();
    });

    // Native gas coins sit beside the balance
    const gasPanel = screen.getByTestId("gas-coins");
    expect(gasPanel.textContent).toContain("0.05 ETH");
    expect(gasPanel.textContent).toContain("0.25 SOL");

    // Breakdown detail view shows each held token & network
    fireEvent.click(screen.getByRole("button", { name: "Show breakdown" }));
    const details = screen.getByTestId("balance-details");
    expect(details.textContent).toContain("USDC");
    expect(details.textContent).toContain("Base");
    expect(details.textContent).toContain("$12.50");
    expect(details.textContent).toContain("Solana");
    expect(details.textContent).toContain("$7.50");

    // P-1: Each distinct RPC host only ever received queries for a single network
    for (const nets of mock.callsByHost.values()) {
      expect(nets.size).toBe(1);
    }

    // Cache written through PlatformAdapter.prefs, never raw localStorage
    expect(window.localStorage.length).toBe(0);
    expect(prefs.store.size).toBe(1);

    await core.lock();
  });

  it("renders cached balance with stale timestamp when starting offline without issuing network fetches", async () => {
    setOnline(false);

    const fetchSpy = vi.fn<FetchFn>();
    const prefs = new MemoryPrefs();
    const { core, platform, walletId } = await seedUnlockedWallet(PHRASE_A, fetchSpy, prefs);

    const cachedAt = new Date("2026-12-01T14:30:00Z").getTime();
    const cachedBalance = await core.dollarBalance([{ token: "base:usdc", units: "42150000" }]);
    await writeBalanceCache(prefs, walletId, {
      v: 1,
      updatedAt: cachedAt,
      balance: cachedBalance,
      prices: { "base:usdc": "1.00" },
      native: { base: "10000000000000000" },
      gasNetworks: ["base"],
    });

    renderApp(core, platform);

    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$42.15");
    });

    const cacheStatus = screen.getByTestId("cache-status");
    expect(cacheStatus.textContent).toMatch(/Offline — cached as of/i);
    expect(screen.getByTestId("gas-coins").textContent).toContain("0.01 ETH");
    expect(fetchSpy).not.toHaveBeenCalled();

    await core.lock();
  });

  it("keeps the last good balance and shows an error/stale state instead of $0.00 when refresh fails", async () => {
    let shouldFailAll = false;
    const baseMock = createMockFetch({
      tokens: {
        "base:usdc": { units: "33000000" }, // $33.00
      },
      native: {
        base: "20000000000000000", // 0.02 ETH
      },
    });
    const fetchImpl: FetchFn = async (input, init) => {
      if (shouldFailAll) {
        throw new Error("network down");
      }
      return baseMock.fetchImpl(input, init);
    };

    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, fetchImpl, prefs);
    renderApp(core, platform);

    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$33.00");
    });

    // Subsequent refresh fails across all networks
    shouldFailAll = true;
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));

    await waitFor(() => {
      expect(screen.getByTestId("refresh-error")).toBeTruthy();
    });

    // Must keep $33.00 and show stale cached indicator — NEVER $0.00
    expect(screen.getByTestId("usd-total").textContent).toBe("$33.00");
    expect(screen.queryByText("$0.00")).toBeNull();
    expect(screen.getByTestId("cache-status").textContent).toMatch(/Cached as of/i);

    await core.lock();
  });

  it("isolates balance cache per wallet fingerprint so wallet B never sees wallet A's balance", async () => {
    const prefs = new MemoryPrefs();
    const mockA = createMockFetch({
      tokens: { "base:usdc": { units: "99000000" } }, // $99.00
    });

    // Load wallet A online so its balance is cached under wallet A's fingerprint
    const walletA = await seedUnlockedWallet(PHRASE_A, mockA.fetchImpl, prefs);
    const first = renderApp(walletA.core, walletA.platform);
    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$99.00");
    });
    expect(await prefs.get(balanceCachePrefKey(walletA.walletId))).not.toBeNull();
    await walletA.core.lock();
    first.unmount();

    // Open wallet B offline on the same device (sharing prefs storage)
    setOnline(false);
    const fetchB = vi.fn<FetchFn>();
    const walletB = await seedUnlockedWallet(PHRASE_B, fetchB, prefs);
    expect(walletB.walletId).not.toBe(walletA.walletId);

    const second = renderApp(walletB.core, walletB.platform);
    await waitFor(() => {
      expect(screen.getByTestId("offline-empty")).toBeTruthy();
    });
    expect(screen.queryByTestId("usd-total")).toBeNull();
    expect(screen.queryByText("$99.00")).toBeNull();
    expect(fetchB).not.toHaveBeenCalled();

    await walletB.core.lock();
    second.unmount();
  });

  it("shows partial failure notice and separates frozen funds from spendable USD balance", async () => {
    const mock = createMockFetch({
      tokens: {
        "base:usdc": { units: "15000000" }, // $15.00 spendable
        "solana:usdc": { units: "6500000", frozen: true }, // $6.50 frozen by issuer
      },
      failNetworks: ["arbitrum", "tron"],
    });

    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, mock.fetchImpl, prefs);
    renderApp(core, platform);

    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$15.00");
    });

    // Frozen funds displayed separately (excluded from spendable total)
    expect(screen.getByTestId("frozen-balance").textContent).toContain("$6.50");

    // Partial failure note lists the unavailable networks
    const partialNotice = screen.getByTestId("partial-failure");
    expect(partialNotice.textContent).toContain("Arbitrum");
    expect(partialNotice.textContent).toContain("Tron");

    // Detail view marks the frozen holding
    fireEvent.click(screen.getByRole("button", { name: "Show breakdown" }));
    const details = screen.getByTestId("balance-details");
    expect(details.textContent).toContain("Frozen");
    expect(details.textContent).toContain("$6.50");

    await core.lock();
  });

  it("persists per-network custom RPC endpoints via PlatformAdapter.prefs and uses them on refresh", async () => {
    const customBaseUrl = "https://custom-base-rpc.example";
    const mock = createMockFetch({
      tokens: { "base:usdc": { units: "5000000" } },
      endpoints: { base: customBaseUrl },
    });

    // Support both default and custom Base URL during test
    const dualFetch: FetchFn = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
      if (url.startsWith(DEFAULT_ENDPOINTS.base)) {
        return createMockFetch({ tokens: { "base:usdc": { units: "5000000" } } }).fetchImpl(input, init);
      }
      return mock.fetchImpl(input, init);
    };

    const prefs = new MemoryPrefs();
    const { core, platform } = await seedUnlockedWallet(PHRASE_A, dualFetch, prefs);
    renderApp(core, platform);

    await waitFor(() => {
      expect(screen.getByTestId("usd-total").textContent).toBe("$5.00");
    });

    // Open Endpoint Settings
    fireEvent.click(screen.getByRole("button", { name: "Endpoints" }));
    expect(screen.getByRole("heading", { name: "Network RPC endpoints" })).toBeTruthy();

    // Invalid URL rejected
    const baseInput = screen.getByLabelText("Base RPC URL") as HTMLInputElement;
    fireEvent.change(baseInput, { target: { value: "http://insecure.example" } });
    fireEvent.click(screen.getByRole("button", { name: "Save endpoints" }));
    expect(screen.getByRole("alert").textContent).toContain("Base");

    // Valid custom HTTPS endpoint saved via PlatformAdapter.prefs and queried immediately
    fireEvent.change(baseInput, { target: { value: customBaseUrl } });
    fireEvent.click(screen.getByRole("button", { name: "Save endpoints" }));

    await waitFor(() => {
      expect(mock.requestedUrls).toContain(customBaseUrl);
    });
    expect(await prefs.get("rpcEndpoints")).toContain(customBaseUrl);
    expect(window.localStorage.length).toBe(0);

    await core.lock();
  });
});
