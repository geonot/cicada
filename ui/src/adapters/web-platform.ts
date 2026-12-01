import type { FetchFn } from "./core";
import {
  PlatformError,
  type BiometricEnrollment,
  type BiometricsGate,
  type ClipboardAdapter,
  type DeepLinkAdapter,
  type PlatformAdapter,
  type PrefsStorage,
  type QrAdapter,
  type SecureStorage,
  type VaultSlot,
} from "./platform";

const VAULT_DB_NAME = "cicada-vault";
const VAULT_DB_VERSION = 1;
const VAULT_STORE_NAME = "vaults";
const PREFS_KEY_PREFIX = "cicada:pref:";

// Fixed domain-separation salt for WebAuthn PRF key derivation.
const WEBAUTHN_PRF_SALT = new TextEncoder().encode("cicada-vault-prf-v1");

interface WebAuthnPrfExtensionResult {
  prf?: {
    enabled?: boolean;
    results?: {
      first?: ArrayBuffer;
    };
  };
}

export interface WebPlatformOptions {
  /** Override IndexedDB factory (e.g. fake-indexeddb in tests). */
  indexedDb?: IDBFactory;
  /** Override IndexedDB database name (useful for test isolation). */
  dbName?: string;
  /** Override non-secret preferences storage (e.g. in tests). */
  prefs?: PrefsStorage;
  /** Override localStorage prefix for non-secret preferences. */
  prefsPrefix?: string;
  /** Override fetch implementation. */
  fetch?: FetchFn;
  /** Override relying-party ID for WebAuthn PRF. */
  rpId?: string;
}

class WebPrefsStorage implements PrefsStorage {
  private readonly prefix: string;
  private readonly fallback = new Map<string, string>();

  constructor(prefix: string) {
    this.prefix = prefix;
  }

  private fullKey(key: string): string {
    return `${this.prefix}${key}`;
  }

  async get(key: string): Promise<string | null> {
    const k = this.fullKey(key);
    try {
      if (typeof globalThis.localStorage !== "undefined") {
        return globalThis.localStorage.getItem(k);
      }
    } catch {
      // Fall back to in-memory map if localStorage is blocked (e.g. private browsing).
    }
    return this.fallback.get(k) ?? null;
  }

  async set(key: string, value: string): Promise<void> {
    const k = this.fullKey(key);
    try {
      if (typeof globalThis.localStorage !== "undefined") {
        globalThis.localStorage.setItem(k, value);
        return;
      }
    } catch {
      // Fall back to in-memory map if localStorage is blocked or quota exceeded.
    }
    this.fallback.set(k, value);
  }

  async delete(key: string): Promise<void> {
    const k = this.fullKey(key);
    try {
      if (typeof globalThis.localStorage !== "undefined") {
        globalThis.localStorage.removeItem(k);
        return;
      }
    } catch {
      // Fall back to in-memory map.
    }
    this.fallback.delete(k);
  }
}

class IndexedDbVaultStorage implements SecureStorage {
  private readonly idb: IDBFactory | undefined;
  private readonly dbName: string;

  constructor(idb: IDBFactory | undefined, dbName: string) {
    this.idb = idb;
    this.dbName = dbName;
  }

  private openDb(): Promise<IDBDatabase> {
    const factory = this.idb ?? (typeof globalThis !== "undefined" ? globalThis.indexedDB : undefined);
    if (!factory) {
      return Promise.reject(new PlatformError("storage_unavailable", "IndexedDB is not available"));
    }
    return new Promise((resolve, reject) => {
      const request = factory.open(this.dbName, VAULT_DB_VERSION);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(VAULT_STORE_NAME)) {
          db.createObjectStore(VAULT_STORE_NAME);
        }
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () =>
        reject(new PlatformError("storage_failed", "Failed to open vault database", { cause: request.error }));
    });
  }

  private async runTx<T>(mode: IDBTransactionMode, fn: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const db = await this.openDb();
    try {
      return await new Promise<T>((resolve, reject) => {
        const tx = db.transaction(VAULT_STORE_NAME, mode);
        const store = tx.objectStore(VAULT_STORE_NAME);
        const request = fn(store);
        let result: T;
        request.onsuccess = () => {
          result = request.result;
        };
        request.onerror = () =>
          reject(new PlatformError("storage_failed", "Vault storage operation failed", { cause: request.error }));
        tx.oncomplete = () => resolve(result);
        tx.onerror = () =>
          reject(new PlatformError("storage_failed", "Vault storage transaction failed", { cause: tx.error }));
        tx.onabort = () =>
          reject(new PlatformError("storage_failed", "Vault storage transaction aborted", { cause: tx.error }));
      });
    } finally {
      db.close();
    }
  }

  async getVault(slot: VaultSlot = "primary"): Promise<Uint8Array | null> {
    const stored = await this.runTx<unknown>("readonly", (store) => store.get(slot));
    if (stored === undefined || stored === null) {
      return null;
    }
    if (stored instanceof Uint8Array) {
      return new Uint8Array(stored);
    }
    if (stored instanceof ArrayBuffer) {
      return new Uint8Array(stored.slice(0));
    }
    if (ArrayBuffer.isView(stored)) {
      return new Uint8Array(stored.buffer.slice(stored.byteOffset, stored.byteOffset + stored.byteLength));
    }
    throw new PlatformError("storage_failed", "Stored vault entry is not binary");
  }

  async setVault(bytes: Uint8Array, slot: VaultSlot = "primary"): Promise<void> {
    if (!(bytes instanceof Uint8Array) || bytes.byteLength === 0) {
      throw new PlatformError("storage_failed", "Vault payload must be non-empty bytes");
    }
    // Store an independent copy so caller mutation cannot corrupt pending writes.
    const copy = new Uint8Array(bytes);
    await this.runTx<IDBValidKey>("readwrite", (store) => store.put(copy, slot));
  }

  async deleteVault(slot: VaultSlot = "primary"): Promise<void> {
    await this.runTx<undefined>("readwrite", (store) => store.delete(slot));
  }

  async hasVault(slot: VaultSlot = "primary"): Promise<boolean> {
    const count = await this.runTx<number>("readonly", (store) => store.count(slot));
    return count > 0;
  }
}

class WebAuthnPrfBiometricsGate implements BiometricsGate {
  private readonly rpId?: string;

  constructor(rpId?: string) {
    this.rpId = rpId;
  }

  async isAvailable(): Promise<boolean> {
    if (
      typeof globalThis.PublicKeyCredential === "undefined" ||
      typeof globalThis.navigator === "undefined" ||
      typeof globalThis.navigator.credentials?.create !== "function" ||
      typeof globalThis.navigator.credentials?.get !== "function"
    ) {
      return false;
    }
    try {
      return await globalThis.PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable();
    } catch {
      return false;
    }
  }

  async enroll(label: string): Promise<BiometricEnrollment> {
    if (!(await this.isAvailable())) {
      throw new PlatformError("biometrics_unavailable", "Platform authenticator is not available");
    }
    const challenge = new Uint8Array(32);
    const userId = new Uint8Array(16);
    globalThis.crypto.getRandomValues(challenge);
    globalThis.crypto.getRandomValues(userId);

    const rpId = this.rpId ?? (typeof globalThis.location !== "undefined" ? globalThis.location.hostname : "localhost");
    const extensions = {
      prf: { eval: { first: WEBAUTHN_PRF_SALT } },
    } as AuthenticationExtensionsClientInputs;

    let credential: Credential | null;
    try {
      credential = await globalThis.navigator.credentials.create({
        publicKey: {
          challenge,
          rp: { name: "Cicada", id: rpId },
          user: { id: userId, name: label, displayName: label },
          pubKeyCredParams: [
            { type: "public-key", alg: -7 },
            { type: "public-key", alg: -257 },
          ],
          authenticatorSelection: {
            authenticatorAttachment: "platform",
            userVerification: "required",
            residentKey: "preferred",
          },
          extensions,
        },
      });
    } catch (error) {
      throw new PlatformError("biometrics_failed", "Biometric enrollment failed", { cause: error });
    }

    if (!credential || credential.type !== "public-key") {
      throw new PlatformError("biometrics_failed", "Biometric enrollment returned no credential");
    }

    const pk = credential as PublicKeyCredential;
    const ext = pk.getClientExtensionResults() as WebAuthnPrfExtensionResult;
    const first = ext.prf?.results?.first;
    if (!first || first.byteLength !== 32) {
      throw new PlatformError(
        "biometrics_unsupported",
        "Authenticator does not support WebAuthn PRF 32-byte key output",
      );
    }

    return {
      credentialId: new Uint8Array(pk.rawId.slice(0)),
      key: new Uint8Array(first.slice(0)),
    };
  }

  async authenticate(credentialId: Uint8Array): Promise<Uint8Array> {
    if (!(await this.isAvailable())) {
      throw new PlatformError("biometrics_unavailable", "Platform authenticator is not available");
    }
    const challenge = new Uint8Array(32);
    globalThis.crypto.getRandomValues(challenge);

    const rpId = this.rpId ?? (typeof globalThis.location !== "undefined" ? globalThis.location.hostname : "localhost");
    const idBuffer = credentialId.buffer.slice(
      credentialId.byteOffset,
      credentialId.byteOffset + credentialId.byteLength,
    ) as ArrayBuffer;
    const extensions = {
      prf: { eval: { first: WEBAUTHN_PRF_SALT } },
    } as AuthenticationExtensionsClientInputs;

    let credential: Credential | null;
    try {
      credential = await globalThis.navigator.credentials.get({
        publicKey: {
          challenge,
          rpId,
          allowCredentials: [{ type: "public-key", id: idBuffer }],
          userVerification: "required",
          extensions,
        },
      });
    } catch (error) {
      throw new PlatformError("biometrics_failed", "Biometric authentication failed", { cause: error });
    }

    if (!credential || credential.type !== "public-key") {
      throw new PlatformError("biometrics_failed", "Biometric authentication returned no credential");
    }

    const pk = credential as PublicKeyCredential;
    const ext = pk.getClientExtensionResults() as WebAuthnPrfExtensionResult;
    const first = ext.prf?.results?.first;
    if (!first || first.byteLength !== 32) {
      throw new PlatformError("biometrics_unsupported", "Authenticator did not return a 32-byte PRF key");
    }
    return new Uint8Array(first.slice(0));
  }
}

class WebClipboardAdapter implements ClipboardAdapter {
  async writeText(text: string): Promise<void> {
    const clipboard = typeof globalThis.navigator !== "undefined" ? globalThis.navigator.clipboard : undefined;
    if (!clipboard || typeof clipboard.writeText !== "function") {
      throw new PlatformError("clipboard_unavailable", "Clipboard write is not available");
    }
    await clipboard.writeText(text);
  }

  async readText(): Promise<string> {
    const clipboard = typeof globalThis.navigator !== "undefined" ? globalThis.navigator.clipboard : undefined;
    if (!clipboard || typeof clipboard.readText !== "function") {
      throw new PlatformError("clipboard_unavailable", "Clipboard read is not available");
    }
    return clipboard.readText();
  }
}

function extractCicadaDeepLink(locationObj: Location | undefined): string | null {
  if (!locationObj) return null;
  const params = new URLSearchParams(locationObj.search);
  const queryUri = params.get("uri");
  if (queryUri && queryUri.startsWith("cicada:")) {
    return queryUri;
  }
  const hash = locationObj.hash.replace(/^#/, "");
  if (hash.startsWith("cicada:")) {
    return decodeURIComponent(hash);
  }
  return null;
}

class WebDeepLinkAdapter implements DeepLinkAdapter {
  async getInitialUrl(): Promise<string | null> {
    if (typeof globalThis.location === "undefined") return null;
    return extractCicadaDeepLink(globalThis.location);
  }

  subscribe(listener: (url: string) => void): () => void {
    if (typeof globalThis.addEventListener !== "function") {
      return () => undefined;
    }
    const onNav = () => {
      const url = extractCicadaDeepLink(globalThis.location);
      if (url) listener(url);
    };
    globalThis.addEventListener("hashchange", onNav);
    globalThis.addEventListener("popstate", onNav);
    return () => {
      globalThis.removeEventListener("hashchange", onNav);
      globalThis.removeEventListener("popstate", onNav);
    };
  }

  async openExternal(url: string): Promise<void> {
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch (error) {
      throw new PlatformError("invalid_url", "Invalid external URL", { cause: error });
    }
    if (parsed.protocol !== "https:") {
      throw new PlatformError("invalid_url", "Only https:// external links are permitted");
    }
    if (typeof globalThis.open === "function") {
      globalThis.open(parsed.toString(), "_blank", "noopener,noreferrer");
    }
  }
}

class WebQrAdapter implements QrAdapter {
  async canScan(): Promise<boolean> {
    return (
      typeof globalThis.navigator !== "undefined" &&
      typeof globalThis.navigator.mediaDevices?.getUserMedia === "function" &&
      "BarcodeDetector" in globalThis
    );
  }

  async scan(): Promise<string | null> {
    throw new PlatformError("qr_unavailable", "Camera QR scanning requires a native or camera overlay scanner");
  }
}

/**
 * Browser/web PlatformAdapter.
 *
 * Uses IndexedDB exclusively for storing the opaque sealed vault bytes.
 */
export class WebPlatformAdapter implements PlatformAdapter {
  readonly kind = "web" as const;
  readonly storage: SecureStorage;
  readonly prefs: PrefsStorage;
  readonly biometrics: BiometricsGate;
  readonly clipboard: ClipboardAdapter;
  readonly deepLinks: DeepLinkAdapter;
  readonly qr: QrAdapter;
  readonly fetch: FetchFn;

  constructor(options: WebPlatformOptions = {}) {
    this.storage = new IndexedDbVaultStorage(options.indexedDb, options.dbName ?? VAULT_DB_NAME);
    this.prefs = options.prefs ?? new WebPrefsStorage(options.prefsPrefix ?? PREFS_KEY_PREFIX);
    this.biometrics = new WebAuthnPrfBiometricsGate(options.rpId);
    this.clipboard = new WebClipboardAdapter();
    this.deepLinks = new WebDeepLinkAdapter();
    this.qr = new WebQrAdapter();
    this.fetch = options.fetch ?? ((input, init) => globalThis.fetch(input, init));
  }
}
