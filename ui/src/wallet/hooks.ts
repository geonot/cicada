import { createContext, useContext } from "react";
import type { MnemonicWordCount } from "../adapters";

export type WalletSessionStatus = "initializing" | "onboarding" | "locked" | "unlocked" | "error";

export const MIN_VAULT_PASSPHRASE_LENGTH = 8;
export const DEFAULT_AUTO_LOCK_MS = 5 * 60_000;
export const DEFAULT_REVEAL_DELAY_MS = 3_000;

export interface WalletContextValue {
  status: WalletSessionStatus;
  initError: string | null;
  coreVersion: string | null;
  coreApiVersion: number | null;
  walletId: string | null;
  backupVerified: boolean;
  autoLockMs: number;
  revealDelayMs: number;
  createWallet(words: MnemonicWordCount, vaultPassphrase: string): Promise<void>;
  restoreWallet(phrase: string, bip39Passphrase: string, vaultPassphrase: string): Promise<void>;
  unlock(vaultPassphrase: string): Promise<void>;
  reauthenticate(vaultPassphrase: string): Promise<void>;
  reauthenticateBiometric(prompt: string): Promise<void>;
  canUseBiometricReauth(): Promise<boolean>;
  lock(): Promise<void>;
  markBackupVerified(): void;
  setAutoLockMs(ms: number): void;
  resetActivity(): void;
}

export const WalletContext = createContext<WalletContextValue | null>(null);

export function useWallet(): WalletContextValue {
  const ctx = useContext(WalletContext);
  if (!ctx) {
    throw new Error("useWallet must be used inside <WalletProvider>");
  }
  return ctx;
}
