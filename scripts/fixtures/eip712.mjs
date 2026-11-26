import { TypedDataEncoder, HDNodeWallet, Mnemonic, Wallet, keccak256, toUtf8Bytes } from 'ethers';
import { writeFileSync } from 'node:fs';
const mail = {
  types: {
    EIP712Domain: [{name:'name',type:'string'},{name:'version',type:'string'},{name:'chainId',type:'uint256'},{name:'verifyingContract',type:'address'}],
    Person: [{name:'name',type:'string'},{name:'wallet',type:'address'}],
    Mail: [{name:'from',type:'Person'},{name:'to',type:'Person'},{name:'contents',type:'string'}],
  },
  primaryType: 'Mail',
  domain: { name:'Ether Mail', version:'1', chainId:1, verifyingContract:'0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC' },
  message: { from:{name:'Cow',wallet:'0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826'}, to:{name:'Bob',wallet:'0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB'}, contents:'Hello, Bob!' },
};
const rich = {
  types: {
    EIP712Domain: [{name:'name',type:'string'},{name:'chainId',type:'uint256'},{name:'salt',type:'bytes32'}],
    Asset: [{name:'token',type:'address'},{name:'amount',type:'uint256'}],
    Order: [
      {name:'maker',type:'address'},{name:'inputs',type:'Asset[]'},{name:'pair',type:'Asset[2]'},
      {name:'delta',type:'int64'},{name:'tiny',type:'int8'},{name:'flag',type:'bool'},{name:'memo',type:'bytes'},
      {name:'tag',type:'bytes4'},{name:'grid',type:'uint16[][]'},{name:'note',type:'string'},
    ],
  },
  primaryType: 'Order',
  domain: { name:'Cicada', chainId:'137', salt:'0x'+'ab'.repeat(32) },
  message: {
    maker:'0x9858effd232b4033e47d90003d41ec34ecaeda94',
    inputs:[{token:'0x3535353535353535353535353535353535353535',amount:'115792089237316195423570985008687907853269984665640564039457584007913129639935'},{token:'0x0000000000000000000000000000000000000001',amount:'0x0de0b6b3a7640000'}],
    pair:[{token:'0x0000000000000000000000000000000000000002',amount:0},{token:'0x0000000000000000000000000000000000000003',amount:7}],
    delta:'-9223372036854775808', tiny:-1, flag:true, memo:'0xdeadbeef', tag:'0x01020304', grid:[[1,2],[],[65535]], note:'',
  },
};
const out = {};
for (const [k, d] of Object.entries({ mail, rich })) {
  const types = { ...d.types }; delete types.EIP712Domain;
  out[k] = { json: JSON.stringify(d), digest: TypedDataEncoder.hash(d.domain, types, d.message), encodeType: TypedDataEncoder.from(types).encodeType(d.primaryType) };
}
const w = HDNodeWallet.fromMnemonic(Mnemonic.fromPhrase('abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about'), "m/44'/60'/0'/0/0");
const richTypes = { ...rich.types }; delete richTypes.EIP712Domain;
out.richSig = await w.signTypedData(rich.domain, richTypes, rich.message);
const cow = new Wallet(keccak256(toUtf8Bytes('cow')));
const mailTypes = { ...mail.types }; delete mailTypes.EIP712Domain;
out.mailSig = await cow.signTypedData(mail.domain, mailTypes, mail.message);
writeFileSync(new URL('../../crates/core/testdata/eip712.json', import.meta.url), JSON.stringify(out, null, 1) + '\n');
console.log(out.mail.digest, out.rich.digest, out.rich.encodeType, out.richSig, out.mailSig);
