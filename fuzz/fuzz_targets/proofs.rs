#![no_main]

use cicada_core::proof;
use libfuzzer_sys::fuzz_target;

const ROOT: [u8; 32] = [
    0x56, 0xe8, 0x1f, 0x17, 0x1b, 0xcc, 0x55, 0xa6, 0xff, 0x83, 0x45, 0xe6, 0x92, 0xc0, 0xf8, 0x6e, 0x5b, 0x48, 0xe0,
    0x1b, 0x99, 0x6c, 0xad, 0xc0, 0x01, 0x62, 0x2f, 0xb5, 0xe3, 0x63, 0xb4, 0x21,
];

fuzz_target!(|data: &[u8]| {
    if let Ok(item) = proof::decode(data) {
        let _ = item.list().map(|l| l.len());
    }
    let Some((n, rest)) = data.split_first() else { return };
    let cut = (*n as usize).min(rest.len());
    let (key, nodes) = rest.split_at(cut);
    let proof: Vec<Vec<u8>> = nodes.chunks(97).map(<[u8]>::to_vec).collect();
    let root = proof.first().map(|p| cicada_core::hash::keccak256(p)).unwrap_or(ROOT);
    let _ = proof::verify(&root, key, &proof);
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(data) {
        let _ = proof::header(&v);
        let _ = proof::dollar_balance("ethereum:usdc", "0x3535353535353535353535353535353535353535", &v["header"], &v["proof"]);
    }
});
