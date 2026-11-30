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
    let params = opened.kdf_params().unwrap();
    assert_eq!(params.profile.as_deref(), Some("owasp"));
    assert!(!needs_rekey(params, "owasp".into()).unwrap());
    assert!(matches!(WalletSession::open(blob, "wrong".into()), Err(FfiError::BadPassphrase)));

    let mobile = created.seal_with_profile("correct horse".into(), "mobile".into()).unwrap();
    let opened_m = WalletSession::open(mobile, "correct horse".into()).unwrap();
    let mp = opened_m.kdf_params().unwrap();
    assert_eq!(mp.profile.as_deref(), Some("mobile"));
    assert!(needs_rekey(mp.clone(), "owasp".into()).unwrap());
    assert!(!needs_rekey(mp, "mobile".into()).unwrap());
    assert!(created.seal_with_profile("pw".into(), "weak".into()).is_err());
    let upgraded = opened_m.seal_with_profile("correct horse".into(), "owasp".into()).unwrap();
    assert_eq!(
        WalletSession::open(upgraded, "correct horse".into()).unwrap().kdf_params().unwrap().profile.as_deref(),
        Some("owasp")
    );

    let prf = vec![0x77u8; 32];
    let key_blob = created.seal_with_key(prf.clone()).unwrap();
    let opened_k = WalletSession::open_with_key(key_blob.clone(), prf).unwrap();
    assert_eq!(opened_k.address("eth".into(), 0, 0).unwrap(), created.address("eth".into(), 0, 0).unwrap());
    assert!(opened_k.kdf_params().is_none());
    assert!(matches!(WalletSession::open_with_key(key_blob, vec![0x78u8; 32]), Err(FfiError::BadPassphrase)));
    assert!(created.seal_with_key(vec![0u8; 32]).is_err());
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
fn validation_review_and_accounts_cross_the_boundary() {
    let v = validate_address("xrp".into(), "XVMFQQBMhdouRqhPMuawgBMN1AVFToDJjGL3vhmPNrNxcgS".into()).unwrap();
    assert_eq!(
        (v.normalized.as_str(), v.kind.as_str(), v.tag),
        ("rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3", "x-address", Some(12345))
    );
    assert!(validate_address("eth".into(), "0x9858EfFD232B4033E47d90003D41EC34EcaEda95".into()).is_err());

    let s = abandon();
    let approve = r#"{"chainId":1,"nonce":0,"maxPriorityFeePerGas":"1","maxFeePerGas":"2","gas":60000,"to":"0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48","data":"0x095ea7b3000000000000000000000000000000000022d473030f116ddee9f6b43ac78ba3ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"}"#;
    let review: serde_json::Value =
        serde_json::from_str(&s.review_evm_transaction(approve.into(), 0, 0).unwrap()).unwrap();
    assert_eq!(review["action"], "erc20-approve");
    assert_eq!(review["flags"][0], "unlimited-approval");
    let cancel: serde_json::Value =
        serde_json::from_str(&s.evm_replacement(approve.into(), true, None, 0, 0).unwrap()).unwrap();
    assert_eq!(
        (cancel["nonce"].as_u64(), cancel["to"].as_str()),
        (Some(0), Some("0x9858effd232b4033e47d90003d41ec34ecaeda94"))
    );
    assert!(review_personal_message(vec![1; 32]).contains("blind-signing"));

    let acct = s.import_private_key("eth".into(), "11".repeat(32), "hot".into()).unwrap();
    assert!(acct.can_sign);
    let watch =
        s.add_watch_only("sol".into(), "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB".into(), "w".into()).unwrap();
    assert!(!watch.can_sign);
    assert_eq!(s.accounts().unwrap().len(), 2);
    let tx = r#"{"chainId":1,"nonce":0,"gasPrice":"1","gas":21000,"to":"0x3535353535353535353535353535353535353535","value":"1"}"#;
    assert!(s.sign_with_account(acct.id, tx.into()).is_ok());
    assert!(s.sign_with_account(watch.id, tx.into()).is_err());
    let reopened = WalletSession::open(s.seal("pw".into()).unwrap(), "pw".into()).unwrap();
    assert_eq!(reopened.accounts().unwrap().len(), 2);
    s.remove_account(watch.id).unwrap();
    assert_eq!(s.accounts().unwrap().len(), 1);
}

#[test]
fn dollars_cross_the_boundary() {
    let v = |s: String| serde_json::from_str::<serde_json::Value>(&s).unwrap();
    let tokens = v(dollar_tokens());
    assert_eq!(tokens.as_array().unwrap().len(), 16);
    assert_eq!(v(parse_usd("$1,234.5".into()).unwrap())["display"], "$1,234.50");
    assert!(parse_usd("1.2.3".into()).is_err());
    let held = r#"[{"token":"base:usdc","units":"3000000"},{"token":"solana:usdc","units":"10000000"}]"#;
    assert_eq!(v(dollar_balance(held.into()).unwrap())["total"]["display"], "$13.00");
    let rails = r#"[{"network":"base","address":"0x3535353535353535353535353535353535353535"}]"#;
    let plan = v(plan_send(held.into(), rails.into(), "2".into(), "[]".into()).unwrap());
    assert_eq!((plan[0]["method"].as_str(), plan[0]["amount"].as_str()), (Some("eip3009"), Some("2.00")));

    let s = abandon();
    let mut req = plan[0].clone();
    let obj = req.as_object_mut().unwrap();
    obj.retain(|k, _| matches!(k.as_str(), "token" | "to" | "amount"));
    let auth = v(s.sign_usd_authorization(req.to_string(), 1_767_225_600, 0, 0).unwrap());
    assert_eq!(auth["typedData"]["message"]["value"], "2000000");
    assert_eq!(auth["typedData"]["message"]["validBefore"], "1767226200");

    let uri = s.create_pay_request(format!(r#"{{"rails":{rails},"amount":"5"}}"#), 0, 0).unwrap();
    let read = v(read_pay_request(uri, 1_767_225_600).unwrap());
    assert_eq!(read["amountUsd"]["display"], "$5.00");
    assert!(read["links"]["base:usdc"].as_str().unwrap().ends_with("uint256=5000000"));

    let diag = v(diagnose_send(
        r#"[{"token":"tron:usdt","units":"10000000"}]"#.into(),
        r#"[{"network":"tron","address":"TDkLewmd4x2WsEvaYJNSP6YvnmRrf68hK8"}]"#.into(),
        "5".into(),
        "[]".into(),
    )
    .unwrap());
    assert_eq!(diag["ok"], false);
    assert_eq!(diag["reason"], "needs_gas");
    assert_eq!(diag["needsGas"][0]["network"], "tron");
    assert_eq!(diag["needsGas"][0]["symbol"], "TRX");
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
    assert_eq!(s.sign_transaction("eth".into(), "{".into(), 0, 0).unwrap_err().code(), "invalid_json");
    assert_eq!(s.address("nope".into(), 0, 0).unwrap_err().code(), "unknown_chain");
    assert_eq!(validate_address("eth".into(), "0x12".into()).unwrap_err().code(), "invalid_address");
    assert!(error_codes().contains(&"invalid_address".to_string()));
    assert_eq!(api_version(), 1);
    let qs: serde_json::Value = serde_json::from_str(
        &holdings_queries(r#"{"evm":"0x9858EfFD232B4033E47d90003D41EC34EcaEda94"}"#.into()).unwrap(),
    )
    .unwrap();
    assert!(qs.as_array().unwrap().iter().any(|q| q["id"] == "bal:base:usdc"));
    let rejected = broadcast_result("base".into(), r#"{"id":"x","error":{"message":"nonce too low"}}"#.into());
    assert_eq!(rejected.unwrap_err().code(), "rejected");
    let sq: serde_json::Value = serde_json::from_str(
        &status_query("base".into(), "0x472af23b10c8a854e15dda1ef6b0c60e87b75e20cd200c5fae170e62551f1745".into())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(sq["body"]["method"], "eth_getTransactionReceipt");
    let st: serde_json::Value = serde_json::from_str(
        &status_result(
            "base".into(),
            r#"{"jsonrpc":"2.0","id":"x","result":{"status":"0x0","blockNumber":"0x10"}}"#.into(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(st["state"], "failed");
    assert_eq!(st["block"], 16);
    assert!(matches!(s.sign_transaction("nope".into(), tx.into(), 0, 0), Err(FfiError::UnknownChain { .. })));
    let sol = r#"{"to":"AKnL4NNf3DGWZJS6cPknBuEGnVsV4A4m5tgebLHaRSZ9","lamports":"1500000","recentBlockhash":"US517G5965aydkZ46HS38QLi7UQiSojurfbQfKCELFx"}"#;
    assert_eq!(
        s.sign_transaction("sol".into(), sol.into(), 0, 0).unwrap().id,
        "5zwzDk9ATDPjkadbS3hMmpJ2MMRq4wsDAiYrX3T5P2xo1gQhCvGTTNWgLZ5hSoYNQ4bsMTPm281vS1E6eRzZww9L"
    );
}
