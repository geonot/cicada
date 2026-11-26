import { writeFileSync } from 'node:fs';
import * as bitcoin from 'bitcoinjs-lib';
import * as ecc from 'tiny-secp256k1';
import { BIP32Factory } from 'bip32';
import { mnemonicToSeedSync } from 'bip39';

bitcoin.initEccLib(ecc);
const bip32 = BIP32Factory(ecc);
const root = bip32.fromSeed(mnemonicToSeedSync('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about'));
const stranger = bip32.fromSeed(Buffer.alloc(32, 0x99));
const xonly = (pk) => Buffer.from(pk.subarray(1));
const txid = (i) => bitcoin.crypto.sha256(Buffer.from([0x50, i])).toString('hex');

const wpkh = (node) => bitcoin.payments.p2wpkh({ pubkey: Buffer.from(node.publicKey) }).output;
const tr = (node) => bitcoin.payments.p2tr({ internalPubkey: xonly(node.publicKey) }).output;
const tweaked = (node) => node.tweak(bitcoin.crypto.taggedHash('TapTweak', xonly(node.publicKey)));
const schnorrSigner = (node) => {
  const t = tweaked(node);
  return { publicKey: Buffer.from(t.publicKey), signSchnorr: (h) => Buffer.from(ecc.signSchnorr(h, t.privateKey, Buffer.alloc(32))) };
};

const own = (kind, path) => {
  const node = root.derivePath(path);
  const fp = Buffer.from(root.fingerprint);
  return kind === 'tr'
    ? { node, script: tr(node), fields: { tapInternalKey: xonly(node.publicKey), tapBip32Derivation: [{ masterFingerprint: fp, path, pubkey: xonly(node.publicKey), leafHashes: [] }] } }
    : { node, script: wpkh(node), fields: { bip32Derivation: [{ masterFingerprint: fp, path, pubkey: Buffer.from(node.publicKey) }] } };
};
const external = (i) => bitcoin.payments.p2wpkh({ pubkey: Buffer.from(stranger.derivePath(`m/0/${i}`).publicKey) }).output;

function fundingTx(script, value, vout) {
  const prev = new bitcoin.Transaction();
  prev.version = 2;
  prev.addInput(Buffer.alloc(32, vout + 1), 0, 0xffffffff, Buffer.from([0x51]));
  for (let v = 0; v < vout; v++) prev.addOutput(external(90 + v), 1000);
  prev.addOutput(script, value);
  return prev;
}

const cases = [];
function build(name, { inputs, outputs, locktime = 0, signWith }) {
  const psbt = new bitcoin.Psbt();
  psbt.setVersion(2);
  psbt.setLocktime(locktime);
  inputs.forEach((i, n) => {
    const base = { hash: i.txid ?? txid(n), index: i.vout ?? 0, sequence: 0xfffffffd, witnessUtxo: { script: i.script, value: i.value }, ...i.fields };
    if (i.prev) Object.assign(base, { hash: i.prev.getId(), index: i.vout, nonWitnessUtxo: i.prev.toBuffer() });
    psbt.addInput(base);
  });
  outputs.forEach((o) => psbt.addOutput({ script: o.script, value: o.value, ...(o.fields ?? {}) }));
  const unsigned = psbt.toHex();
  const signed = bitcoin.Psbt.fromHex(unsigned);
  const mine = signWith ?? inputs.map((_, n) => n);
  for (const n of mine) {
    const i = inputs[n];
    if (i.kind === 'tr') signed.signInput(n, schnorrSigner(i.node));
    else signed.signInputHD(n, root);
    signed.finalizeInput(n);
  }
  const fee = inputs.reduce((a, i) => a + i.value, 0) - outputs.reduce((a, o) => a + o.value, 0);
  const c = { name, psbt: unsigned, fee, signed: mine, change: outputs.map((o, n) => (o.change ? n : -1)).filter((n) => n >= 0) };
  if (mine.length === inputs.length) {
    const tx = signed.extractTransaction();
    Object.assign(c, { tx: tx.toHex(), txid: tx.getId(), vsize: tx.virtualSize() });
  }
  c.witnesses = mine.map((n) => [n, signed.data.inputs[n].finalScriptWitness.toString('hex')]);
  c.signedPsbt = signed.toHex();
  cases.push(c);
}

const a = own('wpkh', "m/84'/0'/0'/0/0");
const change = own('wpkh', "m/84'/0'/0'/1/3");
build('p2wpkh-with-change', {
  inputs: [{ ...a, kind: 'wpkh', value: 100000, prev: fundingTx(a.script, 100000, 0), vout: 0 }],
  outputs: [{ script: external(1), value: 60000 }, { script: change.script, value: 39800, fields: change.fields, change: true }],
});

const b = own('wpkh', "m/84'/0'/0'/0/5");
const t = own('tr', "m/86'/0'/0'/0/2");
const trChange = own('tr', "m/86'/0'/0'/1/0");
const prevB = fundingTx(b.script, 70000, 2);
build('mixed-wpkh-nonwitness-and-taproot', {
  inputs: [
    { ...b, kind: 'wpkh', value: 70000, prev: prevB, vout: 2 },
    { ...t, kind: 'tr', value: 45000 },
  ],
  outputs: [
    { script: external(2), value: 50000 },
    { script: bitcoin.payments.p2tr({ internalPubkey: xonly(stranger.derivePath('m/0/3').publicKey) }).output, value: 30000 },
    { script: trChange.script, value: 34400, fields: trChange.fields, change: true },
  ],
  locktime: 880000,
});

const foreign = stranger.derivePath('m/0/7');
const c = own('tr', "m/86'/0'/1'/0/9");
build('coinjoin-signs-only-own-input', {
  inputs: [
    { script: wpkh(foreign), value: 200000, kind: 'wpkh', fields: {} },
    { ...c, kind: 'tr', value: 90000 },
  ],
  outputs: [{ script: external(4), value: 199000 }, { script: external(5), value: 90000 }],
  signWith: [1],
});

writeFileSync(new URL('../../crates/core/testdata/psbt.json', import.meta.url), JSON.stringify(cases, null, 1) + '\n');
for (const k of cases) console.log(k.name, k.fee, k.txid ?? '(partial)', k.vsize ?? '');
