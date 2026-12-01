import type {
  Account,
  Addresses,
  Balance,
  ChainId,
  CicadaError,
  Decimal,
  DollarToken,
  ErrorCode,
  Holding,
  Holdings,
  Json,
  KdfParams,
  KdfProfile,
  Leg,
  Network,
  PayRequest,
  PayRequestSpec,
  Plan,
  PreparedLeg,
  ProvenBalance,
  PsbtOutput,
  Query,
  Rail,
  Review,
  RpcResponse,
  SendDiagnosis,
  SignedPsbt,
  SignedTransaction,
  TokenId,
  TxStatus,
  Usd,
  UsdAuthorization,
  UsdAuthorizationRequest,
  ValidatedAddress,
  GasNeed,
} from "@cicada/wallet";

export { API_VERSION, isCicadaError, nowSeconds } from "@cicada/wallet";

export type {
  Account,
  Addresses,
  Balance,
  ChainId,
  CicadaError,
  Decimal,
  DollarToken,
  ErrorCode,
  GasNeed,
  Holding,
  Holdings,
  Json,
  KdfParams,
  KdfProfile,
  Leg,
  Network,
  PayRequest,
  PayRequestSpec,
  Plan,
  PreparedLeg,
  ProvenBalance,
  PsbtOutput,
  Query,
  Rail,
  Review,
  RpcResponse,
  SendDiagnosis,
  SignedPsbt,
  SignedTransaction,
  TokenId,
  TxStatus,
  Usd,
  UsdAuthorization,
  UsdAuthorizationRequest,
  ValidatedAddress,
};

export type MnemonicWordCount = 12 | 15 | 18 | 21 | 24;

export type FetchFn = typeof globalThis.fetch;

/** Thrown when a wallet-scoped CoreAdapter method is called while locked. */
export class WalletLockedError extends Error {
  override readonly name = "WalletLockedError";

  constructor(message = "Wallet is locked") {
    super(message);
  }
}

export function isWalletLockedError(error: unknown): error is WalletLockedError {
  return error instanceof Error && error.name === "WalletLockedError";
}

/**
 * Unified async interface to the Rust wallet core.
 *
 * Implemented over `@cicada/wallet` (WASM) for web and browser extensions,
 * and over Tauri IPC commands for desktop, iOS, and Android.
 */
export interface CoreAdapter {
  // Initialization & core metadata
  initialize(): Promise<void>;
  version(): Promise<string>;
  apiVersion(): Promise<number>;
  errorCodes(): Promise<ErrorCode[]>;
  supportedChains(): Promise<ChainId[]>;

  // Wallet lifecycle (keys never leave the core except explicit backup reveal)
  isUnlocked(): boolean;
  generate(words?: MnemonicWordCount): Promise<void>;
  restore(phrase: string, passphrase?: string): Promise<void>;
  open(vault: Uint8Array, passphrase: string): Promise<void>;
  openWithKey(vault: Uint8Array, key: Uint8Array): Promise<void>;
  lock(): Promise<void>;
  seal(passphrase: string, profile?: KdfProfile): Promise<Uint8Array>;
  sealWithKey(key: Uint8Array): Promise<Uint8Array>;
  kdfParams(): Promise<KdfParams | null>;
  needsRekey(params: KdfParams, targetProfile: KdfProfile): Promise<boolean>;
  mnemonic(): Promise<string>;

  // Addresses & accounts
  address(chain: ChainId, account?: number, index?: number): Promise<string>;
  taprootAddress(account?: number, change?: boolean, index?: number): Promise<string>;
  validateAddress(chain: ChainId, address: string): Promise<ValidatedAddress>;
  importPrivateKey(chain: ChainId, key: string, label: string): Promise<Account>;
  addWatchOnly(chain: ChainId, addressOrXpub: string, label: string): Promise<Account>;
  accounts(): Promise<Account[]>;
  removeAccount(id: number): Promise<void>;
  accountAddress(id: number, change?: boolean, index?: number): Promise<string>;

  // Dollars & holdings
  dollarTokens(): Promise<DollarToken[]>;
  parseUsd(amount: string): Promise<Usd>;
  dollarBalance(holdings: Holding[]): Promise<Balance>;
  holdingsQueries(addresses: Addresses): Promise<Query[]>;
  holdingsFromResponses(responses: RpcResponse[]): Promise<Holdings>;
  proveDollarBalance(
    token: TokenId,
    holder: string,
    header: Json,
    proof: Json,
    trustedBlockHash?: string,
  ): Promise<ProvenBalance>;

  // Plan / prepare / sign / broadcast / track
  planSend(holdings: Holding[], rails: Rail[], amount: string, gasNetworks: Network[]): Promise<Plan>;
  diagnoseSend(holdings: Holding[], rails: Rail[], amount: string, gasNetworks: Network[]): Promise<SendDiagnosis>;
  prepareQueries(plan: Plan, addresses: Addresses): Promise<Query[]>;
  prepareSend(plan: Plan, addresses: Addresses, responses: RpcResponse[], now?: number): Promise<PreparedLeg[]>;
  signUsdAuthorization(
    request: UsdAuthorizationRequest,
    now?: number,
    account?: number,
    index?: number,
  ): Promise<UsdAuthorization>;
  signTransaction(chain: ChainId, tx: Json, account?: number, index?: number): Promise<SignedTransaction>;
  signWithAccount(id: number, tx: Json): Promise<SignedTransaction>;
  signPsbt(psbt: Uint8Array): Promise<SignedPsbt>;
  personalSign(message: string | Uint8Array, account?: number, index?: number): Promise<Uint8Array>;
  signTypedData(typed: Json, account?: number, index?: number): Promise<Uint8Array>;
  evmReplacement(tx: Json, cancel: boolean, fees?: Json, account?: number, index?: number): Promise<Json>;
  broadcastQuery(network: Network, raw: Uint8Array): Promise<Query>;
  broadcastResult(network: Network, response: RpcResponse | Json): Promise<string>;
  statusQuery(network: Network, txid: string): Promise<Query>;
  statusResult(network: Network, response: RpcResponse | Json): Promise<TxStatus>;
  runQueries(
    queries: Query[],
    endpoints: Partial<Record<Network, string>>,
    fetchImpl?: FetchFn,
  ): Promise<RpcResponse[]>;

  // Signed pay requests
  createPayRequest(spec: PayRequestSpec, account?: number, index?: number): Promise<string>;
  readPayRequest(uri: string, now?: number): Promise<PayRequest>;

  // Human-readable transaction & message review
  reviewEvmTransaction(tx: Json, account?: number, index?: number): Promise<Review>;
  reviewTypedData(typed: Json, expectedChainId?: number, now?: number): Promise<Review>;
  reviewPersonalMessage(message: string | Uint8Array): Promise<Review>;
}
