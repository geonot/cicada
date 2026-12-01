import type { FetchFn } from "./core";

export type PlatformKind = "web" | "extension" | "desktop" | "ios" | "android";

export type VaultSlot = "primary" | "biometric";

export type PlatformErrorCode =
  | "storage_unavailable"
  | "storage_failed"
  | "biometrics_unavailable"
  | "biometrics_unsupported"
  | "biometrics_failed"
  | "clipboard_unavailable"
  | "qr_unavailable"
  | "invalid_url";

export class PlatformError extends Error {
  override readonly name = "PlatformError";
  readonly code: PlatformErrorCode;

  constructor(code: PlatformErrorCode, message: string, options?: ErrorOptions) {
    super(message, options);
    this.code = code;
  }
}

export function isPlatformError(error: unknown): error is PlatformError {
  return error instanceof Error && error.name === "PlatformError" && "code" in error;
}

/**
 * Storage dedicated exclusively to opaque sealed vault bytes.
 * Never store plaintext secrets or non-vault metadata here.
 */
export interface SecureStorage {
  getVault(slot?: VaultSlot): Promise<Uint8Array | null>;
  setVault(bytes: Uint8Array, slot?: VaultSlot): Promise<void>;
  deleteVault(slot?: VaultSlot): Promise<void>;
  hasVault(slot?: VaultSlot): Promise<boolean>;
}

export interface BiometricEnrollment {
  credentialId: Uint8Array;
  /** 32-byte hardware-gated key for CoreAdapter.sealWithKey / openWithKey. */
  key: Uint8Array;
}

/**
 * Hardware-backed unlock gate (WebAuthn PRF on web, Keychain/StrongBox on mobile/desktop).
 * Acts as a gate over the software seed; never replaces the recovery phrase.
 */
export interface BiometricsGate {
  isAvailable(): Promise<boolean>;
  enroll(label: string): Promise<BiometricEnrollment>;
  authenticate(credentialId: Uint8Array, prompt: string): Promise<Uint8Array>;
}

export interface ClipboardAdapter {
  writeText(text: string): Promise<void>;
  readText(): Promise<string>;
}

export interface DeepLinkAdapter {
  getInitialUrl(): Promise<string | null>;
  subscribe(listener: (url: string) => void): () => void;
  openExternal(url: string): Promise<void>;
}

export interface QrAdapter {
  canScan(): Promise<boolean>;
  scan(): Promise<string | null>;
}

/**
 * Non-secret preference and cache storage (never store mnemonics, private keys, or passphrases).
 */
export interface PrefsStorage {
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
}

/**
 * Host platform capabilities injected into the shared UI.
 */
export interface PlatformAdapter {
  readonly kind: PlatformKind;
  readonly storage: SecureStorage;
  readonly prefs: PrefsStorage;
  readonly biometrics: BiometricsGate;
  readonly clipboard: ClipboardAdapter;
  readonly deepLinks: DeepLinkAdapter;
  readonly qr: QrAdapter;
  readonly fetch: FetchFn;
}
