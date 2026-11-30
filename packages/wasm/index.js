import init, * as w from "./pkg/cicada_wasm.js";

export const API_VERSION = 1;

let ready = null;

function checkVersion() {
  const got = w.apiVersion();
  if (got !== API_VERSION) throw new Error(`@cicada/wallet expects API ${API_VERSION}, wasm reports ${got}`);
}

export function initialize(source) {
  ready ??= init(source === undefined ? undefined : { module_or_path: source }).then(checkVersion);
  return ready;
}

export function initializeSync(bytesOrModule) {
  w.initSync({ module: bytesOrModule });
  checkVersion();
  ready = Promise.resolve();
}

const j = JSON.stringify;
const p = JSON.parse;
const signed = (s) => ({ raw: s.raw, id: s.id, signature: s.signature, vsize: s.vsize });

export class Wallet {
  #w;
  constructor(inner) {
    this.#w = inner;
  }
  static generate(words = 12) {
    return new Wallet(w.WasmWallet.generate(words));
  }
  static restore(phrase, passphrase = "") {
    return new Wallet(w.WasmWallet.restore(phrase, passphrase));
  }
  static open(vault, passphrase) {
    return new Wallet(w.WasmWallet.open(vault, passphrase));
  }
  static openWithKey(vault, key) {
    return new Wallet(w.WasmWallet.openWithKey(vault, key));
  }
  seal(passphrase, profile) {
    return this.#w.seal(passphrase, profile);
  }
  sealWithKey(key) {
    return this.#w.sealWithKey(key);
  }
  kdfParams() {
    const raw = this.#w.kdfParams();
    return raw === undefined ? null : p(raw);
  }
  mnemonic() {
    return this.#w.mnemonic();
  }
  address(chain, account = 0, index = 0) {
    return this.#w.address(chain, account, index);
  }
  taprootAddress(account = 0, change = false, index = 0) {
    return this.#w.taprootAddress(account, change, index);
  }
  signTransaction(chain, tx, account = 0, index = 0) {
    const s = this.#w.signTransaction(chain, j(tx), account, index);
    try {
      return signed(s);
    } finally {
      s.free();
    }
  }
  signPsbt(psbt) {
    const s = this.#w.signPsbt(psbt);
    try {
      const tx = s.transaction;
      return {
        psbt: s.psbt,
        signedInputs: Array.from(s.signedInputs),
        fee: s.fee,
        outputs: p(s.outputsJson),
        transaction: tx ? signed(tx) : undefined,
      };
    } finally {
      s.free();
    }
  }
  personalSign(message, account = 0, index = 0) {
    const m = typeof message === "string" ? new TextEncoder().encode(message) : message;
    return this.#w.personalSign(m, account, index);
  }
  signTypedData(typed, account = 0, index = 0) {
    return this.#w.signTypedData(j(typed), account, index);
  }
  reviewEvmTransaction(tx, account = 0, index = 0) {
    return p(this.#w.reviewEvmTransaction(j(tx), account, index));
  }
  evmReplacement(tx, cancel, fees, account = 0, index = 0) {
    return p(this.#w.evmReplacement(j(tx), cancel, fees === undefined ? undefined : j(fees), account, index));
  }
  importPrivateKey(chain, key, label) {
    return p(this.#w.importPrivateKey(chain, key, label));
  }
  addWatchOnly(chain, addressOrXpub, label) {
    return p(this.#w.addWatchOnly(chain, addressOrXpub, label));
  }
  accounts() {
    return p(this.#w.accountsJson());
  }
  removeAccount(id) {
    this.#w.removeAccount(id);
  }
  accountAddress(id, change = false, index = 0) {
    return this.#w.accountAddress(id, change, index);
  }
  signWithAccount(id, tx) {
    const s = this.#w.signWithAccount(id, j(tx));
    try {
      return signed(s);
    } finally {
      s.free();
    }
  }
  signUsdAuthorization(request, now = nowSeconds(), account = 0, index = 0) {
    return p(this.#w.signUsdAuthorization(j(request), now, account, index));
  }
  createPayRequest(spec, account = 0, index = 0) {
    return this.#w.createPayRequest(j(spec), account, index);
  }
  free() {
    this.#w.free();
  }
  [Symbol.dispose]() {
    this.free();
  }
}

export function nowSeconds() {
  return Math.floor(Date.now() / 1000);
}

export const version = () => w.version();
export const apiVersion = () => w.apiVersion();
export const errorCodes = () => w.errorCodes();
export const needsRekey = (params, targetProfile) => w.needsRekey(j(params), targetProfile);
export const supportedChains = () => w.supportedChains();
export const validateAddress = (chain, address) => p(w.validateAddress(chain, address));
export const dollarTokens = () => p(w.dollarTokens());
export const parseUsd = (amount) => p(w.parseUsd(amount));
export const dollarBalance = (holdings) => p(w.dollarBalance(j(holdings)));
export const planSend = (holdings, rails, amount, gasNetworks) =>
  p(w.planSend(j(holdings), j(rails), amount, j(gasNetworks)));
export const diagnoseSend = (holdings, rails, amount, gasNetworks) =>
  p(w.diagnoseSend(j(holdings), j(rails), amount, j(gasNetworks)));
export const readPayRequest = (uri, now = nowSeconds()) => p(w.readPayRequest(uri, now));
export const reviewTypedData = (typed, expectedChainId, now = nowSeconds()) =>
  p(w.reviewTypedData(j(typed), expectedChainId, now));
export const reviewPersonalMessage = (message) =>
  p(w.reviewPersonalMessage(typeof message === "string" ? new TextEncoder().encode(message) : message));
export const proveDollarBalance = (token, holder, header, proof, trustedBlockHash) =>
  p(w.proveDollarBalance(token, holder, j(header), j(proof), trustedBlockHash));
export const holdingsQueries = (addresses) => p(w.holdingsQueries(j(addresses)));
export const holdingsFromResponses = (responses) => p(w.holdingsFromResponses(j(responses)));
export const prepareQueries = (plan, addresses) => p(w.prepareQueries(j(plan), j(addresses)));
export const prepareSend = (plan, addresses, responses, now = nowSeconds()) =>
  p(w.prepareSend(j(plan), j(addresses), j(responses), now));
export const broadcastQuery = (network, raw) => p(w.broadcastQuery(network, raw));
export const broadcastResult = (network, response) => w.broadcastResult(network, j(response));
export const statusQuery = (network, txid) => p(w.statusQuery(network, txid));
export const statusResult = (network, response) => p(w.statusResult(network, j(response)));

export function isCicadaError(e) {
  return e instanceof Error && e.name === "CicadaError" && typeof e.code === "string";
}

export async function runQueries(queries, endpoints, fetchImpl = fetch) {
  const groups = new Map();
  for (const q of queries) {
    const base = endpoints[q.network];
    if (!base) throw new Error(`no endpoint for ${q.network}`);
    const url = base.replace(/\/$/, "") + q.path;
    const key = q.network !== "tron" && q.body.jsonrpc ? url : `${url}#${q.id}`;
    if (!groups.has(key)) groups.set(key, [url]);
    groups.get(key).push(q);
  }
  const out = [];
  await Promise.all(
    [...groups.values()].map(async ([url, ...qs]) => {
      const res = await fetchImpl(url, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: j(qs.length === 1 ? qs[0].body : qs.map((q) => q.body)),
      });
      const body = await res.json().catch(() => undefined);
      for (const q of qs) {
        const r = Array.isArray(body) ? body.find((x) => x && x.id === q.id) : qs.length === 1 ? body : undefined;
        out.push(r ? { ...r, id: q.id } : { id: q.id, error: { message: `HTTP ${res.status}: no response` } });
      }
    }),
  );
  return out;
}
