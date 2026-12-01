import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useCore, usePlatform, type MnemonicWordCount } from "../adapters";
import {
  DEFAULT_AUTO_LOCK_MS,
  DEFAULT_REVEAL_DELAY_MS,
  WalletContext,
  type WalletContextValue,
  type WalletSessionStatus,
} from "./hooks";

const BACKUP_VERIFIED_STORAGE_KEY = "cicada.backupVerified";
const AUTO_LOCK_STORAGE_KEY = "cicada.autoLockMs";

function readStoredBoolean(key: string, fallback: boolean): boolean {
  try {
    if (typeof globalThis.localStorage === "undefined") return fallback;
    const raw = globalThis.localStorage.getItem(key);
    if (raw === "true") return true;
    if (raw === "false") return false;
    return fallback;
  } catch {
    return fallback;
  }
}

function writeStoredValue(key: string, value: string): void {
  try {
    if (typeof globalThis.localStorage !== "undefined") {
      globalThis.localStorage.setItem(key, value);
    }
  } catch {
    // Non-critical UI preference; ignore storage quota or privacy-mode failures.
  }
}

function readStoredAutoLock(fallback: number): number {
  try {
    if (typeof globalThis.localStorage === "undefined") return fallback;
    const raw = globalThis.localStorage.getItem(AUTO_LOCK_STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = Number(raw);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback;
  } catch {
    return fallback;
  }
}

export interface WalletProviderProps {
  /** Override auto-lock timeout in milliseconds (useful for tests). */
  initialAutoLockMs?: number;
  /** Override B-1 mnemonic reveal delay in milliseconds (useful for tests). */
  revealDelayMs?: number;
  /** Optional initial backupVerified override (useful for tests). */
  initialBackupVerified?: boolean;
  children: ReactNode;
}

export function WalletProvider({
  initialAutoLockMs,
  revealDelayMs = DEFAULT_REVEAL_DELAY_MS,
  initialBackupVerified,
  children,
}: WalletProviderProps) {
  const core = useCore();
  const platform = usePlatform();

  const [status, setStatus] = useState<WalletSessionStatus>("initializing");
  const [initError, setInitError] = useState<string | null>(null);
  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [coreApiVersion, setCoreApiVersion] = useState<number | null>(null);
  const [backupVerified, setBackupVerified] = useState<boolean>(() =>
    initialBackupVerified !== undefined ? initialBackupVerified : readStoredBoolean(BACKUP_VERIFIED_STORAGE_KEY, false),
  );
  const [autoLockMs, setAutoLockMsState] = useState<number>(() =>
    initialAutoLockMs !== undefined ? initialAutoLockMs : readStoredAutoLock(DEFAULT_AUTO_LOCK_MS),
  );

  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    let active = true;

    async function boot() {
      try {
        await core.initialize();
        const [version, apiVersion, hasVault] = await Promise.all([
          core.version(),
          core.apiVersion(),
          platform.storage.hasVault(),
        ]);
        if (!active) return;
        setCoreVersion(version);
        setCoreApiVersion(apiVersion);
        if (!hasVault) {
          setStatus("onboarding");
        } else if (core.isUnlocked()) {
          setStatus("unlocked");
        } else {
          setStatus("locked");
        }
      } catch (err) {
        if (!active) return;
        setInitError(err instanceof Error ? err.message : String(err));
        setStatus("error");
      }
    }

    void boot();
    return () => {
      active = false;
    };
  }, [core, platform]);

  const clearAutoLockTimer = useCallback(() => {
    if (timerRef.current !== null) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const lock = useCallback(async () => {
    clearAutoLockTimer();
    await core.lock();
    setStatus("locked");
  }, [clearAutoLockTimer, core]);

  const resetActivity = useCallback(() => {
    clearAutoLockTimer();
    if (status !== "unlocked" || autoLockMs <= 0) return;
    timerRef.current = setTimeout(() => {
      void lock();
    }, autoLockMs);
  }, [autoLockMs, clearAutoLockTimer, lock, status]);

  useEffect(() => {
    if (status !== "unlocked" || autoLockMs <= 0) {
      clearAutoLockTimer();
      return;
    }

    resetActivity();

    const onActivity = () => resetActivity();
    const events: (keyof WindowEventMap)[] = ["pointerdown", "keydown", "focus"];
    for (const event of events) {
      window.addEventListener(event, onActivity);
    }

    return () => {
      clearAutoLockTimer();
      for (const event of events) {
        window.removeEventListener(event, onActivity);
      }
    };
  }, [autoLockMs, clearAutoLockTimer, resetActivity, status]);

  const createWallet = useCallback(
    async (words: MnemonicWordCount, vaultPassphrase: string) => {
      await core.generate(words);
      const sealed = await core.seal(vaultPassphrase);
      await platform.storage.setVault(sealed);
      setBackupVerified(false);
      writeStoredValue(BACKUP_VERIFIED_STORAGE_KEY, "false");
      setStatus("unlocked");
    },
    [core, platform],
  );

  const restoreWallet = useCallback(
    async (phrase: string, bip39Passphrase: string, vaultPassphrase: string) => {
      await core.restore(phrase.trim(), bip39Passphrase);
      const sealed = await core.seal(vaultPassphrase);
      await platform.storage.setVault(sealed);
      setBackupVerified(true);
      writeStoredValue(BACKUP_VERIFIED_STORAGE_KEY, "true");
      setStatus("unlocked");
    },
    [core, platform],
  );

  const unlock = useCallback(
    async (vaultPassphrase: string) => {
      const vault = await platform.storage.getVault();
      if (!vault) {
        setStatus("onboarding");
        return;
      }
      await core.open(vault, vaultPassphrase);
      setStatus("unlocked");
    },
    [core, platform],
  );

  const reauthenticate = useCallback(
    async (vaultPassphrase: string) => {
      const vault = await platform.storage.getVault();
      if (!vault) {
        throw new Error("Vault not found");
      }
      await core.open(vault, vaultPassphrase);
    },
    [core, platform],
  );

  const markBackupVerified = useCallback(() => {
    setBackupVerified(true);
    writeStoredValue(BACKUP_VERIFIED_STORAGE_KEY, "true");
  }, []);

  const setAutoLockMs = useCallback((ms: number) => {
    setAutoLockMsState(ms);
    writeStoredValue(AUTO_LOCK_STORAGE_KEY, String(ms));
  }, []);

  const value = useMemo<WalletContextValue>(
    () => ({
      status,
      initError,
      coreVersion,
      coreApiVersion,
      backupVerified,
      autoLockMs,
      revealDelayMs,
      createWallet,
      restoreWallet,
      unlock,
      reauthenticate,
      lock,
      markBackupVerified,
      setAutoLockMs,
      resetActivity,
    }),
    [
      autoLockMs,
      backupVerified,
      coreApiVersion,
      coreVersion,
      createWallet,
      initError,
      lock,
      markBackupVerified,
      reauthenticate,
      resetActivity,
      restoreWallet,
      revealDelayMs,
      setAutoLockMs,
      status,
      unlock,
    ],
  );

  return <WalletContext.Provider value={value}>{children}</WalletContext.Provider>;
}
