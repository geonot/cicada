import * as cicada from "@cicada/wallet";
import {
  WalletLockedError,
  type Account,
  type Addresses,
  type Balance,
  type ChainId,
  type CoreAdapter,
  type DollarToken,
  type ErrorCode,
  type FetchFn,
  type Holding,
  type Holdings,
  type Json,
  type KdfParams,
  type KdfProfile,
  type MnemonicWordCount,
  type Network,
  type PayRequest,
  type PayRequestSpec,
  type Plan,
  type PreparedLeg,
  type ProvenBalance,
  type Query,
  type Rail,
  type Review,
  type RpcResponse,
  type SendDiagnosis,
  type SignedPsbt,
  type SignedTransaction,
  type TokenId,
  type TxStatus,
  type Usd,
  type UsdAuthorization,
  type UsdAuthorizationRequest,
  type ValidatedAddress,
} from "./core";

export type WasmInitSource = Parameters<typeof cicada.initialize>[0];

export interface WasmCoreAdapterOptions {
  wasmSource?: WasmInitSource;
}

/**
 * CoreAdapter implementation backed by the `@cicada/wallet` WebAssembly build.
 */
export class WasmCoreAdapter implements CoreAdapter {
  private readonly wasmSource?: WasmInitSource;
  private wallet: cicada.Wallet | null = null;
  private initialized = false;

  constructor(options: WasmCoreAdapterOptions = {}) {
    this.wasmSource = options.wasmSource;
  }

  async initialize(): Promise<void> {
    if (this.initialized) return;
    await cicada.initialize(this.wasmSource);
    this.initialized = true;
  }

  private async ensureReady(): Promise<void> {
    if (!this.initialized) {
      await this.initialize();
    }
  }

  private requireWallet(): cicada.Wallet {
    if (!this.wallet) {
      throw new WalletLockedError();
    }
    return this.wallet;
  }

  private replaceWallet(next: cicada.Wallet): void {
    if (this.wallet) {
      this.wallet.free();
    }
    this.wallet = next;
  }

  isUnlocked(): boolean {
    return this.wallet !== null;
  }

  async version(): Promise<string> {
    await this.ensureReady();
    return cicada.version();
  }

  async apiVersion(): Promise<number> {
    await this.ensureReady();
    return cicada.apiVersion();
  }

  async errorCodes(): Promise<ErrorCode[]> {
    await this.ensureReady();
    return cicada.errorCodes();
  }

  async supportedChains(): Promise<ChainId[]> {
    await this.ensureReady();
    return cicada.supportedChains();
  }

  async generate(words?: MnemonicWordCount): Promise<void> {
    await this.ensureReady();
    this.replaceWallet(cicada.Wallet.generate(words));
  }

  async restore(phrase: string, passphrase?: string): Promise<void> {
    await this.ensureReady();
    this.replaceWallet(cicada.Wallet.restore(phrase, passphrase));
  }

  async open(vault: Uint8Array, passphrase: string): Promise<void> {
    await this.ensureReady();
    this.replaceWallet(cicada.Wallet.open(vault, passphrase));
  }

  async openWithKey(vault: Uint8Array, key: Uint8Array): Promise<void> {
    await this.ensureReady();
    this.replaceWallet(cicada.Wallet.openWithKey(vault, key));
  }

  async lock(): Promise<void> {
    if (this.wallet) {
      this.wallet.free();
      this.wallet = null;
    }
  }

  async seal(passphrase: string, profile?: KdfProfile): Promise<Uint8Array> {
    await this.ensureReady();
    return this.requireWallet().seal(passphrase, profile);
  }

  async sealWithKey(key: Uint8Array): Promise<Uint8Array> {
    await this.ensureReady();
    return this.requireWallet().sealWithKey(key);
  }

  async kdfParams(): Promise<KdfParams | null> {
    await this.ensureReady();
    return this.requireWallet().kdfParams();
  }

  async needsRekey(params: KdfParams, targetProfile: KdfProfile): Promise<boolean> {
    await this.ensureReady();
    return cicada.needsRekey(params, targetProfile);
  }

  async mnemonic(): Promise<string> {
    await this.ensureReady();
    return this.requireWallet().mnemonic();
  }

  async address(chain: ChainId, account?: number, index?: number): Promise<string> {
    await this.ensureReady();
    return this.requireWallet().address(chain, account, index);
  }

  async taprootAddress(account?: number, change?: boolean, index?: number): Promise<string> {
    await this.ensureReady();
    return this.requireWallet().taprootAddress(account, change, index);
  }

  async validateAddress(chain: ChainId, address: string): Promise<ValidatedAddress> {
    await this.ensureReady();
    return cicada.validateAddress(chain, address);
  }

  async importPrivateKey(chain: ChainId, key: string, label: string): Promise<Account> {
    await this.ensureReady();
    return this.requireWallet().importPrivateKey(chain, key, label);
  }

  async addWatchOnly(chain: ChainId, addressOrXpub: string, label: string): Promise<Account> {
    await this.ensureReady();
    return this.requireWallet().addWatchOnly(chain, addressOrXpub, label);
  }

  async accounts(): Promise<Account[]> {
    await this.ensureReady();
    return this.requireWallet().accounts();
  }

  async removeAccount(id: number): Promise<void> {
    await this.ensureReady();
    this.requireWallet().removeAccount(id);
  }

  async accountAddress(id: number, change?: boolean, index?: number): Promise<string> {
    await this.ensureReady();
    return this.requireWallet().accountAddress(id, change, index);
  }

  async dollarTokens(): Promise<DollarToken[]> {
    await this.ensureReady();
    return cicada.dollarTokens();
  }

  async parseUsd(amount: string): Promise<Usd> {
    await this.ensureReady();
    return cicada.parseUsd(amount);
  }

  async dollarBalance(holdings: Holding[]): Promise<Balance> {
    await this.ensureReady();
    return cicada.dollarBalance(holdings);
  }

  async holdingsQueries(addresses: Addresses): Promise<Query[]> {
    await this.ensureReady();
    return cicada.holdingsQueries(addresses);
  }

  async holdingsFromResponses(responses: RpcResponse[]): Promise<Holdings> {
    await this.ensureReady();
    return cicada.holdingsFromResponses(responses);
  }

  async proveDollarBalance(
    token: TokenId,
    holder: string,
    header: Json,
    proof: Json,
    trustedBlockHash?: string,
  ): Promise<ProvenBalance> {
    await this.ensureReady();
    return cicada.proveDollarBalance(token, holder, header, proof, trustedBlockHash);
  }

  async planSend(holdings: Holding[], rails: Rail[], amount: string, gasNetworks: Network[]): Promise<Plan> {
    await this.ensureReady();
    return cicada.planSend(holdings, rails, amount, gasNetworks);
  }

  async diagnoseSend(
    holdings: Holding[],
    rails: Rail[],
    amount: string,
    gasNetworks: Network[],
  ): Promise<SendDiagnosis> {
    await this.ensureReady();
    return cicada.diagnoseSend(holdings, rails, amount, gasNetworks);
  }

  async prepareQueries(plan: Plan, addresses: Addresses): Promise<Query[]> {
    await this.ensureReady();
    return cicada.prepareQueries(plan, addresses);
  }

  async prepareSend(plan: Plan, addresses: Addresses, responses: RpcResponse[], now?: number): Promise<PreparedLeg[]> {
    await this.ensureReady();
    return cicada.prepareSend(plan, addresses, responses, now);
  }

  async signUsdAuthorization(
    request: UsdAuthorizationRequest,
    now?: number,
    account?: number,
    index?: number,
  ): Promise<UsdAuthorization> {
    await this.ensureReady();
    return this.requireWallet().signUsdAuthorization(request, now, account, index);
  }

  async signTransaction(chain: ChainId, tx: Json, account?: number, index?: number): Promise<SignedTransaction> {
    await this.ensureReady();
    return this.requireWallet().signTransaction(chain, tx, account, index);
  }

  async signWithAccount(id: number, tx: Json): Promise<SignedTransaction> {
    await this.ensureReady();
    return this.requireWallet().signWithAccount(id, tx);
  }

  async signPsbt(psbt: Uint8Array): Promise<SignedPsbt> {
    await this.ensureReady();
    return this.requireWallet().signPsbt(psbt);
  }

  async personalSign(message: string | Uint8Array, account?: number, index?: number): Promise<Uint8Array> {
    await this.ensureReady();
    return this.requireWallet().personalSign(message, account, index);
  }

  async signTypedData(typed: Json, account?: number, index?: number): Promise<Uint8Array> {
    await this.ensureReady();
    return this.requireWallet().signTypedData(typed, account, index);
  }

  async evmReplacement(tx: Json, cancel: boolean, fees?: Json, account?: number, index?: number): Promise<Json> {
    await this.ensureReady();
    return this.requireWallet().evmReplacement(tx, cancel, fees, account, index);
  }

  async broadcastQuery(network: Network, raw: Uint8Array): Promise<Query> {
    await this.ensureReady();
    return cicada.broadcastQuery(network, raw);
  }

  async broadcastResult(network: Network, response: RpcResponse | Json): Promise<string> {
    await this.ensureReady();
    return cicada.broadcastResult(network, response);
  }

  async statusQuery(network: Network, txid: string): Promise<Query> {
    await this.ensureReady();
    return cicada.statusQuery(network, txid);
  }

  async statusResult(network: Network, response: RpcResponse | Json): Promise<TxStatus> {
    await this.ensureReady();
    return cicada.statusResult(network, response);
  }

  async runQueries(
    queries: Query[],
    endpoints: Partial<Record<Network, string>>,
    fetchImpl?: FetchFn,
  ): Promise<RpcResponse[]> {
    await this.ensureReady();
    return cicada.runQueries(queries, endpoints, fetchImpl);
  }

  async createPayRequest(spec: PayRequestSpec, account?: number, index?: number): Promise<string> {
    await this.ensureReady();
    return this.requireWallet().createPayRequest(spec, account, index);
  }

  async readPayRequest(uri: string, now?: number): Promise<PayRequest> {
    await this.ensureReady();
    return cicada.readPayRequest(uri, now);
  }

  async reviewEvmTransaction(tx: Json, account?: number, index?: number): Promise<Review> {
    await this.ensureReady();
    return this.requireWallet().reviewEvmTransaction(tx, account, index);
  }

  async reviewTypedData(typed: Json, expectedChainId?: number, now?: number): Promise<Review> {
    await this.ensureReady();
    return cicada.reviewTypedData(typed, expectedChainId, now);
  }

  async reviewPersonalMessage(message: string | Uint8Array): Promise<Review> {
    await this.ensureReady();
    return cicada.reviewPersonalMessage(message);
  }
}
