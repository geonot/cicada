import { writeFileSync } from 'node:fs';
import * as bitcoin from 'bitcoinjs-lib';
import * as ecc from 'tiny-secp256k1';
import { BIP32Factory } from 'bip32';
import { ECPairFactory } from 'ecpair';
import { mnemonicToSeedSync } from 'bip39';
import bch from 'bitcore-lib-cash';

bitcoin.initEccLib(ecc);
const bip32 = BIP32Factory(ecc);
const ECPair = ECPairFactory(ecc);
const root = bip32.fromSeed(mnemonicToSeedSync('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about'));

const nets = {
  btc: { ...bitcoin.networks.bitcoin, purpose: 84, coin: 0, sequence: 0xfffffffd, version: 2 },
  ltc: { messagePrefix: '', bech32: 'ltc', bip32: bitcoin.networks.bitcoin.bip32, pubKeyHash: 0x30, scriptHash: 0x32, wif: 0xb0, purpose: 84, coin: 2, sequence: 0xfffffffd, version: 2 },
  doge: { messagePrefix: '', bech32: 'doge', bip32: bitcoin.networks.bitcoin.bip32, pubKeyHash: 0x1e, scriptHash: 0x16, wif: 0x9e, purpose: 44, coin: 3, version: 1 },
};

const key = (net, change, index, account = 0) => root.derivePath(`m/${net.purpose}'/${net.coin}'/${account}'/${change}/${index}`);
const other = (i) => root.derivePath(`m/0'/${i}`);
const txid = (i) => bitcoin.crypto.sha256(Buffer.from([i])).toString('hex');

function addresses(net) {
  const pk = (i) => Buffer.from(other(i).publicKey);
  const out = {
    p2pkh: bitcoin.payments.p2pkh({ pubkey: pk(1), network: net }).address,
    p2sh: bitcoin.payments.p2sh({ redeem: bitcoin.payments.p2wpkh({ pubkey: pk(2), network: net }), network: net }).address,
  };
  if (net.purpose === 84) {
    out.p2wpkh = bitcoin.payments.p2wpkh({ pubkey: pk(3), network: net }).address;
    out.p2wsh = bitcoin.payments.p2wsh({ redeem: bitcoin.payments.p2pkh({ pubkey: pk(4), network: net }), network: net }).address;
    out.p2tr = bitcoin.payments.p2tr({ internalPubkey: pk(5).subarray(1), network: net }).address;
  }
  return out;
}

function sign(chain, req) {
  const net = nets[chain];
  const tx = new bitcoin.Transaction();
  tx.version = net.version;
  tx.locktime = req.locktime ?? 0;
  const keys = req.inputs.map((i) => key(net, i.change ? 1 : 0, i.index ?? 0, req.account ?? 0));
  const sequence = net.sequence ?? (tx.locktime ? 0xfffffffe : 0xffffffff);
  for (const i of req.inputs) tx.addInput(Buffer.from(i.txid, 'hex').reverse(), i.vout, sequence);
  for (const o of req.outputs) tx.addOutput(bitcoin.address.toOutputScript(o.address, net), Number(o.value));
  req.inputs.forEach((input, n) => {
    const k = keys[n];
    const pubkey = Buffer.from(k.publicKey);
    const pair = ECPair.fromPrivateKey(Buffer.from(k.privateKey));
    const code = bitcoin.payments.p2pkh({ pubkey }).output;
    const hash = net.purpose === 84 ? tx.hashForWitnessV0(n, code, Number(input.value), 1) : tx.hashForSignature(n, code, 1);
    const sig = bitcoin.script.signature.encode(Buffer.from(pair.sign(hash)), 1);
    if (net.purpose === 84) tx.setWitness(n, [sig, pubkey]);
    else tx.setInputScript(n, bitcoin.script.compile([sig, pubkey]));
  });
  return { raw: tx.toHex(), txid: tx.getId(), vsize: tx.virtualSize() };
}

function signBch(req) {
  const keys = req.inputs.map((i) => key({ purpose: 44, coin: 145 }, i.change ? 1 : 0, i.index ?? 0, req.account ?? 0));
  const tx = new bch.Transaction();
  req.inputs.forEach((i, n) => {
    const pk = new bch.PrivateKey(Buffer.from(keys[n].privateKey).toString('hex'));
    tx.from({ txId: i.txid, outputIndex: i.vout, script: bch.Script.buildPublicKeyHashOut(pk.toAddress()).toHex(), satoshis: Number(i.value) });
  });
  for (const o of req.outputs) tx.to(o.address, Number(o.value));
  tx.fee(Number(req.fee));
  tx.version = 2;
  tx.nLockTime = req.locktime ?? 0;
  for (const k of keys) tx.sign(new bch.PrivateKey(Buffer.from(k.privateKey).toString('hex')), null, 'ecdsa');
  return { raw: tx.serialize({ disableAll: true }), txid: tx.id, vsize: tx.toBuffer().length };
}

const own = (chain, change, index) => {
  const net = nets[chain];
  const pubkey = Buffer.from(key(net, change, index).publicKey);
  return net.purpose === 84 ? bitcoin.payments.p2wpkh({ pubkey, network: net }).address : bitcoin.payments.p2pkh({ pubkey, network: net }).address;
};

const cases = [];
for (const chain of ['btc', 'ltc', 'doge']) {
  const a = addresses(nets[chain]);
  const unit = chain === 'doge' ? 1_000n : 1n;
  const kinds = Object.values(a);
  cases.push({
    chain,
    tx: {
      inputs: [{ txid: txid(1), vout: 0, value: String(100_000n * unit) }],
      outputs: [{ address: kinds[0], value: String(60_000n * unit) }, { address: own(chain, 1, 0), value: String(39_000n * unit) }],
      fee: String(1_000n * unit),
    },
  });
  cases.push({
    chain,
    tx: {
      inputs: [
        { txid: txid(2), vout: 3, value: String(50_000n * unit), index: 4 },
        { txid: txid(3), vout: 1, value: String(70_000n * unit), change: true, index: 2 },
      ],
      outputs: [...kinds.map((address) => ({ address, value: String(10_000n * unit) })), { address: own(chain, 1, 7), value: String(118_000n * unit - BigInt(kinds.length) * 10_000n * unit) }],
      fee: String(2_000n * unit),
      locktime: 840000,
    },
  });
}

const bchAddr = (i, kind) => (kind === 'p2sh' ? bch.Address.payingTo(bch.Script.buildPublicKeyHashOut(new bch.PublicKey(Buffer.from(other(i).publicKey)).toAddress())) : new bch.PublicKey(Buffer.from(other(i).publicKey)).toAddress()).toCashAddress();
cases.push({
  chain: 'bch',
  tx: {
    inputs: [{ txid: txid(4), vout: 0, value: '200000' }, { txid: txid(5), vout: 2, value: '30000', index: 1 }],
    outputs: [{ address: bchAddr(6, 'p2pkh'), value: '150000' }, { address: bchAddr(7, 'p2sh'), value: '79000' }],
    fee: '1000',
  },
});

function fund(chain, input) {
  const net = nets[chain];
  const prev = new bitcoin.Transaction();
  prev.version = 1;
  prev.addInput(Buffer.from(input.txid, 'hex').reverse(), 0, 0xffffffff, Buffer.from([0x51]));
  const filler = bitcoin.payments.p2pkh({ pubkey: Buffer.from(other(9).publicKey), network: net }).output;
  for (let v = 0; v < input.vout; v++) prev.addOutput(filler, 1_000_000);
  const pubkey = Buffer.from(key(net, input.change ? 1 : 0, input.index ?? 0).publicKey);
  prev.addOutput(bitcoin.payments.p2pkh({ pubkey, network: net }).output, Number(input.value));
  return { ...input, txid: prev.getId(), prevTx: prev.toHex() };
}
for (const c of cases.filter((c) => c.chain === 'doge')) c.tx.inputs = c.tx.inputs.map((i) => fund('doge', i));

const trKey = (change, index) => root.derivePath(`m/86'/0'/0'/${change}/${index}`);
const trTweaked = (node) => node.tweak(bitcoin.crypto.taggedHash('TapTweak', Buffer.from(node.publicKey.subarray(1))));
const trScript = (node) => bitcoin.payments.p2tr({ internalPubkey: Buffer.from(node.publicKey.subarray(1)) }).output;
function signTaproot(req) {
  const net = nets.btc;
  const tx = new bitcoin.Transaction();
  tx.version = 2;
  tx.locktime = req.locktime ?? 0;
  const nodes = req.inputs.map((i) => (i.taproot ? trKey : (c, n) => key(net, c, n))(i.change ? 1 : 0, i.index ?? 0));
  for (const i of req.inputs) tx.addInput(Buffer.from(i.txid, 'hex').reverse(), i.vout, 0xfffffffd);
  for (const o of req.outputs) {
    const script = o.address ? bitcoin.address.toOutputScript(o.address, net) : o.taproot ? trScript(trKey(1, o.change)) : bitcoin.payments.p2wpkh({ pubkey: Buffer.from(key(net, 1, o.change).publicKey) }).output;
    tx.addOutput(script, Number(o.value));
  }
  const prevScripts = req.inputs.map((i, n) => (i.taproot ? trScript(nodes[n]) : bitcoin.payments.p2wpkh({ pubkey: Buffer.from(nodes[n].publicKey) }).output));
  const values = req.inputs.map((i) => Number(i.value));
  req.inputs.forEach((input, n) => {
    const node = nodes[n];
    if (input.taproot) {
      const hash = tx.hashForWitnessV1(n, prevScripts, values, bitcoin.Transaction.SIGHASH_DEFAULT);
      tx.setWitness(n, [Buffer.from(ecc.signSchnorr(hash, trTweaked(node).privateKey, Buffer.alloc(32)))]);
    } else {
      const pubkey = Buffer.from(node.publicKey);
      const hash = tx.hashForWitnessV0(n, bitcoin.payments.p2pkh({ pubkey }).output, values[n], 1);
      tx.setWitness(n, [bitcoin.script.signature.encode(Buffer.from(ECPair.fromPrivateKey(Buffer.from(node.privateKey)).sign(hash)), 1), pubkey]);
    }
  });
  return { raw: tx.toHex(), txid: tx.getId(), vsize: tx.virtualSize() };
}
const btcKinds = Object.values(addresses(nets.btc));
cases.push({
  chain: 'btc',
  taproot: true,
  tx: {
    inputs: [{ txid: txid(10), vout: 1, value: '80000', taproot: true }],
    outputs: [{ address: btcKinds[4], value: '50000' }, { change: 0, taproot: true, value: '29800' }],
    fee: '200',
  },
});
cases.push({
  chain: 'btc',
  taproot: true,
  tx: {
    inputs: [
      { txid: txid(11), vout: 0, value: '30000', index: 2 },
      { txid: txid(12), vout: 5, value: '45000', taproot: true, change: true, index: 3 },
      { txid: txid(13), vout: 2, value: '12000', taproot: true, index: 7 },
    ],
    outputs: [{ address: btcKinds[0], value: '40000' }, { address: btcKinds[2], value: '20000' }, { change: 4, value: '26500' }],
    fee: '500',
    locktime: 870000,
  },
});

const out = cases.map(({ taproot, ...c }) => ({ ...c, ...(c.chain === 'bch' ? signBch(c.tx) : taproot ? signTaproot(c.tx) : sign(c.chain, c.tx)) }));
writeFileSync(new URL('../../crates/core/testdata/utxo.json', import.meta.url), JSON.stringify(out, null, 1) + '\n');
for (const c of out) console.log(c.chain, c.txid, c.raw.length / 2);
