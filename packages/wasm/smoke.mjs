import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import * as c from "./index.js";

c.initializeSync(readFileSync(new URL("./pkg/cicada_wasm_bg.wasm", import.meta.url)));

const ABANDON = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const w = c.Wallet.restore(ABANDON);
const evm = w.address("eth");
assert.equal(evm, "0x9858EfFD232B4033E47d90003D41EC34EcaEda94");
assert.equal(c.apiVersion(), c.API_VERSION);
assert.deepEqual(new Set(c.errorCodes()).size, c.errorCodes().length);

assert.equal(w.kdfParams(), null);
const mobileVault = w.seal("pw", "mobile");
const openedMobile = c.Wallet.open(mobileVault, "pw");
const mp = openedMobile.kdfParams();
assert.equal(mp.profile, "mobile");
assert.equal(c.needsRekey(mp, "owasp"), true);
assert.equal(c.needsRekey(mp, "mobile"), false);
const owaspVault = openedMobile.seal("pw", "owasp");
openedMobile.free();
const openedOwasp = c.Wallet.open(owaspVault, "pw");
assert.equal(openedOwasp.kdfParams().profile, "owasp");
assert.equal(c.needsRekey(openedOwasp.kdfParams(), "owasp"), false);
openedOwasp.free();

const prf = new Uint8Array(32).fill(0x5a);
const prfVault = w.sealWithKey(prf);
const openedPrf = c.Wallet.openWithKey(prfVault, prf);
assert.equal(openedPrf.address("eth"), evm);
assert.equal(openedPrf.kdfParams(), null);
openedPrf.free();
assert.throws(() => c.Wallet.openWithKey(prfVault, new Uint8Array(32).fill(0x5b)), (e) => c.isCicadaError(e) && e.code === "bad_passphrase");

try {
  c.validateAddress("eth", "0x12");
  assert.fail("expected error");
} catch (e) {
  assert.ok(c.isCicadaError(e));
  assert.equal(e.code, "invalid_address");
}

const balance = c.dollarBalance([
  { token: "base:usdc", units: "2500000" },
  { token: "solana:usdc", units: "1000000", frozen: true },
]);
assert.equal(balance.total.display, "$2.50");
assert.equal(balance.frozen.exact, "1.00");

const endpoints = { base: "https://base.example", bsc: "https://bsc.example/" };
const addresses = { evm };
const qs = c.holdingsQueries(addresses).filter((q) => q.network in endpoints);
const fakeFetch = async (url, init) => {
  const body = JSON.parse(init.body);
  const answer = (b) => {
    const r = { jsonrpc: "2.0", id: b.id };
    if (b.method === "eth_call") r.result = url.includes("base") && b.id === "bal:base:usdc" ? "0x" + (2_500_000).toString(16).padStart(64, "0") : "0x" + "0".repeat(64);
    else if (b.method === "eth_getBalance") r.result = url.includes("bsc") ? "0x100000000000000" : "0x0";
    else if (b.method === "eth_getTransactionCount") r.result = "0x3";
    else if (b.method === "eth_getBlockByNumber") r.result = { baseFeePerGas: "0x0" };
    else if (b.method === "eth_maxPriorityFeePerGas") r.result = "0x3b9aca00";
    else if (b.method === "eth_estimateGas") r.result = "0xc350";
    else r.error = { message: "unexpected " + b.method };
    return r;
  };
  return { status: 200, json: async () => (Array.isArray(body) ? body.map(answer) : answer(body)) };
};
const h = c.holdingsFromResponses(await c.runQueries(qs, endpoints, fakeFetch));
assert.deepEqual(h.holdings, [{ token: "base:usdc", units: "2500000", frozen: false }]);
assert.deepEqual(h.gasNetworks, ["bsc"]);
assert.deepEqual(h.failed, []);

const held = [...h.holdings, { token: "bsc:usdt", units: "2000000000000000000" }];
const diag = c.diagnoseSend(held, [{ network: "evm", address: "0x1111111111111111111111111111111111111111" }], "4", []);
assert.equal(diag.ok, false);
assert.equal(diag.reason, "needs_gas");
assert.equal(diag.needsGas[0].network, "bsc");
assert.equal(diag.needsGas[0].symbol, "BNB");
const plan = c.planSend(held, [{ network: "evm", address: "0x1111111111111111111111111111111111111111" }], "4", h.gasNetworks);
assert.deepEqual(plan.map((l) => l.token), ["base:usdc", "bsc:usdt"]);
const responses = await c.runQueries(c.prepareQueries(plan, addresses), endpoints, fakeFetch);
const legs = c.prepareSend(plan, addresses, responses, 1_790_000_000);
assert.throws(
  () => c.prepareSend(plan, addresses, responses.map((r) => (r.id === "native:bsc" ? { ...r, result: "0x10" } : r)), 1_790_000_000),
  (e) => c.isCicadaError(e) && e.code === "rejected" && e.message.includes("insufficient BNB"),
);
assert.equal(legs[0].gasless, true);
const auth = w.signUsdAuthorization({ ...legs[0].authorization }, 1_790_000_000);
assert.match(auth.signature, /^0x[0-9a-f]{130}$/);
assert.equal(legs[1].tx.nonce, 3);
const signed = w.signTransaction(legs[1].chain, legs[1].tx);
const send = c.broadcastQuery(legs[1].network, signed.raw);
assert.equal(send.body.method, "eth_sendRawTransaction");
assert.equal(c.broadcastResult("bsc", { id: send.id, result: signed.id }), signed.id);
const sq = c.statusQuery("bsc", signed.id);
assert.equal(sq.body.method, "eth_getTransactionReceipt");
assert.deepEqual(c.statusResult("bsc", { id: sq.id, result: null }), { state: "pending" });
assert.deepEqual(
  c.statusResult("bsc", { id: sq.id, result: { status: "0x1", blockNumber: "0x2a" } }),
  { state: "confirmed", block: 42 },
);
assert.deepEqual(
  c.statusResult("bsc", { id: sq.id, result: { status: "0x0", blockNumber: "0x2a" } }),
  { state: "failed", block: 42, error: "transaction reverted" },
);
w.free();
console.log(`@cicada/wallet ${c.version()} api ${c.apiVersion()}: smoke ok`);
