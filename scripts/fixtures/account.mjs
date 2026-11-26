import { writeFileSync } from 'node:fs';
import { createHash, createHmac } from 'node:crypto';
import { mnemonicToSeedSync } from 'bip39';
import nacl from 'tweetnacl';
import bs58 from 'bs58';
import * as ecc from 'tiny-secp256k1';
import { BIP32Factory } from 'bip32';
import * as sol from '@solana/web3.js';
import * as spl from '@solana/spl-token';
import * as near from '@near-js/transactions';
import { KeyPair } from '@near-js/crypto';
import * as apt from '@aptos-labs/ts-sdk';
import * as xlm from '@stellar/stellar-sdk';
import { Wallet as XrpWallet } from 'xrpl';
import * as XAddr from 'ripple-address-codec';
import { TronWeb, utils as tron } from 'tronweb';
import { Transaction as SuiTx } from '@mysten/sui/transactions';
import { Ed25519Keypair } from '@mysten/sui/keypairs/ed25519';
import { WalletContractV4, internal } from '@ton/ton';
import { beginCell, external, storeMessage, Address, SendMode } from '@ton/core';

const seed = mnemonicToSeedSync('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about');
const hex = (b) => Buffer.from(b).toString('hex');
const slip10 = (path) => {
  let I = createHmac('sha512', 'ed25519 seed').update(seed).digest();
  for (const seg of path.split('/').slice(1)) {
    const i = Buffer.alloc(4);
    i.writeUInt32BE((parseInt(seg) | 0x80000000) >>> 0);
    I = createHmac('sha512', I.subarray(32)).update(Buffer.concat([Buffer.alloc(1), I.subarray(0, 32), i])).digest();
  }
  return nacl.sign.keyPair.fromSeed(I.subarray(0, 32));
};
const bip32 = BIP32Factory(ecc).fromSeed(seed);
const peer = (n) => nacl.sign.keyPair.fromSeed(Buffer.alloc(32, n));
const blockhash = (n) => bs58.encode(Buffer.alloc(32, n));
const out = [];
const add = (chain, tx, account, raw, extra = {}) => out.push({ chain, account, tx, raw, ...extra });

for (const [account, tx] of [
  [0, { to: new sol.PublicKey(peer(1).publicKey).toBase58(), lamports: '1500000', recentBlockhash: blockhash(7) }],
  [0, { to: new sol.PublicKey(peer(2).publicKey).toBase58(), lamports: '18446744073709551615', recentBlockhash: blockhash(8), computeUnitLimit: 200000, computeUnitPrice: '50000' }],
  [1, { to: new sol.PublicKey(slip10("m/44'/501'/1'/0'").publicKey).toBase58(), lamports: '1', recentBlockhash: blockhash(9) }],
]) {
  const kp = sol.Keypair.fromSeed(slip10(`m/44'/501'/${account}'/0'`).secretKey.subarray(0, 32));
  const ixs = [];
  if (tx.computeUnitLimit) ixs.push(sol.ComputeBudgetProgram.setComputeUnitLimit({ units: tx.computeUnitLimit }));
  if (tx.computeUnitPrice) ixs.push(sol.ComputeBudgetProgram.setComputeUnitPrice({ microLamports: BigInt(tx.computeUnitPrice) }));
  ixs.push(sol.SystemProgram.transfer({ fromPubkey: kp.publicKey, toPubkey: new sol.PublicKey(tx.to), lamports: BigInt(tx.lamports) }));
  const msg = new sol.TransactionMessage({ payerKey: kp.publicKey, recentBlockhash: tx.recentBlockhash, instructions: ixs }).compileToLegacyMessage();
  const signed = new sol.VersionedTransaction(msg);
  signed.sign([kp]);
  add('sol', tx, account, hex(signed.serialize()), { id: bs58.encode(signed.signatures[0]) });
}

for (const [account, tx] of [
  [0, { to: new sol.PublicKey(peer(1).publicKey).toBase58(), mint: 'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v', amount: '2500000', decimals: 6, recentBlockhash: blockhash(10) }],
  [0, { to: new sol.PublicKey(peer(2).publicKey).toBase58(), mint: 'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v', amount: '18446744073709551615', decimals: 6, createAccount: true, recentBlockhash: blockhash(11), computeUnitLimit: 60000, computeUnitPrice: '1000' }],
  [1, { to: new sol.PublicKey(peer(3).publicKey).toBase58(), mint: new sol.PublicKey(peer(5).publicKey).toBase58(), amount: '1', decimals: 9, tokenProgram: spl.TOKEN_2022_PROGRAM_ID.toBase58(), createAccount: true, recentBlockhash: blockhash(12) }],
]) {
  const kp = sol.Keypair.fromSeed(slip10(`m/44'/501'/${account}'/0'`).secretKey.subarray(0, 32));
  const program = tx.tokenProgram ? new sol.PublicKey(tx.tokenProgram) : spl.TOKEN_PROGRAM_ID;
  const mint = new sol.PublicKey(tx.mint);
  const owner = new sol.PublicKey(tx.to);
  const source = spl.getAssociatedTokenAddressSync(mint, kp.publicKey, false, program);
  const dest = spl.getAssociatedTokenAddressSync(mint, owner, false, program);
  const ixs = [];
  if (tx.computeUnitLimit) ixs.push(sol.ComputeBudgetProgram.setComputeUnitLimit({ units: tx.computeUnitLimit }));
  if (tx.computeUnitPrice) ixs.push(sol.ComputeBudgetProgram.setComputeUnitPrice({ microLamports: BigInt(tx.computeUnitPrice) }));
  if (tx.createAccount) ixs.push(spl.createAssociatedTokenAccountIdempotentInstruction(kp.publicKey, dest, owner, mint, program));
  ixs.push(spl.createTransferCheckedInstruction(source, mint, dest, kp.publicKey, BigInt(tx.amount), tx.decimals, [], program));
  const msg = new sol.TransactionMessage({ payerKey: kp.publicKey, recentBlockhash: tx.recentBlockhash, instructions: ixs }).compileToLegacyMessage();
  const signed = new sol.VersionedTransaction(msg);
  signed.sign([kp]);
  add('sol', tx, account, hex(signed.serialize()), { id: bs58.encode(signed.signatures[0]) });
}

for (const [account, tx] of [
  [0, { to: 'cicada.near', amount: '1000000000000000000000000', nonce: '120000000000001', blockHash: blockhash(3) }],
  [1, { to: hex(peer(4).publicKey), amount: '340282366920938463463374607431768211455', nonce: '1', blockHash: blockhash(5) }],
]) {
  const keys = slip10(`m/44'/397'/${account}'`);
  const kp = KeyPair.fromString(`ed25519:${bs58.encode(keys.secretKey)}`);
  const t = near.createTransaction(hex(keys.publicKey), kp.getPublicKey(), tx.to, BigInt(tx.nonce), [near.actionCreators.transfer(BigInt(tx.amount))], bs58.decode(tx.blockHash));
  const bytes = near.encodeTransaction(t);
  const hash = createHash('sha256').update(bytes).digest();
  const { signature } = kp.sign(hash);
  const st = new near.SignedTransaction({ transaction: t, signature: new near.Signature({ keyType: 0, data: signature }) });
  add('near', tx, account, hex(st.encode()), { id: bs58.encode(hash) });
}

for (const [account, tx] of [
  [0, { to: '0x' + hex(Buffer.alloc(32, 0xab)), amount: '100000000', sequenceNumber: '0', maxGasAmount: '2000', gasUnitPrice: '100', expiration: '1767225600', chainId: 1 }],
  [1, { to: '0x1', amount: '18446744073709551615', sequenceNumber: '42', maxGasAmount: '200000', gasUnitPrice: '150', expiration: '4102444800', chainId: 1 }],
]) {
  const priv = new apt.Ed25519PrivateKey(slip10(`m/44'/637'/${account}'/0'/0'`).secretKey.subarray(0, 32));
  const sender = apt.Account.fromPrivateKey({ privateKey: priv }).accountAddress;
  const payload = new apt.TransactionPayloadEntryFunction(
    apt.EntryFunction.build('0x1::aptos_account', 'transfer', [], [apt.AccountAddress.from(tx.to), new apt.U64(BigInt(tx.amount))]),
  );
  const raw = new apt.RawTransaction(sender, BigInt(tx.sequenceNumber), payload, BigInt(tx.maxGasAmount), BigInt(tx.gasUnitPrice), BigInt(tx.expiration), new apt.ChainId(tx.chainId));
  const sig = priv.sign(apt.generateSigningMessageForTransaction(new apt.SimpleTransaction(raw)));
  const signed = new apt.SignedTransaction(raw, new apt.TransactionAuthenticatorEd25519(priv.publicKey(), sig));
  const id = apt.generateUserTransactionHash({ transaction: new apt.SimpleTransaction(raw), senderAuthenticator: new apt.AccountAuthenticatorEd25519(priv.publicKey(), sig) });
  add('apt', tx, account, hex(signed.bcsToBytes()), { id });
}

const stroops = (s) => (BigInt(s) / 10000000n).toString() + '.' + (BigInt(s) % 10000000n).toString().padStart(7, '0');
for (const [account, tx] of [
  [0, { to: xlm.StrKey.encodeEd25519PublicKey(Buffer.from(peer(6).publicKey)), amount: '125000000', sequence: '123456789012', fee: '100', validUntil: 1767225600 }],
  [0, { to: xlm.StrKey.encodeEd25519PublicKey(Buffer.from(peer(7).publicKey)), amount: '20000000', sequence: '1', fee: '1000', validUntil: 1767225600, createAccount: true, memo: 'cicada ✓' }],
  [1, { to: xlm.StrKey.encodeEd25519PublicKey(Buffer.from(peer(8).publicKey)), amount: '1', sequence: '9223372036854775806', fee: '100', validUntil: 0, memoId: '18446744073709551615' }],
]) {
  const keys = xlm.Keypair.fromRawEd25519Seed(Buffer.from(slip10(`m/44'/148'/${account}'`).secretKey.subarray(0, 32)));
  const b = new xlm.TransactionBuilder(new xlm.Account(keys.publicKey(), tx.sequence), {
    fee: tx.fee,
    networkPassphrase: xlm.Networks.PUBLIC,
    timebounds: { minTime: 0, maxTime: tx.validUntil },
  });
  b.addOperation(tx.createAccount
    ? xlm.Operation.createAccount({ destination: tx.to, startingBalance: stroops(tx.amount) })
    : xlm.Operation.payment({ destination: tx.to, asset: xlm.Asset.native(), amount: stroops(tx.amount) }));
  if (tx.memo) b.addMemo(xlm.Memo.text(tx.memo));
  if (tx.memoId) b.addMemo(xlm.Memo.id(tx.memoId));
  const t = b.build();
  t.sign(keys);
  add('xlm', tx, account, hex(t.toEnvelope().toXDR()), { id: hex(t.hash()) });
}

for (const [account, index, tx] of [
  [0, 0, { to: 'rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe', amount: '1000000', fee: '12', sequence: 1, lastLedgerSequence: 95000000 }],
  [0, 1, { to: 'rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh', amount: '100000000000000000', fee: '5000', sequence: 4294967295, lastLedgerSequence: 4294967295, destinationTag: 4294967295 }],
]) {
  const node = bip32.derivePath(`m/44'/144'/${account}'/0/${index}`);
  const w = new XrpWallet(hex(node.publicKey).toUpperCase(), '00' + hex(node.privateKey).toUpperCase());
  const t = { TransactionType: 'Payment', Account: w.classicAddress, Destination: tx.to, Amount: tx.amount, Fee: tx.fee, Sequence: tx.sequence, LastLedgerSequence: tx.lastLedgerSequence, Flags: 0 };
  if (tx.destinationTag !== undefined) t.DestinationTag = tx.destinationTag;
  const { tx_blob, hash } = w.sign(t);
  add('xrp', tx, account, tx_blob.toLowerCase(), { index, id: hash });
}

const xrpIssuer = 'rvYAfWj5gh67oV6fW32ZzP3Aw4Eubs59B';
const xrpRequests = [
  [0, 0, { to: 'rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe', amount: { currency: 'USD', issuer: xrpIssuer, value: '12.5' }, fee: '12', sequence: 7, lastLedgerSequence: 95000010 }],
  [0, 0, { to: XAddr.classicAddressToXAddress('rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe', 9001, false), amount: '2500000', fee: '12', sequence: 8, lastLedgerSequence: 95000011 }],
  [0, 1, { to: 'rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh', amount: { currency: '524C555344000000000000000000000000000000', issuer: xrpIssuer, value: '0.000001234567890123456' }, fee: '15', sequence: 2, lastLedgerSequence: 95000012, destinationTag: 5 }],
  [0, 0, { type: 'TrustSet', limit: { currency: 'USD', issuer: xrpIssuer, value: '1000000000' }, fee: '12', sequence: 9, lastLedgerSequence: 95000013 }],
  [0, 0, { type: 'TrustSet', limit: { currency: 'EUR', issuer: xrpIssuer, value: '0' }, noRipple: false, fee: '12', sequence: 10, lastLedgerSequence: 95000014 }],
];
for (const [account, index, tx] of xrpRequests) {
  const node = bip32.derivePath(`m/44'/144'/${account}'/0/${index}`);
  const w = new XrpWallet(hex(node.publicKey).toUpperCase(), '00' + hex(node.privateKey).toUpperCase());
  const amount = (a) => (typeof a === 'string' ? a : { currency: a.currency, issuer: a.issuer, value: a.value });
  let t;
  if (tx.type === 'TrustSet') {
    t = { TransactionType: 'TrustSet', Account: w.classicAddress, LimitAmount: amount(tx.limit), Fee: tx.fee, Sequence: tx.sequence, LastLedgerSequence: tx.lastLedgerSequence, Flags: tx.noRipple === false ? 0 : 0x00020000 };
  } else {
    const dest = tx.to.startsWith('X') ? XAddr.xAddressToClassicAddress(tx.to) : { classicAddress: tx.to, tag: false };
    t = { TransactionType: 'Payment', Account: w.classicAddress, Destination: dest.classicAddress, Amount: amount(tx.amount), Fee: tx.fee, Sequence: tx.sequence, LastLedgerSequence: tx.lastLedgerSequence, Flags: 0 };
    const tag = dest.tag !== false ? dest.tag : tx.destinationTag;
    if (tag !== undefined) t.DestinationTag = tag;
  }
  const { tx_blob, hash } = w.sign(t);
  add('xrp', tx, account, tx_blob.toLowerCase(), { index, id: hash });
}

const tronHex = (a) => TronWeb.address.toHex(a);
for (const [account, index, tx] of [
  [0, 0, { to: 'TLsV52sRDL79HXGGm9yzwKibb6BeruhUzy', amount: '1000000', refBlockBytes: 'a1b2', refBlockHash: '0102030405060708', expiration: 1767225660000, timestamp: 1767225600000 }],
  [0, 0, { to: 'TLsV52sRDL79HXGGm9yzwKibb6BeruhUzy', token: 'TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t', amount: '25000000', feeLimit: 30000000, refBlockBytes: 'ffff', refBlockHash: 'f0e1d2c3b4a59687', expiration: 1767225660000, timestamp: 1767225600000 }],
  [1, 3, { to: 'TLsV52sRDL79HXGGm9yzwKibb6BeruhUzy', amount: '9007199254740991', refBlockBytes: '0000', refBlockHash: '0000000000000000', expiration: 1767225660000, timestamp: 1767225600000 }],
]) {
  const node = bip32.derivePath(`m/44'/195'/${account}'/0/${index}`);
  const owner = tron.crypto.getBase58CheckAddress(tron.crypto.getAddressFromPriKey(node.privateKey));
  const contract = tx.token
    ? {
      type: 'TriggerSmartContract',
      parameter: {
        type_url: 'type.googleapis.com/protocol.TriggerSmartContract',
        value: {
          owner_address: tronHex(owner),
          contract_address: tronHex(tx.token),
          data: 'a9059cbb' + tronHex(tx.to).slice(2).padStart(64, '0') + BigInt(tx.amount).toString(16).padStart(64, '0'),
        },
      },
    }
    : {
      type: 'TransferContract',
      parameter: { type_url: 'type.googleapis.com/protocol.TransferContract', value: { owner_address: tronHex(owner), to_address: tronHex(tx.to), amount: Number(tx.amount) } },
    };
  const raw_data = { contract: [contract], ref_block_bytes: tx.refBlockBytes, ref_block_hash: tx.refBlockHash, expiration: tx.expiration, timestamp: tx.timestamp };
  if (tx.feeLimit) raw_data.fee_limit = tx.feeLimit;
  const t = { visible: false, txID: '', raw_data, raw_data_hex: '' };
  const pb = tron.transaction.txJsonToPb(t);
  t.raw_data_hex = tron.transaction.txPbToRawDataHex(pb).replace(/^0x/, '');
  t.txID = tron.transaction.txPbToTxID(pb).replace(/^0x/, '');
  const signed = tron.crypto.signTransaction(hex(node.privateKey), t);
  pb.addSignature(Buffer.from(signed.signature[0], 'hex'));
  add('trx', tx, account, hex(pb.serializeBinary()), { index, id: t.txID });
}

for (const [account, tx] of [
  [0, { to: '0x' + hex(Buffer.alloc(32, 0x5c)), amount: '1000000000', gasPrice: '1000', gasBudget: '5000000', gasPayment: [{ objectId: '0x' + hex(Buffer.alloc(32, 0x11)), version: '17', digest: blockhash(0x22) }] }],
  [1, { to: '0x' + hex(Buffer.alloc(32, 0x01)), amount: '18446744073709551615', gasPrice: '750', gasBudget: '20000000', gasPayment: [{ objectId: '0x' + hex(Buffer.alloc(32, 0x33)), version: '1', digest: blockhash(0x44) }, { objectId: '0x' + hex(Buffer.alloc(32, 0x55)), version: '9007199254740993', digest: blockhash(0x66) }] }],
]) {
  const kp = Ed25519Keypair.fromSecretKey(slip10(`m/44'/784'/${account}'/0'/0'`).secretKey.subarray(0, 32));
  const t = new SuiTx();
  t.setSender(kp.toSuiAddress());
  t.setGasPrice(BigInt(tx.gasPrice));
  t.setGasBudget(BigInt(tx.gasBudget));
  t.setGasPayment(tx.gasPayment);
  const [coin] = t.splitCoins(t.gas, [t.pure.u64(BigInt(tx.amount))]);
  t.transferObjects([coin], t.pure.address(tx.to));
  const bytes = await t.build();
  const { signature } = await kp.signTransaction(bytes);
  add('sui', tx, account, hex(bytes), { signature: hex(Buffer.from(signature, 'base64')), id: await t.getDigest() });
}

for (const [account, tx] of [
  [0, { to: 'UQBuVfeIXD-R8aYsm8P9PT5s-CEdO83Oy90Ppccw3mlJQykE', amount: '1500000000', seqno: 0, validUntil: 1767225660 }],
  [0, { to: 'EQC-UdqQ66NWBZO-TGQ3YBfis8kz37HNFju2aKWBNESTSeP9', amount: '1', seqno: 7, validUntil: 1767225660, comment: 'cicada ✓ payment for invoice #42 — this comment is deliberately longer than one cell can hold so it spills into a reference' }],
  [1, { to: '0:6e55f7885c3f91f1a62c9bc3fd3d3e6cf8211d3bcdcecbdd0fa5c730de694943', amount: '1329227995784915872903807060280344575', seqno: 4294967295, validUntil: 4294967295, bounce: true }],
]) {
  const keys = slip10(`m/44'/607'/${account}'`);
  const wallet = WalletContractV4.create({ workchain: 0, publicKey: Buffer.from(keys.publicKey) });
  const dest = Address.isFriendly(tx.to) ? Address.parseFriendly(tx.to) : { address: Address.parseRaw(tx.to), isBounceable: false };
  const body = wallet.createTransfer({
    seqno: tx.seqno,
    secretKey: Buffer.from(keys.secretKey),
    timeout: tx.validUntil,
    sendMode: SendMode.PAY_GAS_SEPARATELY + SendMode.IGNORE_ERRORS,
    messages: [internal({ to: dest.address, value: BigInt(tx.amount), bounce: tx.bounce ?? dest.isBounceable, body: tx.comment })],
  });
  const ext = external({ to: wallet.address, init: tx.seqno === 0 ? wallet.init : undefined, body });
  const cell = beginCell().store(storeMessage(ext)).endCell();
  add('ton', tx, account, hex(cell.toBoc()), { id: hex(cell.hash()) });
}

const tonAddr = (n, bounceable) => new Address(0, Buffer.alloc(32, n)).toString({ bounceable, urlSafe: true });
for (const [account, tx] of [
  [0, { jettonWallet: tonAddr(0x21, true), to: tonAddr(0x22, false), amount: '1000000', tonAmount: '50000000', seqno: 3, validUntil: 1767225660 }],
  [0, { jettonWallet: tonAddr(0x23, true), to: '0:' + 'ab'.repeat(32), amount: '1329227995784915872903807060280344575', tonAmount: '100000000', forwardTonAmount: '1', queryId: '18446744073709551615', seqno: 0, validUntil: 1767225660, comment: 'cicada jetton ✓' }],
  [1, { jettonWallet: tonAddr(0x24, false), to: tonAddr(0x25, true), amount: '1', tonAmount: '2', forwardTonAmount: '1', seqno: 9, validUntil: 4294967295, comment: 'x'.repeat(300) }],
]) {
  const keys = slip10(`m/44'/607'/${account}'`);
  const wallet = WalletContractV4.create({ workchain: 0, publicKey: Buffer.from(keys.publicKey) });
  const to = Address.isFriendly(tx.to) ? Address.parseFriendly(tx.to).address : Address.parseRaw(tx.to);
  const payload = beginCell()
    .storeUint(0x0f8a7ea5, 32)
    .storeUint(BigInt(tx.queryId ?? 0), 64)
    .storeCoins(BigInt(tx.amount))
    .storeAddress(to)
    .storeAddress(wallet.address)
    .storeBit(0)
    .storeCoins(BigInt(tx.forwardTonAmount ?? 0))
    .storeMaybeRef(tx.comment ? beginCell().storeUint(0, 32).storeStringTail(tx.comment).endCell() : null)
    .endCell();
  const body = wallet.createTransfer({
    seqno: tx.seqno,
    secretKey: Buffer.from(keys.secretKey),
    timeout: tx.validUntil,
    sendMode: SendMode.PAY_GAS_SEPARATELY + SendMode.IGNORE_ERRORS,
    messages: [internal({ to: Address.parseFriendly(tx.jettonWallet).address, value: BigInt(tx.tonAmount), bounce: true, body: payload })],
  });
  const ext = external({ to: wallet.address, init: tx.seqno === 0 ? wallet.init : undefined, body });
  const cell = beginCell().store(storeMessage(ext)).endCell();
  add('ton', tx, account, hex(cell.toBoc()), { id: hex(cell.hash()) });
}

writeFileSync(new URL('../../crates/core/testdata/account.json', import.meta.url), JSON.stringify(out, null, 1) + '\n');
for (const c of out) console.log(c.chain, c.account, c.raw.length / 2, c.id ?? '');
