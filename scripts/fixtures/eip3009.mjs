import { readFileSync, writeFileSync } from 'node:fs';
import { HDNodeWallet, Mnemonic } from 'ethers';

const m = Mnemonic.fromPhrase('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about');
const w = HDNodeWallet.fromMnemonic(m, "m/44'/60'/0'/0/0");
const registry = JSON.parse(readFileSync(new URL('../../data/stablecoins.json', import.meta.url)));
const types = {
  TransferWithAuthorization: [
    { name: 'from', type: 'address' },
    { name: 'to', type: 'address' },
    { name: 'value', type: 'uint256' },
    { name: 'validAfter', type: 'uint256' },
    { name: 'validBefore', type: 'uint256' },
    { name: 'nonce', type: 'bytes32' },
  ],
};
const cases = [
  ['base:usdc', '0x3535353535353535353535353535353535353535', '2500000', 0, 1767229200, '0x' + 'ab'.repeat(32)],
  ['ethereum:pyusd', '0x29717BF51D8AFcA452459936d395668A576Bce66', '1', 1767225600, 1767229200, '0x' + '01'.repeat(32)],
  ['arbitrum:usdt', '0x3535353535353535353535353535353535353535', '999999999999', 0, 1767312000, '0x' + 'ff'.repeat(32)],
];
const out = [];
for (const [id, to, value, validAfter, validBefore, nonce] of cases) {
  const t = registry.find((x) => `${x.network}:${x.symbol.toLowerCase()}` === id);
  const domain = { name: t.domain.name, version: t.domain.version, chainId: t.chainId, verifyingContract: t.contract };
  const signature = await w.signTypedData(domain, types, { from: w.address, to, value, validAfter, validBefore, nonce });
  out.push({ token: id, to, value, validAfter, validBefore, nonce, signature });
}
writeFileSync(new URL('../../crates/core/testdata/eip3009.json', import.meta.url), JSON.stringify(out, null, 1) + '\n');
console.log(out.map((c) => c.token).join(' '));
