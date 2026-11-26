#![no_main]

use cicada_core::{address, num, signing};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = signing::ton::deserialize(data);
    let _ = signing::utxo::decode(data);
    if let Ok(p) = signing::psbt::Psbt::parse(data) {
        assert_eq!(signing::psbt::Psbt::parse(&p.serialize()).unwrap(), p);
    }
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = address::parse_ethereum(s);
        let _ = address::decode_cashaddr(s, "bitcoincash");
        let _ = address::decode_base58check(s);
        let _ = address::decode_stellar(s);
        let _ = address::decode_xrp(s);
        let _ = address::decode_tron(s);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) {
            let _ = num::uint(&v, 256);
            let _ = num::int(&v, 8);
            let _ = num::int(&v, 256);
            let _ = signing::eip712::digest(&v);
        }
    }
});
