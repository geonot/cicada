import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AdapterProvider, WasmCoreAdapter, WebPlatformAdapter } from "../../adapters";
import { App } from "../../App";
import { I18nProvider } from "../../i18n";
import { WalletProvider } from "../../wallet";

const WASM_BYTES = new Uint8Array(readFileSync(resolve(process.cwd(), "../packages/wasm/pkg/cicada_wasm_bg.wasm")));
const ABANDON_PHRASE =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const ABANDON_ETH_ADDRESS = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94";
const VAULT_PASSPHRASE = "correct horse battery staple";

interface HarnessOptions {
  indexedDb?: IDBFactory;
  dbName?: string;
  initialAutoLockMs?: number;
  revealDelayMs?: number;
  initialBackupVerified?: boolean;
}

function stubOfflineFetch(): typeof globalThis.fetch {
  return async () => new Response(JSON.stringify({ error: { message: "stubbed in onboarding test" } }), { status: 503 });
}

function mountApp(options: HarnessOptions = {}) {
  const core = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
  const platform = new WebPlatformAdapter({
    indexedDb: options.indexedDb ?? new IDBFactory(),
    dbName: options.dbName ?? `cicada-onboarding-${Math.random().toString(36).slice(2)}`,
    fetch: stubOfflineFetch(),
  });

  const rendered = render(
    <I18nProvider locale="en">
      <AdapterProvider core={core} platform={platform}>
        <WalletProvider
          initialAutoLockMs={options.initialAutoLockMs ?? 60_000}
          revealDelayMs={options.revealDelayMs ?? 1_500}
          initialBackupVerified={options.initialBackupVerified}
        >
          <App />
        </WalletProvider>
      </AdapterProvider>
    </I18nProvider>,
  );

  return { core, platform, ...rendered };
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  window.localStorage.clear();
});

describe("Onboarding, backup verification, and unlock flows", () => {
  it("creates a 12-word wallet, blocks receive until re-auth + delayed reveal + word verification pass, and never auto-copies", async () => {
    const { core, platform } = mountApp({ revealDelayMs: 60 });
    const clipboardSpy = vi.spyOn(platform.clipboard, "writeText");

    // Starts on welcome screen when no vault exists
    expect(await screen.findByRole("heading", { name: "Set up your wallet" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Create new wallet" }));
    expect(screen.getByRole("heading", { name: "Create a new wallet" })).toBeTruthy();

    // Passphrase validation (too short + mismatch)
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: "short" } });
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: "short" } });
    fireEvent.click(screen.getByRole("button", { name: "Create wallet" }));
    expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("passphrase_too_short");

    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: "different passphrase" } });
    fireEvent.click(screen.getByRole("button", { name: "Create wallet" }));
    expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("passphrase_mismatch");

    // Valid creation
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Create wallet" }));

    // Sealed vault stored in PlatformAdapter IndexedDB, not in localStorage
    await waitFor(() => {
      expect(screen.getByText("Back up your recovery phrase")).toBeTruthy();
    });
    expect(await platform.storage.hasVault()).toBe(true);
    const vaultBytes = await platform.storage.getVault();
    expect(vaultBytes).toBeInstanceOf(Uint8Array);
    expect(vaultBytes && vaultBytes.byteLength).toBeGreaterThan(32);

    // Receive button is disabled until backup is verified (B-3)
    const receiveBtn = screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement;
    expect(receiveBtn.disabled).toBe(true);

    // Begin backup flow -> requires re-auth (B-1)
    fireEvent.click(screen.getByRole("button", { name: "Back up now" }));
    expect(screen.getByRole("heading", { name: "Confirm your identity" })).toBeTruthy();

    // Wrong passphrase during re-auth returns bad_passphrase
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: "wrong-passphrase" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue to reveal" }));
    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.getAttribute("data-error-code")).toBe("bad_passphrase");
      expect(alert.textContent).toBe("Incorrect passphrase");
    });

    // Correct passphrase transitions to delay screen before words appear (B-1)
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Continue to reveal" }));

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Preparing your recovery phrase" })).toBeTruthy();
    });
    expect(screen.queryByTestId("mnemonic-words")).toBeNull();

    // After delay, 12 words are revealed and nothing was auto-copied
    const list = await screen.findByTestId("mnemonic-words");
    const items = list.querySelectorAll("li");
    expect(items).toHaveLength(12);
    expect(clipboardSpy).not.toHaveBeenCalled();

    const revealedWords = Array.from(items).map((li) => li.querySelector(".mnemonic-text")?.textContent ?? "");
    expect(revealedWords.every((w) => w.length > 0)).toBe(true);

    // Window blur obscures the words (screenshot/shoulder-surfing deterrent, B-1)
    fireEvent(window, new Event("blur"));
    expect(screen.getByText("Phrase hidden while window is unfocused.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show words again" }));
    expect(screen.getByTestId("mnemonic-words")).toBeTruthy();

    // Proceed to verification challenge (B-3)
    fireEvent.click(screen.getByRole("button", { name: "Verify backup" }));
    expect(screen.getByRole("heading", { name: "Verify your recovery phrase" })).toBeTruthy();

    const challengeInputs = Array.from(document.querySelectorAll<HTMLInputElement>("input[data-word-position]"));
    expect(challengeInputs).toHaveLength(3);

    // Wrong words are rejected
    for (const input of challengeInputs) {
      fireEvent.change(input, { target: { value: "not-the-right-word" } });
    }
    fireEvent.click(screen.getByRole("button", { name: "Verify and enable receive" }));
    expect(screen.getByRole("alert").getAttribute("data-error-code")).toBe("verification_mismatch");

    // Enter exact words for the requested positions
    for (const input of challengeInputs) {
      const pos = Number(input.getAttribute("data-word-position"));
      const expectedWord = revealedWords[pos - 1] ?? "";
      fireEvent.change(input, { target: { value: expectedWord } });
    }
    fireEvent.click(screen.getByRole("button", { name: "Verify and enable receive" }));

    // Receive is now enabled and shows wallet address
    await waitFor(() => {
      expect((screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement).disabled).toBe(false);
    });
    expect(screen.getByText("Recovery phrase verified")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Receive" }));
    const expectedEth = await core.address("eth");
    expect(await screen.findByText(expectedEth)).toBeTruthy();
    expect(clipboardSpy).not.toHaveBeenCalled();

    await core.lock();
  });

  it("creates a 24-word wallet when 24 words is selected", async () => {
    const { core, platform } = mountApp();

    await screen.findByRole("heading", { name: "Set up your wallet" });
    fireEvent.click(screen.getByRole("button", { name: "Create new wallet" }));

    fireEvent.click(screen.getByLabelText("24 words"));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Create wallet" }));

    await waitFor(() => {
      expect(screen.getByText("Back up your recovery phrase")).toBeTruthy();
    });

    const mnemonic = await core.mnemonic();
    expect(mnemonic.split(" ")).toHaveLength(24);
    expect(await platform.storage.hasVault()).toBe(true);

    await core.lock();
  });

  it("rejects an invalid recovery phrase with code mnemonic and restores a valid phrase with optional BIP-39 passphrase", async () => {
    const { core, platform } = mountApp();

    await screen.findByRole("heading", { name: "Set up your wallet" });
    fireEvent.click(screen.getByRole("button", { name: "Restore existing wallet" }));
    expect(screen.getByRole("heading", { name: "Restore wallet" })).toBeTruthy();

    // Invalid mnemonic phrase -> core error code "mnemonic"
    fireEvent.change(screen.getByLabelText("Recovery phrase"), {
      target: { value: "not a valid mnemonic phrase at all" },
    });
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Restore wallet" }));

    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.getAttribute("data-error-code")).toBe("mnemonic");
      expect(alert.textContent).toBe("Recovery phrase is invalid");
    });
    expect(await platform.storage.hasVault()).toBe(false);

    // Valid phrase with BIP-39 passphrase ("25th word")
    fireEvent.change(screen.getByLabelText("Recovery phrase"), { target: { value: ABANDON_PHRASE } });
    fireEvent.change(screen.getByLabelText("BIP-39 passphrase (optional)"), { target: { value: "TREZOR" } });
    fireEvent.click(screen.getByRole("button", { name: "Restore wallet" }));

    await waitFor(() => {
      expect(screen.getByText("Recovery phrase verified")).toBeTruthy();
    });
    expect(await platform.storage.hasVault()).toBe(true);

    // Derived address differs from no-passphrase ABANDON address because BIP-39 passphrase was applied
    const restoredWithBip39 = await core.address("eth");
    expect(restoredWithBip39).toMatch(/^0x[0-9a-fA-F]{40}$/);
    expect(restoredWithBip39).not.toBe(ABANDON_ETH_ADDRESS);

    // Receive is immediately enabled for a restored wallet
    expect((screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement).disabled).toBe(false);

    await core.lock();
  });

  it("boots into unlock when a vault exists, rejects bad_passphrase, unlocks on valid passphrase, and auto-locks on inactivity", async () => {
    const idb = new IDBFactory();
    const dbName = "cicada-unlock-test";

    // Pre-seed sealed vault in IndexedDB using PlatformAdapter only
    const seedCore = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
    const seedPlatform = new WebPlatformAdapter({ indexedDb: idb, dbName });
    await seedCore.initialize();
    await seedCore.restore(ABANDON_PHRASE);
    const sealed = await seedCore.seal(VAULT_PASSPHRASE, "mobile");
    await seedPlatform.storage.setVault(sealed);
    await seedCore.lock();

    const { core } = mountApp({
      indexedDb: idb,
      dbName,
      initialAutoLockMs: 200,
      initialBackupVerified: true,
    });

    // Boots directly into Unlock screen
    expect(await screen.findByRole("heading", { name: "Unlock wallet" })).toBeTruthy();
    expect(core.isUnlocked()).toBe(false);

    // Wrong passphrase -> code bad_passphrase
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: "wrong password" } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));
    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert.getAttribute("data-error-code")).toBe("bad_passphrase");
      expect(alert.textContent).toBe("Incorrect passphrase");
    });
    expect(core.isUnlocked()).toBe(false);

    // Correct passphrase unlocks wallet
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Lock" })).toBeTruthy();
    });
    expect(core.isUnlocked()).toBe(true);
    expect(await core.address("eth")).toBe(ABANDON_ETH_ADDRESS);

    // User activity resets the timer, then inactivity triggers auto-lock
    await act(async () => {
      await new Promise((r) => setTimeout(r, 100));
    });
    fireEvent(window, new Event("keydown"));
    expect(core.isUnlocked()).toBe(true);

    await waitFor(
      () => {
        expect(screen.getByRole("heading", { name: "Unlock wallet" })).toBeTruthy();
      },
      { timeout: 1_500 },
    );
    expect(core.isUnlocked()).toBe(false);
  });

  it("scopes backupVerified per wallet so wallet B does not inherit wallet A's verified state", async () => {
    const idb = new IDBFactory();
    const dbName = "cicada-per-wallet-backup";

    // Create wallet A and complete backup verification
    const first = mountApp({ indexedDb: idb, dbName, revealDelayMs: 10 });
    expect(await screen.findByRole("heading", { name: "Set up your wallet" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Create new wallet" }));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.change(screen.getByLabelText("Confirm vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Create wallet" }));

    await waitFor(() => {
      expect(screen.getByText("Back up your recovery phrase")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Back up now" }));
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Continue to reveal" }));

    const list = await screen.findByTestId("mnemonic-words");
    const wordsA = Array.from(list.querySelectorAll("li")).map(
      (li) => li.querySelector(".mnemonic-text")?.textContent ?? "",
    );

    fireEvent.click(screen.getByRole("button", { name: "Verify backup" }));
    const inputs = Array.from(document.querySelectorAll<HTMLInputElement>("input[data-word-position]"));
    for (const input of inputs) {
      const pos = Number(input.getAttribute("data-word-position"));
      fireEvent.change(input, { target: { value: wordsA[pos - 1] ?? "" } });
    }
    fireEvent.click(screen.getByRole("button", { name: "Verify and enable receive" }));

    await waitFor(() => {
      expect((screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement).disabled).toBe(false);
    });

    const vaultA = await first.platform.storage.getVault();
    expect(vaultA).not.toBeNull();
    await first.core.lock();
    first.unmount();

    // Now create a different wallet B (unverified) and unlock it on the same device
    const coreB = new WasmCoreAdapter({ wasmSource: WASM_BYTES });
    await coreB.initialize();
    await coreB.generate(12);
    const vaultB = await coreB.seal(VAULT_PASSPHRASE, "mobile");
    await coreB.lock();

    const platformB = new WebPlatformAdapter({ indexedDb: idb, dbName });
    await platformB.storage.setVault(vaultB);

    const second = mountApp({ indexedDb: idb, dbName, revealDelayMs: 10 });
    expect(await screen.findByRole("heading", { name: "Unlock wallet" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Receive" })).toBeTruthy();
    });

    // Wallet B must NOT inherit wallet A's backupVerified flag
    expect((screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("Back up your recovery phrase")).toBeTruthy();

    await second.core.lock();
    second.unmount();

    // Switching back to wallet A preserves wallet A's verified status
    await platformB.storage.setVault(vaultA as Uint8Array);
    const third = mountApp({ indexedDb: idb, dbName, revealDelayMs: 10 });
    expect(await screen.findByRole("heading", { name: "Unlock wallet" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Vault passphrase"), { target: { value: VAULT_PASSPHRASE } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));

    await waitFor(() => {
      expect((screen.getByRole("button", { name: "Receive" }) as HTMLButtonElement).disabled).toBe(false);
    });
    await third.core.lock();
  });
});
