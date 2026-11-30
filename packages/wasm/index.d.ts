export declare const API_VERSION: 1;

export type ChainId = "btc" | "bch" | "ltc" | "doge" | "eth" | "trx" | "xrp" | "sol" | "xlm" | "sui" | "apt" | "near" | "ton";
export type Network =
  | "ethereum"
  | "base"
  | "arbitrum"
  | "optimism"
  | "polygon"
  | "avalanche"
  | "bsc"
  | "solana"
  | "tron";
export type TokenId = `${Network}:${string}`;
export type Decimal = string;
export type Json = null | boolean | number | string | Json[] | { [k: string]: Json };

export type ErrorCode =
  | "mnemonic"
  | "derivation_path"
  | "invalid_private_key"
  | "invalid_address"
  | "invalid_input"
  | "vault_corrupt"
  | "vault_version"
  | "bad_passphrase"
  | "rejected"
  | "crypto"
  | "invalid_json"
  | "unknown_chain";

export interface CicadaError extends Error {
  name: "CicadaError";
  code: ErrorCode;
}

export type KdfProfile = "owasp" | "mobile";

export interface KdfParams {
  mCost: number;
  tCost: number;
  pCost: number;
  profile: KdfProfile | null;
}

export interface SignedTransaction {
  raw: Uint8Array;
  id: string;
  signature?: Uint8Array;
  vsize?: number;
}

export interface PsbtOutput {
  address: string | null;
  script: string;
  value: Decimal;
  change: boolean;
}

export interface SignedPsbt {
  psbt: Uint8Array;
  signedInputs: number[];
  fee: Decimal;
  outputs: PsbtOutput[];
  transaction?: SignedTransaction;
}

export interface Account {
  id: number;
  chain: ChainId;
  kind: string;
  label: string;
  address: string;
  canSign: boolean;
}

export interface ValidatedAddress {
  normalized: string;
  kind: string;
  tag: number | null;
}

export interface Review {
  action: string;
  details: Record<string, Json>;
  flags: string[];
}

export interface Usd {
  micros: Decimal;
  exact: string;
  display: string;
}

export interface DollarToken {
  id: TokenId;
  network: Network;
  symbol: string;
  contract: string;
  decimals: number;
  chainId: number | null;
  gasless: boolean;
}

export interface Holding {
  token: TokenId;
  units: Decimal;
  frozen?: boolean;
}

export interface Balance {
  total: Usd;
  frozen: Usd;
  rows: { token: TokenId; network: Network; symbol: string; usd: Usd; frozen: boolean }[];
}

export interface Rail {
  network: Network | "evm";
  address: string;
  tokens?: string[];
}

export type Leg =
  | { token: TokenId; network: Network; usd: string; gasless: true; method: "eip3009"; to: string; amount: string }
  | { token: TokenId; network: Network; usd: string; gasless: false; method: "transfer"; chain: "eth" | "sol" | "trx"; tx: Json };

export type Plan = Leg[];

export interface GasNeed {
  network: Network;
  minNative: Decimal;
  unit: "wei" | "lamports" | "sun";
  symbol: string;
  blockedUsd: Usd;
}

export type SendDiagnosis =
  | { ok: true; legs: Plan }
  | {
      ok: false;
      reason: "insufficient_funds" | "needs_gas" | "no_shared_rail";
      message: string;
      available: Usd;
      total: Usd;
      shortfall: Usd;
      needsGas: GasNeed[];
    };

export interface Addresses {
  evm?: string;
  solana?: string;
  tron?: string;
}

export interface Query {
  id: string;
  network: Network;
  path: string;
  body: Json;
}

export interface RpcResponse {
  id: string;
  result?: Json;
  error?: { code?: number; message: string };
  [k: string]: Json | undefined;
}

export interface Holdings {
  holdings: Holding[];
  native: Partial<Record<Network, Decimal>>;
  gasNetworks: Network[];
  failed: { id: string; code: ErrorCode; message: string }[];
}

export type PreparedLeg =
  | { token: TokenId; network: Network; usd: string; gasless: true; authorization: { token: TokenId; to: string; amount: string } }
  | {
      token: TokenId;
      network: Network;
      usd: string;
      gasless: false;
      chain: "eth" | "sol" | "trx";
      tx: Json;
      maxFee: { amount: Decimal; unit: "wei" | "lamports" | "sun"; excludes?: string };
    };

export interface UsdAuthorizationRequest {
  token: TokenId;
  to: string;
  amount: string;
  validAfter?: number;
  validBefore?: number;
  nonce?: string;
}

export interface UsdAuthorization {
  token: TokenId;
  typedData: Json;
  signature: string;
  v: number;
  r: string;
  s: string;
}

export interface PayRequestSpec {
  rails: Rail[];
  amount?: string;
  name?: string;
  memo?: string;
  id?: string;
  expires?: number;
}

export interface PayRequest {
  v: 1;
  signer: string;
  rails: Rail[];
  amount?: string;
  amountUsd?: Usd;
  name?: string;
  memo?: string;
  id?: string;
  expires?: number;
  links: Partial<Record<TokenId, string>>;
}

export interface ProvenBalance {
  token: TokenId;
  holder: string;
  block: number;
  blockHash: string;
  units: Decimal;
  usd: Usd;
  blacklisted: boolean;
  implementation: string;
  headerTrusted: boolean;
}

export declare function initialize(source?: string | URL | Request | Response | BufferSource | WebAssembly.Module): Promise<void>;
export declare function initializeSync(bytesOrModule: BufferSource | WebAssembly.Module): void;

export declare class Wallet {
  private constructor();
  static generate(words?: 12 | 15 | 18 | 21 | 24): Wallet;
  static restore(phrase: string, passphrase?: string): Wallet;
  static open(vault: Uint8Array, passphrase: string): Wallet;
  static openWithKey(vault: Uint8Array, key: Uint8Array): Wallet;
  seal(passphrase: string, profile?: KdfProfile): Uint8Array;
  sealWithKey(key: Uint8Array): Uint8Array;
  kdfParams(): KdfParams | null;
  mnemonic(): string;
  address(chain: ChainId, account?: number, index?: number): string;
  taprootAddress(account?: number, change?: boolean, index?: number): string;
  signTransaction(chain: ChainId, tx: Json, account?: number, index?: number): SignedTransaction;
  signPsbt(psbt: Uint8Array): SignedPsbt;
  personalSign(message: string | Uint8Array, account?: number, index?: number): Uint8Array;
  signTypedData(typed: Json, account?: number, index?: number): Uint8Array;
  reviewEvmTransaction(tx: Json, account?: number, index?: number): Review;
  evmReplacement(tx: Json, cancel: boolean, fees?: Json, account?: number, index?: number): Json;
  importPrivateKey(chain: ChainId, key: string, label: string): Account;
  addWatchOnly(chain: ChainId, addressOrXpub: string, label: string): Account;
  accounts(): Account[];
  removeAccount(id: number): void;
  accountAddress(id: number, change?: boolean, index?: number): string;
  signWithAccount(id: number, tx: Json): SignedTransaction;
  signUsdAuthorization(request: UsdAuthorizationRequest, now?: number, account?: number, index?: number): UsdAuthorization;
  createPayRequest(spec: PayRequestSpec, account?: number, index?: number): string;
  free(): void;
  [Symbol.dispose](): void;
}

export declare function nowSeconds(): number;
export declare function version(): string;
export declare function apiVersion(): number;
export declare function errorCodes(): ErrorCode[];
export declare function needsRekey(params: KdfParams, targetProfile: KdfProfile): boolean;
export declare function isCicadaError(e: unknown): e is CicadaError;
export declare function supportedChains(): ChainId[];
export declare function validateAddress(chain: ChainId, address: string): ValidatedAddress;
export declare function dollarTokens(): DollarToken[];
export declare function parseUsd(amount: string): Usd;
export declare function dollarBalance(holdings: Holding[]): Balance;
export declare function planSend(holdings: Holding[], rails: Rail[], amount: string, gasNetworks: Network[]): Plan;
export declare function diagnoseSend(holdings: Holding[], rails: Rail[], amount: string, gasNetworks: Network[]): SendDiagnosis;
export declare function readPayRequest(uri: string, now?: number): PayRequest;
export declare function reviewTypedData(typed: Json, expectedChainId?: number, now?: number): Review;
export declare function reviewPersonalMessage(message: string | Uint8Array): Review;
export declare function proveDollarBalance(token: TokenId, holder: string, header: Json, proof: Json, trustedBlockHash?: string): ProvenBalance;
export declare function holdingsQueries(addresses: Addresses): Query[];
export declare function holdingsFromResponses(responses: RpcResponse[]): Holdings;
export declare function prepareQueries(plan: Plan, addresses: Addresses): Query[];
export declare function prepareSend(plan: Plan, addresses: Addresses, responses: RpcResponse[], now?: number): PreparedLeg[];
export interface TxStatus {
  state: "pending" | "confirmed" | "failed";
  block?: number;
  error?: string;
}

export declare function broadcastQuery(network: Network, raw: Uint8Array): Query;
export declare function broadcastResult(network: Network, response: RpcResponse | Json): string;
export declare function statusQuery(network: Network, txid: string): Query;
export declare function statusResult(network: Network, response: RpcResponse | Json): TxStatus;
export declare function runQueries(
  queries: Query[],
  endpoints: Partial<Record<Network, string>>,
  fetchImpl?: typeof fetch,
): Promise<RpcResponse[]>;
