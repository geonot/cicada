import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { WalletLockedError, useCore, usePlatform, type MnemonicWordCount } from "../adapters";
import { walletFingerprint } from "./fingerprint";
import {
  DEFAULT_AUTO_LOCK_MS,
  DEFAULT_REVEAL_DELAY_MS,
  WalletContext,
  type WalletContextValue,
  type WalletSessionStatus,
} from "./hooks";

const AUTO_LOCK_PREF_KEY = "autoLockMs";

function backupVerifiedPrefKey(walletId: string): string {
  return `backupVerified:${walletId}`;
}

function biometricCredPrefKey(walletId: string): string {
  return `biometricCredId:${walletId}`;
}

function decodeBase64Bytes(raw: string): Uint8Array | null {
  try {
    const binary = globalThis.atob(raw);
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      out[i] = binary.charCodeAt(i);
    }
    return out;
  } catch {
    return null;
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
  const [walletId, setWalletId] = useState<string | null>(null);
  const [backupVerified, setBackupVerified] = useState<boolean>(initialBackupVerified ?? false);
  const [autoLockMs, setAutoLockMsState] = useState<number>(initialAutoLockMs ?? DEFAULT_AUTO_LOCK_MS);

  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const resolveWalletId = useCallback(async (): Promise<string> => {
    const evmAddress = await core.address("eth");
    return walletFingerprint(evmAddress);
  }, [core]);

  useEffect(() => {
    let active = true;

    async function boot() {
      try {
        await core.initialize();
        const [version, apiVersion, hasVault, storedAutoLock] = await Promise.all([
          core.version(),
          core.apiVersion(),
          platform.storage.hasVault(),
          initialAutoLockMs === undefined ? platform.prefs.get(AUTO_LOCK_PREF_KEY) : Promise.resolve(null),
        ]);
        if (!active) return;

        setCoreVersion(version);
        setCoreApiVersion(apiVersion);

        if (initialAutoLockMs === undefined && storedAutoLock) {
          const parsed = Number(storedAutoLock);
          if (Number.isFinite(parsed) && parsed > 0) {
            setAutoLockMsState(parsed);
          }
        }

        if (!hasVault) {
          setWalletId(null);
          setStatus("onboarding");
        } else if (core.isUnlocked()) {
          const id = await resolveWalletId();
          const storedVerified =
            initialBackupVerified === undefined ? await platform.prefs.get(backupVerifiedPrefKey(id)) : null;
          if (!active) return;
          setWalletId(id);
          if (initialBackupVerified === undefined) {
            setBackupVerified(storedVerified === "true");
          }
          setStatus("unlocked");
        } else {
          setWalletId(null);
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
  }, [core, initialAutoLockMs, initialBackupVerified, platform, resolveWalletId]);

  const clearAutoLockTimer = useCallback(() => {
    if (timerRef.current !== null) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const lock = useCallback(async () => {
    clearAutoLockTimer();
    await core.lock();
    setWalletId(null);
    setBackupVerified(false);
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
      const id = await resolveWalletId();
      setWalletId(id);
      setBackupVerified(false);
      await platform.prefs.set(backupVerifiedPrefKey(id), "false");
      setStatus("unlocked");
    },
    [core, platform, resolveWalletId],
  );

  const restoreWallet = useCallback(
    async (phrase: string, bip39Passphrase: string, vaultPassphrase: string) => {
      await core.restore(phrase.trim(), bip39Passphrase);
      const sealed = await core.seal(vaultPassphrase);
      await platform.storage.setVault(sealed);
      const id = await resolveWalletId();
      setWalletId(id);
      setBackupVerified(true);
      await platform.prefs.set(backupVerifiedPrefKey(id), "true");
      setStatus("unlocked");
    },
    [core, platform, resolveWalletId],
  );

  const unlock = useCallback(
    async (vaultPassphrase: string) => {
      const vault = await platform.storage.getVault();
      if (!vault) {
        setWalletId(null);
        setStatus("onboarding");
        return;
      }
      await core.open(vault, vaultPassphrase);
      const id = await resolveWalletId();
      setWalletId(id);
      if (initialBackupVerified === undefined) {
        const storedVerified = await platform.prefs.get(backupVerifiedPrefKey(id));
        setBackupVerified(storedVerified === "true");
      }
      setStatus("unlocked");
    },
    [core, initialBackupVerified, platform, resolveWalletId],
  );

  const reauthenticate = useCallback(
    async (vaultPassphrase: string) => {
      if (!core.isUnlocked()) {
        throw new WalletLockedError();
      }
      const vault = await platform.storage.getVault();
      if (!vault) {
        throw new Error("Vault not found");
      }
      if (!core.isUnlocked()) {
        throw new WalletLockedError();
      }
      await core.open(vault, vaultPassphrase);
    },
    [core, platform],
  );

  const canUseBiometricReauth = useCallback(async (): Promise<boolean> => {
    if (!walletId) return false;
    const [available, hasBioVault, credIdRaw] = await Promise.all([
      platform.biometrics.isAvailable(),
      platform.storage.hasVault("biometric"),
      platform.prefs.get(biometricCredPrefKey(walletId)),
    ]);
    return available && hasBioVault && Boolean(credIdRaw && decodeBase64Bytes(credIdRaw));
  }, [platform, walletId]);

  const reauthenticateBiometric = useCallback(
    async (prompt: string) => {
      if (!core.isUnlocked() || !walletId) {
        throw new WalletLockedError();
      }
      const [bioVault, credIdRaw] = await Promise.all([
        platform.storage.getVault("biometric"),
        platform.prefs.get(biometricCredPrefKey(walletId)),
      ]);
      const credId = credIdRaw ? decodeBase64Bytes(credIdRaw) : null;
      if (!bioVault || !credId) {
        throw new Error("Biometric vault is not enrolled");
      }
      const key = await platform.biometrics.authenticate(credId, prompt);
      if (!core.isUnlocked()) {
        throw new WalletLockedError();
      }
      await core.openWithKey(bioVault, key);
    },
    [core, platform, walletId],
  );

  const markBackupVerified = useCallback(() => {
    setBackupVerified(true);
    if (walletId) {
      void platform.prefs.set(backupVerifiedPrefKey(walletId), "true");
    }
  }, [platform, walletId]);

  const setAutoLockMs = useCallback(
    (ms: number) => {
      setAutoLockMsState(ms);
      void platform.prefs.set(AUTO_LOCK_PREF_KEY, String(ms));
    },
    [platform],
  );

  const value = useMemo<WalletContextValue>(
    () => ({
      status,
      initError,
      coreVersion,
      coreApiVersion,
      walletId,
      backupVerified,
      autoLockMs,
      revealDelayMs,
      createWallet,
      restoreWallet,
      unlock,
      reauthenticate,
      reauthenticateBiometric,
      canUseBiometricReauth,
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
      reauthenticateBiometric,
      canUseBiometricReauth,
      resetActivity,
      restoreWallet,
      revealDelayMs,
      setAutoLockMs,
      status,
      unlock,
      walletId,
    ],
  );

  return <WalletContext.Provider value={value}>{children}</WalletContext.Provider>;
}
