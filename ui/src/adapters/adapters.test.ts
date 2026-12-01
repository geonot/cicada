import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { IDBFactory } from "fake-indexeddb";
import { describe, expect, it, vi } from "vitest";
import {
  API_VERSION,
  WasmCoreAdapter,
  WebPlatformAdapter,
  isCicadaError,
  isPlatformError,
  isWalletLockedError,
  type CoreAdapter,
  type PlatformAdapter,
} from "./index";

const WASM_BYTES = new Uint8Array(readFileSync(resolve(process.cwd(), "../packages/wasm/pkg/cicada_wasm_bg.wasm")));

function createTestAdapters(dbName = `cicada-test-${Math.random().toString(36).slice(2)}`): {
  core: CoreAdapter;
  platform: PlatformAdapter;
} {
  const core = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
  const platform = new WebPlatformAdapter({
    indexedDb: new IDBFactory(),
    dbName,
  });
  return { core, platform };
}

describe("WasmCoreAdapter + WebPlatformAdapter", () => {
  it("generates a wallet, seals it to IndexedDB, locks, and reopens it through the adapters", async () => {
    const { core, platform } = createTestAdapters("cicada-smoke");
    await core.initialize();

    expect(await core.apiVersion()).toBe(API_VERSION);
    expect(await core.version()).toMatch(/^\d+\.\d+\.\d+/);
    expect((await core.supportedChains()).includes("eth")).toBe(true);
    expect((await core.errorCodes()).includes("bad_passphrase")).toBe(true);

    expect(core.isUnlocked()).toBe(false);
    await expect(core.address("eth")).rejects.toSatisfy(isWalletLockedError);
    expect(await platform.storage.hasVault()).toBe(false);
    expect(await platform.storage.getVault()).toBeNull();

    // Generate wallet
    await core.generate(12);
    expect(core.isUnlocked()).toBe(true);

    const mnemonic = await core.mnemonic();
    expect(mnemonic.split(" ")).toHaveLength(12);

    const evmAddress = await core.address("eth");
    const solAddress = await core.address("sol");
    const trxAddress = await core.address("trx");
    const btcAddress = await core.address("btc");
    expect(evmAddress).toMatch(/^0x[0-9a-fA-F]{40}$/);
    expect(solAddress.length).toBeGreaterThan(30);
    expect(trxAddress).toMatch(/^T/);
    expect(btcAddress).toMatch(/^bc1q/);

    // Seal with passphrase and persist opaque bytes via PlatformAdapter
    const passphrase = "correct horse battery staple";
    const sealed = await core.seal(passphrase, "mobile");
    expect(sealed).toBeInstanceOf(Uint8Array);
    expect(sealed.byteLength).toBeGreaterThan(32);

    await platform.storage.setVault(sealed);
    expect(await platform.storage.hasVault()).toBe(true);

    // Lock wallet and verify memory handle is cleared
    await core.lock();
    expect(core.isUnlocked()).toBe(false);
    await expect(core.mnemonic()).rejects.toSatisfy(isWalletLockedError);

    // Read vault from IndexedDB and reject wrong passphrase
    const stored = await platform.storage.getVault();
    expect(stored).not.toBeNull();
    expect(stored).toEqual(sealed);

    try {
      await core.open(stored as Uint8Array, "wrong passphrase");
      expect.fail("expected bad_passphrase error");
    } catch (err) {
      expect(isCicadaError(err)).toBe(true);
      if (isCicadaError(err)) {
        expect(err.code).toBe("bad_passphrase");
      }
    }
    expect(core.isUnlocked()).toBe(false);

    // Reopen with correct passphrase and confirm identical wallet state
    await core.open(stored as Uint8Array, passphrase);
    expect(core.isUnlocked()).toBe(true);
    expect(await core.mnemonic()).toBe(mnemonic);
    expect(await core.address("eth")).toBe(evmAddress);
    expect(await core.address("sol")).toBe(solAddress);
    expect(await core.address("trx")).toBe(trxAddress);
    expect(await core.address("btc")).toBe(btcAddress);

    const kdf = await core.kdfParams();
    expect(kdf).not.toBeNull();
    if (!kdf) throw new Error("expected kdfParams after open");
    expect(kdf.profile).toBe("mobile");
    expect(await core.needsRekey(kdf, "owasp")).toBe(true);
    expect(await core.needsRekey(kdf, "mobile")).toBe(false);

    // Biometric key-wrapped slot coexists independently in IndexedDB
    const prfKey = new Uint8Array(32).fill(0x42);
    const bioVault = await core.sealWithKey(prfKey);
    await platform.storage.setVault(bioVault, "biometric");
    expect(await platform.storage.hasVault("biometric")).toBe(true);
    expect(await platform.storage.hasVault("primary")).toBe(true);

    await core.lock();
    const storedBio = await platform.storage.getVault("biometric");
    expect(storedBio).toEqual(bioVault);
    await core.openWithKey(storedBio as Uint8Array, prfKey);
    expect(await core.address("eth")).toBe(evmAddress);

    await platform.storage.deleteVault("biometric");
    expect(await platform.storage.hasVault("biometric")).toBe(false);
    expect(await platform.storage.hasVault("primary")).toBe(true);

    await core.lock();
  });

  it("exposes holdings, send planning/preparation/signing, pay requests, and review surfaces", async () => {
    const { core } = createTestAdapters("cicada-surfaces");
    await core.initialize();
    await core.restore(
      "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    );

    const evm = await core.address("eth");
    expect(evm).toBe("0x9858EfFD232B4033E47d90003D41EC34EcaEda94");

    const validated = await core.validateAddress("eth", evm);
    expect(validated.normalized).toBe(evm);

    const tokens = await core.dollarTokens();
    expect(tokens.some((t) => t.id === "base:usdc")).toBe(true);

    const parsed = await core.parseUsd("$12.50");
    expect(parsed.exact).toBe("12.50");

    const bal = await core.dollarBalance([{ token: "base:usdc", units: "2500000" }]);
    expect(bal.total.display).toBe("$2.50");

    const queries = await core.holdingsQueries({ evm });
    expect(queries.length).toBeGreaterThan(0);

    const recipient = "0x1111111111111111111111111111111111111111";
    const diag = await core.diagnoseSend(
      [{ token: "base:usdc", units: "2500000" }],
      [{ network: "evm", address: recipient }],
      "1.00",
      [],
    );
    expect(diag.ok).toBe(true);

    const plan = await core.planSend(
      [{ token: "base:usdc", units: "2500000" }],
      [{ network: "evm", address: recipient }],
      "1.00",
      [],
    );
    expect(plan).toHaveLength(1);
    expect(plan[0]?.gasless).toBe(true);

    const prepQueries = await core.prepareQueries(plan, { evm });
    const prepared = await core.prepareSend(plan, { evm }, [], 1_790_000_000);
    expect(prepQueries).toHaveLength(0);
    expect(prepared[0]?.gasless).toBe(true);

    const firstLeg = prepared[0];
    if (firstLeg && firstLeg.gasless) {
      const auth = await core.signUsdAuthorization(firstLeg.authorization, 1_790_000_000);
      expect(auth.signature).toMatch(/^0x[0-9a-f]{130}$/);
    }

    // Pay request roundtrip
    const uri = await core.createPayRequest({
      rails: [{ network: "evm", address: evm }],
      amount: "5.00",
      memo: "coffee",
    });
    const req = await core.readPayRequest(uri);
    expect(req.memo).toBe("coffee");
    expect(req.amountUsd?.display).toBe("$5.00");

    // Review surfaces
    const msgReview = await core.reviewPersonalMessage("Sign in to Cicada");
    expect(msgReview.action).toBeTruthy();

    const txReview = await core.reviewEvmTransaction({
      chainId: 1,
      nonce: 0,
      to: recipient,
      value: "0",
      gasLimit: "21000",
      maxFeePerGas: "1000000000",
      maxPriorityFeePerGas: "1000000000",
    });
    expect(txReview.action).toBeTruthy();

    await core.lock();
  });

  it("enforces WebPlatformAdapter guardrails for storage, deep links, and biometrics", async () => {
    const platform = new WebPlatformAdapter({
      indexedDb: new IDBFactory(),
      dbName: "cicada-guardrails",
    });

    // Reject empty vault writes
    await expect(platform.storage.setVault(new Uint8Array(0))).rejects.toSatisfy(
      (err) => isPlatformError(err) && err.code === "storage_failed",
    );

    // Biometrics reports unavailable cleanly when WebAuthn platform authenticator is absent
    expect(await platform.biometrics.isAvailable()).toBe(false);

    // Deep links reject non-https external URLs
    await expect(platform.deepLinks.openExternal("javascript:alert(1)")).rejects.toSatisfy(
      (err) => isPlatformError(err) && err.code === "invalid_url",
    );
    await expect(platform.deepLinks.openExternal("http://example.com")).rejects.toSatisfy(
      (err) => isPlatformError(err) && err.code === "invalid_url",
    );

    const openSpy = vi.spyOn(window, "open").mockImplementation(() => null);
    await platform.deepLinks.openExternal("https://basescan.org/tx/0x123");
    expect(openSpy).toHaveBeenCalledWith("https://basescan.org/tx/0x123", "_blank", "noopener,noreferrer");
    openSpy.mockRestore();

    // Non-secret prefs storage roundtrip
    expect(await platform.prefs.get("sample")).toBeNull();
    await platform.prefs.set("sample", "42");
    expect(await platform.prefs.get("sample")).toBe("42");
    await platform.prefs.delete("sample");
    expect(await platform.prefs.get("sample")).toBeNull();
  });
});
