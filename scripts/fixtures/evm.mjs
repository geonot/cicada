import { HDNodeWallet, Interface, Mnemonic, Transaction } from 'ethers';
import { writeFileSync } from 'node:fs';
const m = Mnemonic.fromPhrase('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about');
const cases = [
  { index: 0, json: { chainId: '0x1', nonce: '0x0', maxPriorityFeePerGas: '1000000000', maxFeePerGas: '20000000000', gas: '21000', to: '0x3535353535353535353535353535353535353535', value: '0x0' } },
  { index: 0, json: { type: '0x2', chainId: 137, nonce: 7, maxPriorityFeePerGas: '30000000000', maxFeePerGas: '0x174876e800', gasLimit: '60000', to: '0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC', value: '1234567890123456789', data: '0xa9059cbb' } },
  { index: 1, json: { chainId: '56', nonce: '0x2a', gasPrice: '5000000000', gas: '0x5208', to: '0x9858effd232b4033e47d90003d41ec34ecaeda94', value: '0xde0b6b3a7640000' } },
  { index: 0, json: { chainId: '1', nonce: '1', maxPriorityFeePerGas: '1', maxFeePerGas: '2', gas: '100000', input: '0x6080604052' } },
  { index: 2, json: { chainId: '10', nonce: '3', maxPriorityFeePerGas: '1', maxFeePerGas: '2', gas: '90000', to: '0x3535353535353535353535353535353535353535', value: '1', accessList: [ { address: '0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC', storageKeys: ['0x' + '00'.repeat(31) + '01', '0x' + 'ff'.repeat(32)] }, { address: '0x3535353535353535353535353535353535353535', storageKeys: [] } ] } },
];
const out = [];
for (const c of cases) {
  const w = HDNodeWallet.fromMnemonic(m, `m/44'/60'/0'/0/${c.index}`);
  const j = c.json;
  const tx = Transaction.from({
    type: j.gasPrice ? 0 : 2, chainId: BigInt(j.chainId), nonce: Number(BigInt(j.nonce)),
    gasLimit: BigInt(j.gas ?? j.gasLimit), to: j.to ?? null, value: BigInt(j.value ?? 0), data: j.data ?? j.input ?? '0x',
    ...(j.gasPrice ? { gasPrice: BigInt(j.gasPrice) } : { maxFeePerGas: BigInt(j.maxFeePerGas), maxPriorityFeePerGas: BigInt(j.maxPriorityFeePerGas), accessList: j.accessList ?? [] }),
  });
  const raw = await w.signTransaction(tx);
  out.push({ index: c.index, tx: j, raw, id: Transaction.from(raw).hash });
}
const abi = new Interface([
  'function transfer(address to, uint256 amount)',
  'function safeTransferFrom(address from, address to, uint256 tokenId)',
  'function safeTransferFrom(address from, address to, uint256 id, uint256 amount, bytes data)',
]);
const tokenCases = [
  { index: 0, json: { chainId: 1, nonce: 4, maxPriorityFeePerGas: '1000000000', maxFeePerGas: '30000000000', gas: '65000', token: { standard: 'erc20', contract: '0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48', to: '0x3535353535353535353535353535353535353535', amount: '2500000' } } },
  { index: 1, json: { chainId: 8453, nonce: 0, maxPriorityFeePerGas: '1', maxFeePerGas: '2', gas: '120000', value: '0', token: { standard: 'erc721', contract: '0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC', to: '0x9858EfFD232B4033E47d90003D41EC34EcaEda94', tokenId: '115792089237316195423570985008687907853269984665640564039457584007913129639935' } } },
  { index: 0, json: { chainId: 137, nonce: 12, gasPrice: '40000000000', gas: '200000', token: { standard: 'erc1155', contract: '0x2953399124F0cBB46d2CbACD8A89cF0599974963', to: '0x3535353535353535353535353535353535353535', tokenId: '42', amount: '3', data: '0xdeadbeef' } } },
  { index: 0, json: { chainId: 137, nonce: 13, gasPrice: '40000000000', gas: '200000', token: { standard: 'erc1155', contract: '0x2953399124F0cBB46d2CbACD8A89cF0599974963', to: '0x3535353535353535353535353535353535353535', tokenId: '0', amount: '1' } } },
];
const tokens = [];
for (const c of tokenCases) {
  const w = HDNodeWallet.fromMnemonic(m, `m/44'/60'/0'/0/${c.index}`);
  const j = c.json;
  const t = j.token;
  const data = t.standard === 'erc20'
    ? abi.encodeFunctionData('transfer', [t.to, BigInt(t.amount)])
    : t.standard === 'erc721'
      ? abi.encodeFunctionData('safeTransferFrom(address,address,uint256)', [w.address, t.to, BigInt(t.tokenId)])
      : abi.encodeFunctionData('safeTransferFrom(address,address,uint256,uint256,bytes)', [w.address, t.to, BigInt(t.tokenId), BigInt(t.amount), t.data ?? '0x']);
  const tx = Transaction.from({
    type: j.gasPrice ? 0 : 2, chainId: BigInt(j.chainId), nonce: j.nonce, gasLimit: BigInt(j.gas), to: t.contract, value: 0n, data,
    ...(j.gasPrice ? { gasPrice: BigInt(j.gasPrice) } : { maxFeePerGas: BigInt(j.maxFeePerGas), maxPriorityFeePerGas: BigInt(j.maxPriorityFeePerGas) }),
  });
  const raw = await w.signTransaction(tx);
  tokens.push({ index: c.index, tx: j, data, raw, id: Transaction.from(raw).hash });
}
const w0 = HDNodeWallet.fromMnemonic(m, "m/44'/60'/0'/0/0");
const doc = { transactions: out, tokens, personal_sign: { message: 'hello world', signature: await w0.signMessage('hello world') } };
writeFileSync(new URL('../../crates/core/testdata/evm.json', import.meta.url), JSON.stringify(doc, null, 1) + '\n');
console.log(out.map(o => o.raw.slice(0, 24)).join('\n'));
