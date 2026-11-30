#![no_main]

use cicada_core::vault;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut blob = data.to_vec();
    if blob.len() >= 22 {
        blob[10..22].copy_from_slice(&[8, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    }
    let _ = vault::open(&blob, "");
    let _ = vault::open_with_key(data, &[0x42u8; 32]);
    if let Ok(sealed) = vault::seal(data, "pw", vault::KdfParams { m_cost: 8, t_cost: 1, p_cost: 1 }) {
        let (secret, _) = vault::open(&sealed, "pw").expect("sealed blob reopens");
        assert_eq!(secret.as_slice(), data);
    }
    if let Ok(sealed) = vault::seal_with_key(data, &[0x42u8; 32]) {
        let secret = vault::open_with_key(&sealed, &[0x42u8; 32]).expect("key-sealed blob reopens");
        assert_eq!(secret.as_slice(), data);
    }
});
