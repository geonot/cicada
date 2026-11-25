/* tslint:disable */
/* eslint-disable */

/**
 * A wallet session held for the lifetime of one JS object.
 *
 * The extension should drop this as soon as the user's interaction completes;
 * it is cheap to re-create from the sealed vault on the next message.
 */
export class WasmWallet {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Derive an address for a chain id at (account, index).
     */
    address(chain: string, account: number, index: number): string;
    /**
     * Generate a fresh wallet. Returns the object; inspect `mnemonic()` for
     * the backup phrase the user must record.
     */
    static create(word_count: number): WasmWallet;
    /**
     * The mnemonic, for the explicit backup screen only.
     */
    mnemonic(): string;
    /**
     * Open a sealed blob. Static constructor; the JS side re-opens per
     * interaction rather than holding a session in a worker that may die.
     */
    static open(blob: Uint8Array | number[], passphrase: string): WasmWallet;
    /**
     * EIP-191 `personal_sign`. Returns 65 bytes r||s||v as hex, which is what
     * JSON-RPC `eth_sign`-style callers expect.
     */
    personal_sign(message: Uint8Array | number[], account: number, index: number): string;
    /**
     * Restore from an existing phrase and optional BIP-39 passphrase.
     */
    static restore(phrase: string, passphrase: string): WasmWallet;
    /**
     * Seal this wallet into an encrypted blob (Argon2id + XChaCha20-Poly1305).
     */
    seal(passphrase: string): Uint8Array;
    /**
     * EIP-712: sign a caller-supplied digest. The *hashing* of typed data is
     * done in JS by the provider shim (it needs the full type tree), so this
     * only ever sees a 32-byte digest.
     */
    sign_digest(digest_hex: string, account: number, index: number): string;
    /**
     * Sign an EIP-1559 transaction; returns raw bytes as hex.
     *
     * Every numeric argument is a decimal string. That is not stylistic:
     * wasm-bindgen maps `u64` to JS `BigInt`, so a caller writing the natural
     * `sign_eip1559(1, ...)` throws `Cannot convert 1 to a BigInt`. Strings
     * keep the JS API uniform and avoid the 2^53 precision cliff entirely.
     */
    sign_eip1559(chain_id: string, nonce: string, max_priority_fee_per_gas: string, max_fee_per_gas: string, gas_limit: string, to: string, value: string, data_hex: string, account: number, index: number): string;
    /**
     * Sign a legacy EIP-155 transaction; returns raw bytes as hex.
     */
    sign_legacy(chain_id: string, nonce: string, gas_price: string, gas_limit: string, to: string, value: string, data_hex: string, account: number, index: number): string;
}

/**
 * The chain ids this build can derive for.
 *
 * Returns a real `Vec<String>` (a JS array), not a hand-built JSON string —
 * hand-built JSON in an FFI surface is a parsing bug waiting to happen and
 * forces every caller to `JSON.parse` something the binding layer could have
 * typed for them.
 */
export function supported_chain_ids(): string[];

/**
 * Library version, useful for cache-busting the extension bundle.
 */
export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmwallet_free: (a: number, b: number) => void;
    readonly supported_chain_ids: () => [number, number];
    readonly version: () => [number, number];
    readonly wasmwallet_address: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_create: (a: number) => [number, number, number];
    readonly wasmwallet_mnemonic: (a: number) => [number, number];
    readonly wasmwallet_open: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_personal_sign: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_restore: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_seal: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmwallet_sign_digest: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_sign_eip1559: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number, r: number, s: number) => [number, number, number, number];
    readonly wasmwallet_sign_legacy: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
