use cicada_ffi::*;

const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn abandon() -> std::sync::Arc<WalletSession> {
    WalletSession::restore(ABANDON.into(), String::new()).unwrap()
}

#[test]
fn addresses_cross_the_boundary_intact() {
    let s = abandon();
    for (chain, want) in [
        ("eth", "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"),
        ("btc", "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
        ("sol", "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk"),
        ("near", "5510e2b44cae6eb807e3e0e45d579dda058c274abcba15e5cb84636f5d1ee412"),
        ("ton", "UQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-RKY"),
    ] {
        assert_eq!(s.address(chain.into(), 0, 0).unwrap(), want);
    }
    assert!(matches!(s.address("nope".into(), 0, 0), Err(FfiError::UnknownChain { .. })));
}

#[test]
fn every_supported_chain_derives() {
    let s = abandon();
    let chains = supported_chains();
    assert_eq!(chains.len(), 13);
    for c in chains {
        s.address(c.id.clone(), 0, 0).unwrap_or_else(|e| panic!("{}: {e}", c.id));
    }
}

#[test]
fn generate_seal_open_roundtrip() {
    let created = WalletSession::generate(24).unwrap();
    assert_eq!(created.export_mnemonic().split_whitespace().count(), 24);
    assert!(WalletSession::generate(13).is_err());
    let blob = created.seal("correct horse".into()).unwrap();
    let opened = WalletSession::open(blob.clone(), "correct horse".into()).unwrap();
    assert_eq!(opened.address("eth".into(), 0, 0).unwrap(), created.address("eth".into(), 0, 0).unwrap());
    assert!(matches!(WalletSession::open(blob, "wrong".into()), Err(FfiError::BadPassphrase)));
}

#[test]
fn psbt_and_taproot_cross_the_boundary() {
    let s = abandon();
    assert_eq!(
        s.taproot_address(0, false, 0).unwrap(),
        "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"
    );
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../core/testdata/psbt.json")).unwrap();
    let case = &fixture[0];
    let out = s.sign_psbt(hex::decode(case["psbt"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(hex::encode(&out.psbt), case["signedPsbt"].as_str().unwrap());
    assert_eq!(out.fee, case["fee"].as_u64().unwrap());
    assert!(out.outputs[1].change && !out.outputs[0].change);
    assert_eq!(out.transaction.unwrap().id, case["txid"].as_str().unwrap());
    assert!(s.sign_psbt(b"psbt\xff".to_vec()).is_err());
}

#[test]
fn signs_json_rpc_requests() {
    let s = abandon();
    let tx = r#"{"chainId":"0x1","nonce":"0x0","maxPriorityFeePerGas":"1000000000","maxFeePerGas":"20000000000","gas":"21000","to":"0x3535353535353535353535353535353535353535","value":"0x0"}"#;
    let signed = s.sign_transaction("eth".into(), tx.into(), 0, 0).unwrap();
    assert_eq!(signed.id, "0x472af23b10c8a854e15dda1ef6b0c60e87b75e20cd200c5fae170e62551f1745");
    assert_eq!(
        hex::encode(signed.raw),
        "02f86b0180843b9aca008504a817c8008252089435353535353535353535353535353535353535358080c080a0be05762ceda622f79c6316e84f5a3b904cf9517852619332e2524df4b4aa1760a049258a7eab7f4539cd51e1afaf79a7a39453c6e68426b4add62ca506e89f115e"
    );
    assert_eq!(
        hex::encode(s.personal_sign(b"hello world".to_vec(), 0, 0).unwrap()),
        "ae35d9375b015664a7b115a63a4515142b68059b164dd187e0b5232d47ca69685104d05d1c6c58b1fe5842f28459e2ea5bd571c0196f10da25fd2140eeef47e51c"
    );
    assert!(s.sign_transaction("eth".into(), "{".into(), 0, 0).is_err());
    assert!(matches!(s.sign_transaction("nope".into(), tx.into(), 0, 0), Err(FfiError::UnknownChain { .. })));
    let sol = r#"{"to":"AKnL4NNf3DGWZJS6cPknBuEGnVsV4A4m5tgebLHaRSZ9","lamports":"1500000","recentBlockhash":"US517G5965aydkZ46HS38QLi7UQiSojurfbQfKCELFx"}"#;
    assert_eq!(
        s.sign_transaction("sol".into(), sol.into(), 0, 0).unwrap().id,
        "5zwzDk9ATDPjkadbS3hMmpJ2MMRq4wsDAiYrX3T5P2xo1gQhCvGTTNWgLZ5hSoYNQ4bsMTPm281vS1E6eRzZww9L"
    );
}
