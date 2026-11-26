#![no_main]

use std::sync::OnceLock;

use cicada_core::{Chain, Wallet};
use libfuzzer_sys::fuzz_target;

fn wallet() -> &'static Wallet {
    static W: OnceLock<Wallet> = OnceLock::new();
    W.get_or_init(|| {
        Wallet::restore("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about", "")
            .unwrap()
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((selector, rest)) = data.split_first() else { return };
    if *selector == 0xff {
        let _ = wallet().sign_psbt(rest);
        return;
    }
    let chain = Chain::ALL[*selector as usize % Chain::ALL.len()];
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(rest) {
        let _ = wallet().sign_transaction(chain, &v, 0, 0);
        let _ = wallet().sign_typed_data(&v, 0, 0);
    }
});
