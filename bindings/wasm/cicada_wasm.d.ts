/* tslint:disable */
/* eslint-disable */

export class SignedTransaction {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    id: string;
    get raw(): Uint8Array;
    set raw(value: Uint8Array | number[]);
    get signature(): Uint8Array | undefined;
    set signature(value: Uint8Array | number[] | null | undefined);
}

export class WasmWallet {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    address(chain: string, account: number, index: number): string;
    static generate(words: number): WasmWallet;
    mnemonic(): string;
    static open(vault: Uint8Array | number[], passphrase: string): WasmWallet;
    personalSign(message: Uint8Array | number[], account: number, index: number): Uint8Array;
    static restore(phrase: string, passphrase: string): WasmWallet;
    seal(passphrase: string): Uint8Array;
    signTransaction(chain: string, tx_json: string, account: number, index: number): SignedTransaction;
    signTypedData(typed_json: string, account: number, index: number): Uint8Array;
}

export function supportedChains(): string[];

export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_get_signedtransaction_id: (a: number) => [number, number];
    readonly __wbg_get_signedtransaction_raw: (a: number) => [number, number];
    readonly __wbg_get_signedtransaction_signature: (a: number) => [number, number];
    readonly __wbg_set_signedtransaction_id: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedtransaction_raw: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedtransaction_signature: (a: number, b: number, c: number) => void;
    readonly __wbg_signedtransaction_free: (a: number, b: number) => void;
    readonly __wbg_wasmwallet_free: (a: number, b: number) => void;
    readonly supportedChains: () => [number, number];
    readonly version: () => [number, number];
    readonly wasmwallet_address: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_generate: (a: number) => [number, number, number];
    readonly wasmwallet_mnemonic: (a: number) => [number, number];
    readonly wasmwallet_open: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_personalSign: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_restore: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_seal: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmwallet_signTransaction: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
    readonly wasmwallet_signTypedData: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_drop_slice: (a: number, b: number) => void;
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
