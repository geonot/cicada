/* tslint:disable */
/* eslint-disable */

export class SignedPsbt {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    fee: string;
    outputsJson: string;
    get psbt(): Uint8Array;
    set psbt(value: Uint8Array | number[]);
    get signedInputs(): Uint32Array;
    set signedInputs(value: Uint32Array | number[]);
    get transaction(): SignedTransaction | undefined;
    set transaction(value: SignedTransaction | null | undefined);
}

export class SignedTransaction {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    id: string;
    get raw(): Uint8Array;
    set raw(value: Uint8Array | number[]);
    get signature(): Uint8Array | undefined;
    set signature(value: Uint8Array | number[] | null | undefined);
    get vsize(): number | undefined;
    set vsize(value: number | null | undefined);
}

export class WasmWallet {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    accountAddress(id: number, change: boolean, index: number): string;
    accountsJson(): string;
    addWatchOnly(chain: string, address_or_xpub: string, label: string): string;
    address(chain: string, account: number, index: number): string;
    createPayRequest(spec_json: string, account: number, index: number): string;
    evmReplacement(tx_json: string, cancel: boolean, fees_json: string | null | undefined, account: number, index: number): string;
    static generate(words: number): WasmWallet;
    importPrivateKey(chain: string, key: string, label: string): string;
    kdfParams(): string | undefined;
    mnemonic(): string;
    static openWithKey(vault: Uint8Array | number[], key: Uint8Array | number[]): WasmWallet;
    static open(vault: Uint8Array | number[], passphrase: string): WasmWallet;
    personalSign(message: Uint8Array | number[], account: number, index: number): Uint8Array;
    removeAccount(id: number): void;
    static restore(phrase: string, passphrase: string): WasmWallet;
    reviewEvmTransaction(tx_json: string, account: number, index: number): string;
    sealWithKey(key: Uint8Array | number[]): Uint8Array;
    seal(passphrase: string, profile?: string | null): Uint8Array;
    signPsbt(psbt: Uint8Array | number[]): SignedPsbt;
    signTransaction(chain: string, tx_json: string, account: number, index: number): SignedTransaction;
    signTypedData(typed_json: string, account: number, index: number): Uint8Array;
    signUsdAuthorization(request_json: string, now: number, account: number, index: number): string;
    signWithAccount(id: number, tx_json: string): SignedTransaction;
    taprootAddress(account: number, change: boolean, index: number): string;
}

export function apiVersion(): number;

export function broadcastQuery(network: string, raw: Uint8Array | number[]): string;

export function broadcastResult(network: string, response_json: string): string;

export function diagnoseSend(holdings_json: string, rails_json: string, amount: string, gas_networks_json: string): string;

export function dollarBalance(holdings_json: string): string;

export function dollarTokens(): string;

export function errorCodes(): string[];

export function holdingsFromResponses(responses_json: string): string;

export function holdingsQueries(addresses_json: string): string;

export function needsRekey(params_json: string, target_profile: string): boolean;

export function parseUsd(amount: string): string;

export function planSend(holdings_json: string, rails_json: string, amount: string, gas_networks_json: string): string;

export function prepareQueries(plan_json: string, addresses_json: string): string;

export function prepareSend(plan_json: string, addresses_json: string, responses_json: string, now: number): string;

export function proveDollarBalance(token: string, holder: string, header_json: string, proof_json: string, trusted_block_hash?: string | null): string;

export function readPayRequest(uri: string, now: number): string;

export function reviewPersonalMessage(message: Uint8Array | number[]): string;

export function reviewTypedData(typed_json: string, expected_chain_id: number | null | undefined, now: number): string;

export function statusQuery(network: string, txid: string): string;

export function statusResult(network: string, response_json: string): string;

export function supportedChains(): string[];

export function validateAddress(chain: string, address: string): string;

export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_get_signedpsbt_fee: (a: number) => [number, number];
    readonly __wbg_get_signedpsbt_outputsJson: (a: number) => [number, number];
    readonly __wbg_get_signedpsbt_psbt: (a: number) => [number, number];
    readonly __wbg_get_signedpsbt_signedInputs: (a: number) => [number, number];
    readonly __wbg_get_signedpsbt_transaction: (a: number) => number;
    readonly __wbg_get_signedtransaction_id: (a: number) => [number, number];
    readonly __wbg_get_signedtransaction_raw: (a: number) => [number, number];
    readonly __wbg_get_signedtransaction_signature: (a: number) => [number, number];
    readonly __wbg_get_signedtransaction_vsize: (a: number) => number;
    readonly __wbg_set_signedpsbt_fee: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedpsbt_outputsJson: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedpsbt_psbt: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedpsbt_signedInputs: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedpsbt_transaction: (a: number, b: number) => void;
    readonly __wbg_set_signedtransaction_id: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedtransaction_raw: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedtransaction_signature: (a: number, b: number, c: number) => void;
    readonly __wbg_set_signedtransaction_vsize: (a: number, b: number) => void;
    readonly __wbg_signedpsbt_free: (a: number, b: number) => void;
    readonly __wbg_signedtransaction_free: (a: number, b: number) => void;
    readonly __wbg_wasmwallet_free: (a: number, b: number) => void;
    readonly apiVersion: () => number;
    readonly broadcastQuery: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly broadcastResult: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly diagnoseSend: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number, number];
    readonly dollarBalance: (a: number, b: number) => [number, number, number, number];
    readonly dollarTokens: () => [number, number];
    readonly errorCodes: () => [number, number];
    readonly holdingsFromResponses: (a: number, b: number) => [number, number, number, number];
    readonly holdingsQueries: (a: number, b: number) => [number, number, number, number];
    readonly needsRekey: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly parseUsd: (a: number, b: number) => [number, number, number, number];
    readonly planSend: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number, number];
    readonly prepareQueries: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly prepareSend: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly proveDollarBalance: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => [number, number, number, number];
    readonly readPayRequest: (a: number, b: number, c: number) => [number, number, number, number];
    readonly reviewPersonalMessage: (a: number, b: number) => [number, number];
    readonly reviewTypedData: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly statusQuery: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly statusResult: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly supportedChains: () => [number, number];
    readonly validateAddress: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly version: () => [number, number];
    readonly wasmwallet_accountAddress: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly wasmwallet_accountsJson: (a: number) => [number, number, number, number];
    readonly wasmwallet_addWatchOnly: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly wasmwallet_address: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_createPayRequest: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_evmReplacement: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number, number];
    readonly wasmwallet_generate: (a: number) => [number, number, number];
    readonly wasmwallet_importPrivateKey: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly wasmwallet_kdfParams: (a: number) => [number, number];
    readonly wasmwallet_mnemonic: (a: number) => [number, number];
    readonly wasmwallet_open: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_openWithKey: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_personalSign: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_removeAccount: (a: number, b: number) => [number, number];
    readonly wasmwallet_restore: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_reviewEvmTransaction: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_seal: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_sealWithKey: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmwallet_signPsbt: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmwallet_signTransaction: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
    readonly wasmwallet_signTypedData: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmwallet_signUsdAuthorization: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly wasmwallet_signWithAccount: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmwallet_taprootAddress: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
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
