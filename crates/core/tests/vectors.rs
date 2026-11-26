use cicada_core::derivation::{derive_ed, derive_secp};
use cicada_core::seed::{Mnemonic, Seed};
use cicada_core::signing::{eip712, sign_prehash};
use cicada_core::vault::KdfParams;
use cicada_core::{address, Chain, Wallet};
use serde_json::Value;

const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const LEGAL: &str = "legal winner thank year wave sausage worth useful legal winner thank yellow";

fn fixture(name: &str) -> Value {
    let path = format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn seed(phrase: &str, passphrase: &str) -> Seed {
    Seed::from_mnemonic(&Mnemonic::parse(phrase).unwrap(), passphrase)
}

fn vector_seed() -> Seed {
    Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap())
}

#[test]
fn bip39_trezor_vectors() {
    let v = fixture("bip39.json");
    let vectors = v["english"].as_array().unwrap();
    assert!(vectors.len() >= 24);
    for v in vectors {
        let (entropy, phrase, want) = (v[0].as_str().unwrap(), v[1].as_str().unwrap(), v[2].as_str().unwrap());
        assert_eq!(bip39::Mnemonic::from_entropy(&hex::decode(entropy).unwrap()).unwrap().to_string(), phrase);
        assert_eq!(hex::encode(seed(phrase, "TREZOR").as_bytes()), want, "{phrase}");
    }
}

#[test]
fn bip39_empty_passphrase_and_checksum() {
    assert_eq!(
        hex::encode(seed(ABANDON, "").as_bytes()),
        "5eb00bbddcf069084889a8ab9155568165f5c453ccb85e70811aaed6f6da5fc19a5ac40b389cd370d086206dec8aa6c43daea6690f20ad3d8d48b2d2ce9e38e4"
    );
    assert!(Mnemonic::parse(&ABANDON.replace("about", "abandon")).is_err());
    assert!(Mnemonic::parse("abandon abandon abandon").is_err());
}

#[test]
fn bip32_vector1() {
    let key = |p: &str| hex::encode(derive_secp(&vector_seed(), p).unwrap().signing_key().to_bytes());
    assert_eq!(key("m"), "e8f32e723decf4051aefac8e2c93c9c5b214313817cdb01a1494b917c8436b35");
    assert_eq!(key("m/0'"), "edb2e14f9ee77d26dd93b4ecede8d16ed408ce149b6cd80b0715a2d911a0afea");
    assert_eq!(key("m/0'/1/2'/2/1000000000"), "471b76e389e528d6de6d816857e012c5455051cad6660850e58372a6c3e6e7c8");
}

#[test]
fn slip10_ed25519_vector1() {
    for (path, secret, chain_code) in [
        (
            "m",
            "2b4be7f19ee27bbf30c667b642d5f4aa69fd169872f8fc3059c08ebae2eb19e7",
            "90046a93de5380a72b5e45010748567d5ea02bbf6522f979e05c0d8d8ca9fffb",
        ),
        (
            "m/0'",
            "68e0fe46dfb67e368c75379acec591dad19df3cde26e63b93a8e704f1dade7a3",
            "8b59aa11380b624e81507a27fedda59fea6d0b779a778918a2fd3590e16e9c69",
        ),
        (
            "m/0'/1'",
            "b1d0bad404bf35da785a64ca1ac54b2617211d2777696fbffaf208f746ae84f2",
            "a320425f77d1b5c2505a6b1b27382b37368ee640e3557c315416801243552f14",
        ),
        (
            "m/0'/1'/2'/2'/1000000000'",
            "8f94d394a8e8fd6b1bc2f3f49f5c47e385281d5c17e65324b0f62483e37e8793",
            "68789923a0cac2cd5a29172a475fe9e0fb14cd6adb5ad98a3fa70333e7afa230",
        ),
    ] {
        let k = derive_ed(&vector_seed(), path).unwrap();
        assert_eq!((hex::encode(k.secret), hex::encode(k.chain_code)), (secret.into(), chain_code.into()), "{path}");
    }
    assert_eq!(
        hex::encode(derive_ed(&vector_seed(), "m/0'").unwrap().public()),
        "8c8a13df77a28f3445213a0f432fde644acaa215fc72dcdf300d5efaa85d350c"
    );
}

#[test]
fn every_chain_matches_independent_implementations() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    for (chain, account, index, want) in [
        (Chain::Bitcoin, 0, 0, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
        (Chain::Bitcoin, 0, 1, "bc1qnjg0jd8228aq7egyzacy8cys3knf9xvrerkf9g"),
        (Chain::Litecoin, 0, 0, "ltc1qjmxnz78nmc8nq77wuxh25n2es7rzm5c2rkk4wh"),
        (Chain::BitcoinCash, 0, 0, "bitcoincash:qqyx49mu0kkn9ftfj6hje6g2wfer34yfnq5tahq3q6"),
        (Chain::Dogecoin, 0, 0, "DBus3bamQjgJULBJtYXpEzDWQRwF5iwxgC"),
        (Chain::Ethereum, 0, 0, "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"),
        (Chain::Tron, 0, 0, "TUEZSdKsoDHQMeZwihtdoBiN46zxhGWYdH"),
        (Chain::Xrp, 0, 0, "rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3"),
        (Chain::Solana, 0, 0, "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk"),
        (Chain::Stellar, 0, 0, "GB3JDWCQJCWMJ3IILWIGDTQJJC5567PGVEVXSCVPEQOTDN64VJBDQBYX"),
        (Chain::Sui, 0, 0, "0x5e93a736d04fbb25737aa40bee40171ef79f65fae833749e3c089fe7cc2161f1"),
        (Chain::Aptos, 0, 0, "0xeb663b681209e7087d681c5d3eed12aaa8e1915e7c87794542c3f96e94b3d3bf"),
        (Chain::Near, 0, 0, "5510e2b44cae6eb807e3e0e45d579dda058c274abcba15e5cb84636f5d1ee412"),
        (Chain::Ton, 0, 0, "UQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-RKY"),
        (Chain::Ton, 1, 0, "UQDVJucJT96vGh_bYm3e5uzenasiTOwA9orUHQiyhNsKmBrP"),
    ] {
        assert_eq!(w.address(chain, account, index).unwrap(), want, "{chain:?} {account}/{index}");
    }
}

#[test]
fn legacy_p2pkh_bip44() {
    let s = seed(ABANDON, "");
    let pk = |p| derive_secp(&s, p).unwrap().public_compressed();
    assert_eq!(address::p2pkh(0x00, &pk("m/44'/0'/0'/0/0")), "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA");
    assert_eq!(address::p2pkh(0x30, &pk("m/44'/2'/0'/0/0")), "LUWPbpM43E2p7ZSh8cyTBEkvpHmr3cB8Ez");
}

#[test]
fn stellar_sep0005_and_sui_sdk_vectors() {
    let xlm = derive_ed(
        &seed("illness spike retreat truth genius clock brain pass fit cave bargain toe", ""),
        "m/44'/148'/0'",
    )
    .unwrap();
    assert_eq!(address::stellar(&xlm.public()), "GDRXE2BQUC3AZNPVFSCEZ76NJ3WWL25FYFK6RGZGIEKWE4SOOHSUJUJ6");
    let sui_phrase = "film crazy soon outside stand loop subway crumble thrive popular green nuclear struggle pistol arm wife phrase warfare march wheat nephew ask sunny firm";
    let sui = derive_ed(&seed(sui_phrase, ""), "m/44'/784'/0'/0'/0'").unwrap();
    assert_eq!(address::sui(&sui.public()), "0xa2d14fad60c56049ecf75246a481934691214ce413e6a8ae2fe6834c173a6133");
}

#[test]
fn ton_v4r2_matches_reference_sdk() {
    for (phrase, account, non_bounce, bounce, raw) in [
        (
            ABANDON,
            0,
            "UQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-RKY",
            "EQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-U9d",
            "0:335996ba9cce6625ebfdd7019ced50927c1a08b1846a289a55efc37c01d77df9",
        ),
        (
            ABANDON,
            1,
            "UQDVJucJT96vGh_bYm3e5uzenasiTOwA9orUHQiyhNsKmBrP",
            "EQDVJucJT96vGh_bYm3e5uzenasiTOwA9orUHQiyhNsKmEcK",
            "0:d526e7094fdeaf1a1fdb626ddee6ecde9dab224cec00f68ad41d08b284db0a98",
        ),
        (
            LEGAL,
            0,
            "UQAT3OD7z1oIW9VfKvYxjBe5FHytgET5pnlf88Ed-bCnVflu",
            "EQAT3OD7z1oIW9VfKvYxjBe5FHytgET5pnlf88Ed-bCnVaSr",
            "0:13dce0fbcf5a085bd55f2af6318c17b9147cad8044f9a6795ff3c11df9b0a755",
        ),
    ] {
        let pk = derive_ed(&seed(phrase, ""), &Chain::Ton.path(account, 0)).unwrap().public();
        assert_eq!(address::ton(&pk, false, false), non_bounce);
        assert_eq!(address::ton(&pk, true, false), bounce);
        assert_eq!(address::ton_raw(&pk), raw);
    }
    let pk = derive_ed(&seed(ABANDON, ""), "m/44'/607'/0'").unwrap().public();
    assert_eq!(address::ton(&pk, true, true), "kQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-fTX");
    assert_eq!(address::ton(&pk, false, true), "0QAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-akS");
}

#[test]
fn evm_transactions_match_ethers() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let f = fixture("evm.json");
    for case in f["transactions"].as_array().unwrap() {
        let index = case["index"].as_u64().unwrap() as u32;
        let signed = w.sign_transaction(Chain::Ethereum, &case["tx"], 0, index).unwrap();
        assert_eq!(format!("0x{}", hex::encode(signed.raw)), case["raw"].as_str().unwrap(), "{}", case["tx"]);
        assert_eq!(signed.id, case["id"].as_str().unwrap());
    }
    assert_eq!(f["tokens"].as_array().unwrap().len(), 4);
    for case in f["tokens"].as_array().unwrap() {
        let index = case["index"].as_u64().unwrap() as u32;
        let signed = w.sign_transaction(Chain::Ethereum, &case["tx"], 0, index).unwrap();
        assert_eq!(format!("0x{}", hex::encode(signed.raw)), case["raw"].as_str().unwrap(), "{}", case["tx"]);
        assert_eq!(signed.id, case["id"].as_str().unwrap());
    }
    let erc20 = f["tokens"][0]["tx"].clone();
    let reject = |edit: &dyn Fn(&mut Value)| {
        let mut tx = erc20.clone();
        edit(&mut tx);
        assert!(w.sign_transaction(Chain::Ethereum, &tx, 0, 0).is_err(), "accepted {tx}");
    };
    reject(&|t| t["value"] = "1".into());
    reject(&|t| t["to"] = "0x3535353535353535353535353535353535353535".into());
    reject(&|t| t["data"] = "0x".into());
    reject(&|t| t["token"]["amount"] = "0".into());
    reject(&|t| t["token"]["to"] = "0x0000000000000000000000000000000000000000".into());
    reject(&|t| t["token"]["to"] = t["token"]["contract"].clone());
    reject(&|t| t["token"]["contract"] = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94".into());
    reject(&|t| t["token"]["tokenId"] = "1".into());
    reject(&|t| t["token"]["standard"] = "erc777".into());
    reject(&|t| t["token"]["amount"] = format!("0x1{}", "0".repeat(64)).into());
    let ps = &f["personal_sign"];
    let sig = w.personal_sign(ps["message"].as_str().unwrap().as_bytes(), 0, 0).unwrap();
    assert_eq!(format!("0x{}", hex::encode(sig)), ps["signature"].as_str().unwrap());
}

#[test]
fn eip712_matches_ethers() {
    let f = fixture("eip712.json");
    let parse = |k: &str| serde_json::from_str::<Value>(f[k]["json"].as_str().unwrap()).unwrap();
    for k in ["mail", "rich"] {
        let typed = parse(k);
        assert_eq!(
            format!("0x{}", hex::encode(eip712::digest(&typed).unwrap())),
            f[k]["digest"].as_str().unwrap(),
            "{k}"
        );
        let primary = typed["primaryType"].as_str().unwrap();
        assert_eq!(eip712::encode_type(&typed, primary).unwrap(), f[k]["encodeType"].as_str().unwrap());
    }
    let sig = Wallet::restore(ABANDON, "").unwrap().sign_typed_data(&parse("rich"), 0, 0).unwrap();
    assert_eq!(format!("0x{}", hex::encode(sig)), f["richSig"].as_str().unwrap());
    let cow = cicada_core::derivation::SecpKey::from_bytes(&cicada_core::hash::keccak256(b"cow")).unwrap();
    let sig = sign_prehash(&cow, &eip712::digest(&parse("mail")).unwrap()).rsv();
    assert_eq!(format!("0x{}", hex::encode(sig)), f["mailSig"].as_str().unwrap());
}

#[test]
fn vault_preserves_bip39_passphrase() {
    let fast = KdfParams { m_cost: 8, t_cost: 1, p_cost: 1 };
    let w = Wallet::restore(ABANDON, "TREZOR").unwrap();
    let (back, params) = Wallet::open(&w.seal("pw", fast).unwrap(), "pw").unwrap();
    assert_eq!(params, fast);
    assert_eq!(back.phrase(), ABANDON);
    assert_eq!(back.address(Chain::Ethereum, 0, 0).unwrap(), "0x9c32F71D4DB8Fb9e1A58B0a80dF79935e7256FA6");
}

#[test]
fn utxo_transactions_match_bitcoinjs_and_bitcore() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("utxo.json");
    assert_eq!(cases.as_array().unwrap().len(), 9);
    for case in cases.as_array().unwrap() {
        let chain = Chain::from_id(case["chain"].as_str().unwrap()).unwrap();
        let signed = w.sign_transaction(chain, &case["tx"], 0, 0).unwrap_or_else(|e| panic!("{chain:?}: {e}"));
        assert_eq!(hex::encode(&signed.raw), case["raw"].as_str().unwrap(), "{chain:?} {}", case["tx"]);
        assert_eq!(signed.id, case["txid"].as_str().unwrap());
        assert_eq!(signed.vsize, case["vsize"].as_u64(), "{chain:?} vsize");
        let mut id = cicada_core::signing::utxo::decode(&signed.raw).unwrap().txid;
        id.reverse();
        assert_eq!(hex::encode(id), signed.id);
    }
}

#[test]
fn utxo_rejects_unsafe_requests() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("utxo.json");
    let base = |i: usize| (Chain::from_id(cases[i]["chain"].as_str().unwrap()).unwrap(), cases[i]["tx"].clone());
    let reject = |i: usize, edit: &dyn Fn(&mut Value)| {
        let (chain, mut tx) = base(i);
        edit(&mut tx);
        assert!(w.sign_transaction(chain, &tx, 0, 0).is_err(), "{chain:?} accepted {tx}");
    };
    reject(0, &|t| t["fee"] = "1001".into());
    reject(0, &|t| t["outputs"][0]["value"] = "100".into());
    reject(0, &|t| t["outputs"][0]["address"] = "ltc1qyeljcy9v88jg8sqvnqh0m5q390xruc5r98q9yy".into());
    reject(0, &|t| t["outputs"][0]["address"] = "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs".into());
    reject(0, &|t| t["inputs"][0]["value"] = "0".into());
    reject(0, &|t| t["extra"] = true.into());
    reject(0, &|t| t["inputs"] = serde_json::json!([]));
    reject(1, &|t| t["inputs"][1] = t["inputs"][0].clone());
    reject(4, &|t| {
        t["inputs"][0].as_object_mut().unwrap().remove("prevTx");
    });
    reject(4, &|t| t["inputs"][0]["value"] = "99999".into());
    reject(4, &|t| t["inputs"][0]["index"] = 1.into());
    reject(4, &|t| t["outputs"][0]["value"] = "999999".into());
    reject(6, &|t| t["outputs"][0]["address"] = "bchtest:pr6m7j9njldwwzlg9v7v53unlr4jkmx6eyvwc0uz5t".into());
    reject(0, &|t| {
        t["outputs"][1]["value"] = "39900".into();
        t["fee"] = "100".into();
    });
    reject(0, &|t| {
        t["inputs"][0]["value"] = "5000000".into();
        t["outputs"][0]["value"] = "1000000".into();
        t["outputs"][1]["value"] = "2000000".into();
        t["fee"] = "2000000".into();
    });
    let (_, mut ok) = base(0);
    ok["outputs"][1]["value"] = "39856".into();
    ok["fee"] = "144".into();
    assert_eq!(w.sign_transaction(Chain::Bitcoin, &ok, 0, 0).unwrap().vsize, Some(144));
}

#[test]
fn psbt_signing_matches_bitcoinjs() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("psbt.json");
    assert_eq!(cases.as_array().unwrap().len(), 3);
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let raw = hex::decode(case["psbt"].as_str().unwrap()).unwrap();
        let out = w.sign_psbt(&raw).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(hex::encode(&out.psbt), case["signedPsbt"].as_str().unwrap(), "{name} psbt");
        let want: Vec<u32> = case["signed"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
        assert_eq!(out.signed_inputs, want, "{name} signed inputs");
        assert_eq!(out.fee, case["fee"].as_u64().unwrap(), "{name} fee");
        let change: Vec<usize> = out.outputs.iter().enumerate().filter(|(_, o)| o.change).map(|(n, _)| n).collect();
        let want_change: Vec<usize> =
            case["change"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
        assert_eq!(change, want_change, "{name} change");
        assert!(out.outputs.iter().all(|o| o.address.is_some()), "{name} addresses");
        match case["tx"].as_str() {
            Some(tx) => {
                let signed = out.tx.expect("fully signed psbt extracts");
                assert_eq!(hex::encode(&signed.raw), tx, "{name} tx");
                assert_eq!(signed.id, case["txid"].as_str().unwrap());
                assert_eq!(signed.vsize, case["vsize"].as_u64());
            }
            None => assert!(out.tx.is_none(), "{name} should stay partial"),
        }
        assert!(w.sign_psbt(&out.psbt).is_err(), "{name}: resigning a finalized psbt must find nothing to sign");
    }
}

#[test]
fn psbt_rejects_unsafe_or_malformed() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("psbt.json");
    let base = hex::decode(cases[0]["psbt"].as_str().unwrap()).unwrap();
    let parsed = cicada_core::signing::psbt::Psbt::parse(&base).unwrap();
    assert_eq!(parsed.serialize(), base);
    let reject = |edit: &dyn Fn(&mut cicada_core::signing::psbt::Psbt), why: &str| {
        let mut p = parsed.clone();
        edit(&mut p);
        assert!(w.sign_psbt(&p.serialize()).is_err(), "accepted: {why}");
    };
    reject(&|p| p.inputs[0].retain(|(k, _)| k[0] != 0), "segwit v0 without previous tx");
    reject(&|p| p.inputs[0].retain(|(k, _)| k[0] > 1), "no utxo at all");
    reject(
        &|p| {
            let wu = p.inputs[0].iter_mut().find(|(k, _)| k[0] == 1).unwrap();
            wu.1[0] ^= 1;
        },
        "witness utxo disagrees with previous tx",
    );
    reject(
        &|p| {
            let prev = p.inputs[0].iter_mut().find(|(k, _)| k[0] == 0).unwrap();
            prev.1[5] ^= 1;
        },
        "previous tx does not hash to txid",
    );
    reject(&|p| p.inputs[0].push((vec![3], 0x83u32.to_le_bytes().to_vec())), "ANYONECANPAY sighash");
    reject(&|p| p.inputs[0].retain(|(k, _)| k[0] != 6), "no derivation: nothing to sign");
    reject(
        &|p| {
            let d = p.inputs[0].iter_mut().find(|(k, _)| k[0] == 6).unwrap();
            d.0[5] ^= 1;
        },
        "derivation pubkey mismatch",
    );
    let mut dup = base.clone();
    let at = 5;
    let (key_len, val_len) = (base[at] as usize, base[at + 1 + base[at] as usize] as usize);
    let entry = base[at..at + 2 + key_len + val_len].to_vec();
    dup.splice(at..at, entry);
    assert!(w.sign_psbt(&dup).is_err(), "duplicate global key");
    assert!(w.sign_psbt(&base[..base.len() - 1]).is_err(), "truncated");
    assert!(w.sign_psbt(&[base.clone(), vec![0]].concat()).is_err(), "trailing bytes");
    assert!(w.sign_psbt(b"psbt").is_err(), "bad magic");
}

#[test]
fn address_validation_accepts_every_supported_form() {
    use cicada_core::validate::validate;
    let w = Wallet::restore(ABANDON, "").unwrap();
    for chain in Chain::ALL {
        let own = w.address(chain, 0, 0).unwrap();
        let v = validate(chain, &own).unwrap_or_else(|e| panic!("{chain:?} own address {own}: {e}"));
        assert!(v.tag.is_none());
    }
    let tr = w.taproot_address(0, false, 0).unwrap();
    for (chain, addr, kind, normalized) in [
        (Chain::Bitcoin, "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA", "p2pkh", "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA"),
        (Chain::Bitcoin, "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy", "p2sh", "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy"),
        (
            Chain::Bitcoin,
            "BC1QCR8TE4KR609GCAWUTMRZA0J4XV80JY8Z306FYU",
            "p2wpkh",
            "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu",
        ),
        (
            Chain::Bitcoin,
            "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
            "p2wsh",
            "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
        ),
        (Chain::Bitcoin, tr.as_str(), "p2tr", tr.as_str()),
        (Chain::Litecoin, "LUWPbpM43E2p7ZSh8cyTBEkvpHmr3cB8Ez", "p2pkh", "LUWPbpM43E2p7ZSh8cyTBEkvpHmr3cB8Ez"),
        (Chain::Dogecoin, "DBus3bamQjgJULBJtYXpEzDWQRwF5iwxgC", "p2pkh", "DBus3bamQjgJULBJtYXpEzDWQRwF5iwxgC"),
        (
            Chain::BitcoinCash,
            "qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2",
            "p2pkh",
            "bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2",
        ),
        (
            Chain::Ethereum,
            "0x9858effd232b4033e47d90003d41ec34ecaeda94",
            "account",
            "0x9858EfFD232B4033E47d90003D41EC34EcaEda94",
        ),
        (
            Chain::Ethereum,
            "0x0000000000000000000000000000000000000000",
            "zero",
            "0x0000000000000000000000000000000000000000",
        ),
        (Chain::Aptos, "0x1", "account", "0x0000000000000000000000000000000000000000000000000000000000000001"),
        (Chain::Near, "cicada.near", "named", "cicada.near"),
        (
            Chain::Ton,
            "EQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-U9d",
            "bounceable",
            "0:335996ba9cce6625ebfdd7019ced50927c1a08b1846a289a55efc37c01d77df9",
        ),
    ] {
        let v = validate(chain, addr).unwrap_or_else(|e| panic!("{chain:?} {addr}: {e}"));
        assert_eq!((v.kind, v.normalized.as_str()), (kind, normalized), "{chain:?} {addr}");
    }
    for (x, tag) in [
        ("XVMFQQBMhdouRqhPMuawgBMN1AVFTofPAdRsXG5RkPtUPNQ", None),
        ("XVMFQQBMhdouRqhPMuawgBMN1AVFToDJjGL3vhmPNrNxcgS", Some(12345)),
        ("XVMFQQBMhdouRqhPMuawgBMN1AVFToHhLULG9epfqbfPuTW", Some(u32::MAX)),
        ("XVMFQQBMhdouRqhPMuawgBMN1AVFToUN3u1CU1342EmLWLX", Some(0)),
    ] {
        let v = validate(Chain::Xrp, x).unwrap();
        assert_eq!((v.normalized.as_str(), v.kind, v.tag), ("rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3", "x-address", tag));
        let account = cicada_core::address::decode_xrp("rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3").unwrap();
        assert_eq!(cicada_core::address::x_address(&account, tag), x);
    }
}

#[test]
fn address_validation_rejects_wrong_chain_network_and_typos() {
    use cicada_core::validate::validate;
    let w = Wallet::restore(ABANDON, "").unwrap();
    for a in Chain::ALL {
        let addr = w.address(a, 0, 0).unwrap();
        for b in Chain::ALL.into_iter().filter(|b| *b != a) {
            match (b, validate(b, &addr)) {
                (_, Err(_)) => {}
                (Chain::Near, Ok(v)) if v.kind == "top-level" || v.kind == "eth-implicit" => {}
                (Chain::Sui | Chain::Aptos, Ok(_)) if matches!(a, Chain::Sui | Chain::Aptos) => {}
                (_, Ok(v)) => panic!("{b:?} accepted {a:?} address {addr} as {}", v.kind),
            }
        }
    }
    for (chain, addr) in [
        (Chain::Bitcoin, "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx"),
        (Chain::Bitcoin, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyv"),
        (Chain::Bitcoin, "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs"),
        (Chain::Bitcoin, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306FYU"),
        (Chain::Bitcoin, "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn"),
        (Chain::Bitcoin, " bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
        (Chain::Bitcoin, ""),
        (Chain::BitcoinCash, "bchtest:pr6m7j9njldwwzlg9v7v53unlr4jkmx6eyvwc0uz5t"),
        (Chain::Ethereum, "0x9858EfFD232B4033E47d90003D41EC34EcaEda95"),
        (Chain::Ethereum, "0x9858EFFD232B4033E47d90003D41EC34EcaEda94"),
        (Chain::Ethereum, "9858effd232b4033e47d90003d41ec34ecaeda94"),
        (Chain::Xrp, "TVHLFWLKvbMv1LFzd6FA2Bf9MPpcy41LgSHbDjzuFYWrX2S"),
        (Chain::Xrp, "XVMFQQBMhdouRqhPMuawgBMN1AVFToDJjGL3vhmPNrNxcgT"),
        (Chain::Solana, "11111111111111111111111111111111111"),
        (Chain::Ton, "kQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-fTX"),
        (Chain::Near, "Cicada.near"),
        (Chain::Sui, "0x1"),
    ] {
        assert!(validate(chain, addr).is_err(), "{chain:?} accepted {addr:?}");
    }
}

#[test]
fn evm_review_decodes_and_flags() {
    use cicada_core::review;
    let w = Wallet::restore(ABANDON, "").unwrap();
    let f = fixture("evm.json");
    let base = || serde_json::json!({ "chainId": 1, "nonce": 0, "maxPriorityFeePerGas": "1", "maxFeePerGas": "20000000000", "gas": 100000, "to": "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48" });
    let call = |name: &str| {
        let mut tx = base();
        tx["data"] = f["calls"][name].clone();
        w.review_evm_transaction(&tx, 0, 0).unwrap()
    };
    let has = |r: &review::Review, flag: &str| r.flags.contains(&flag);

    let r = call("approveUnlimited");
    assert_eq!(r.action, "erc20-approve");
    assert!(has(&r, "unlimited-approval"));
    assert_eq!(r.details["spender"], "0x000000000022D473030F116dDEE9F6B43aC78BA3");
    assert_eq!(r.details["maxNetworkFee"], "2000000000000000");
    let r = call("approveExact");
    assert!(has(&r, "token-approval") && !has(&r, "unlimited-approval"));
    assert_eq!(r.details["amount"], "2500000");
    assert_eq!(call("revoke").action, "erc20-revoke");
    assert!(has(&call("increaseAllowance"), "unlimited-approval"));
    assert!(has(&call("approveAll"), "approval-for-all"));
    assert_eq!(call("revokeAll").action, "nft-revoke-all");
    assert!(call("revokeAll").flags.is_empty());
    let r = call("transferFromOther");
    assert!(has(&r, "transfer-from-other"));
    assert_eq!(call("batch").action, "erc1155-batch-transfer");
    let r = call("unknown");
    assert_eq!((r.action, has(&r, "blind-signing")), ("contract-call", true));

    let erc20 = w.review_evm_transaction(&f["tokens"][0]["tx"], 0, 0).unwrap();
    assert_eq!(erc20.action, "erc20-transfer");
    assert_eq!(erc20.details["recipient"], "0x3535353535353535353535353535353535353535");
    assert_eq!(erc20.details["amount"], "2500000");
    let nft = w.review_evm_transaction(&f["tokens"][2]["tx"], 0, 0).unwrap();
    assert_eq!(
        (nft.action, nft.details["tokenId"].as_str(), nft.details["amount"].as_str()),
        ("erc1155-transfer", Some("42"), Some("3"))
    );
    assert!(nft.flags.is_empty());

    let mut deploy = base();
    deploy.as_object_mut().unwrap().remove("to");
    deploy["data"] = "0x6080".into();
    assert!(has(&w.review_evm_transaction(&deploy, 0, 0).unwrap(), "contract-deployment"));
    let mut zero = base();
    zero["to"] = "0x0000000000000000000000000000000000000000".into();
    zero["value"] = "1".into();
    let r = w.review_evm_transaction(&zero, 0, 0).unwrap();
    assert_eq!(r.action, "native-transfer");
    assert!(has(&r, "zero-address-recipient"));
    let mut short = base();
    short["data"] = "0x095ea7b3".into();
    assert!(has(&w.review_evm_transaction(&short, 0, 0).unwrap(), "blind-signing"));

    assert!(has(&review::personal_message(&[7; 32]), "blind-signing"));
    assert_eq!(review::personal_message(b"hello world").details["text"], "hello world");
    assert!(has(&review::personal_message(&[0, 1, 2]), "binary-message"));
}

#[test]
fn typed_data_review_flags_permits() {
    use cicada_core::review::typed_data;
    let now = 1_767_225_600u64;
    let permit = |primary: &str, message: Value, domain: Value| {
        let types = serde_json::json!({
            "Permit": [{"name":"owner","type":"address"},{"name":"spender","type":"address"},{"name":"value","type":"uint256"},{"name":"nonce","type":"uint256"},{"name":"deadline","type":"uint256"}],
            "PermitDetails": [{"name":"token","type":"address"},{"name":"amount","type":"uint160"},{"name":"expiration","type":"uint48"},{"name":"nonce","type":"uint48"}],
            "PermitSingle": [{"name":"details","type":"PermitDetails"},{"name":"spender","type":"address"},{"name":"sigDeadline","type":"uint256"}]
        });
        serde_json::json!({ "types": types, "primaryType": primary, "domain": domain, "message": message })
    };
    let usdc = serde_json::json!({ "name": "USD Coin", "version": "2", "chainId": 1, "verifyingContract": "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48" });
    let msg = |value: &str, deadline: u64| serde_json::json!({ "owner": "0x9858EfFD232B4033E47d90003D41EC34EcaEda94", "spender": "0x3535353535353535353535353535353535353535", "value": value, "nonce": 0, "deadline": deadline });
    let max = "115792089237316195423570985008687907853269984665640564039457584007913129639935";

    let r = typed_data(&permit("Permit", msg(max, now + 3600), usdc.clone()), Some(1), now).unwrap();
    assert_eq!(r.action, "erc2612-permit");
    assert_eq!(r.flags, vec!["permit", "unlimited-approval"]);
    assert_eq!(r.details["spender"], "0x3535353535353535353535353535353535353535");
    let r = typed_data(&permit("Permit", msg("5", now + 400 * 86400), usdc.clone()), Some(137), now).unwrap();
    assert_eq!(r.flags, vec!["permit", "long-expiry", "chain-mismatch"]);
    let r = typed_data(&permit("Permit", msg("5", now - 1), usdc.clone()), Some(1), now).unwrap();
    assert!(r.flags.contains(&"expired"));
    let mut no_contract = usdc.clone();
    no_contract.as_object_mut().unwrap().remove("verifyingContract");
    let r = typed_data(&permit("Permit", msg("5", now + 60), no_contract), Some(1), now).unwrap();
    assert!(r.flags.contains(&"no-verifying-contract"));

    let p2 = serde_json::json!({ "details": { "token": "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48", "amount": "1461501637330902918203684832716283019655932542975", "expiration": "281474976710655", "nonce": 0 }, "spender": "0x3fC91A3afd70395Cd496C647d5a6CC9D4B2b7FAD", "sigDeadline": now + 1800 });
    let p2domain = serde_json::json!({ "name": "Permit2", "chainId": 1, "verifyingContract": "0x000000000022D473030F116dDEE9F6B43aC78BA3" });
    let r = typed_data(&permit("PermitSingle", p2, p2domain), Some(1), now).unwrap();
    assert_eq!(r.action, "permit2-allowance");
    assert_eq!(r.flags, vec!["permit", "unlimited-approval", "long-expiry"]);

    let mail = serde_json::from_str::<Value>(fixture("eip712.json")["mail"]["json"].as_str().unwrap()).unwrap();
    let r = typed_data(&mail, Some(1), now).unwrap();
    assert_eq!((r.action, r.flags.len()), ("typed-data", 0));
    assert!(typed_data(&serde_json::json!({ "types": {}, "primaryType": "X" }), None, now).is_err());
}

#[test]
fn imported_keys_match_reference_wallets() {
    let mut w = Wallet::restore(ABANDON, "").unwrap();
    let k = "0C28FCA386C7A227600B2FE50B7CAE11EC86D3BF1FBE471BE89827E19D72AA1D";
    let ed = "07".repeat(32);
    let sol = "99eUso3aSbE9tqGSTXzo3TLfKb9RkMTURrHKQ1K7Zh3StnzFNUx8FKCPPPPpR479qsw5zv2WNBKmgiz7WqgAJfM";
    for (chain, key, want) in [
        (
            Chain::Bitcoin,
            "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617",
            "bc1qmy63mjadtw8nhzl69ukdepwzsyvv4yex5qlmkd",
        ),
        (
            Chain::Litecoin,
            "T3TccUZx4EXBZaHnFiP9eTr8igDEZoqSjNvbA56Z8vV74oyAcjTK",
            "ltc1qmy63mjadtw8nhzl69ukdepwzsyvv4yexsu9lwa",
        ),
        (Chain::Dogecoin, "QP2GKa5kuU2i2G3xJMH5KL9NErbVYGxMoRiF5trrJJvHzrJ2Ebp7", "DQwaoUd5AZbkCTYu7VWszb9YVjNEFtT2DQ"),
        (Chain::BitcoinCash, k, "bitcoincash:qrvn28wt44dc7wutlghjehy9c2q33j5nyctecw50xm"),
        (Chain::Ethereum, k, "0x29717BF51D8AFcA452459936d395668A576Bce66"),
        (Chain::Tron, k, "TDkLewmd4x2WsEvaYJNSP6YvnmRrf68hK8"),
        (Chain::Xrp, k, "rLoVGDgR196TCT4J4uXKSFyAcbdvARXFmK"),
        (Chain::Solana, sol, "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB"),
        (
            Chain::Stellar,
            "SADQOBYHA4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYHA4DQP54X",
            "GDVEU3DD4KOFECV66VIHWEZOYX4ZKR3WV27L464SIIPOU2IUI3JCZA57",
        ),
        (
            Chain::Sui,
            "suiprivkey1qqrswpc8qurswpc8qurswpc8qurswpc8qurswpc8qurswpc8qurswxzszc4",
            "0xa0ccc8bcc83f6c628340134f8546a21e0618fd1aaa02432bba454c4a2c2233da",
        ),
        (
            Chain::Aptos,
            "ed25519-priv-0x0707070707070707070707070707070707070707070707070707070707070707",
            "0xcc405722b15c00a19d37e51d9a756de1e61b780ad0935f3363bc7fce64edbdad",
        ),
        (Chain::Near, &format!("ed25519:{sol}"), "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"),
        (Chain::Ton, &ed, "UQAqbua3_0G_7K_jgzhjJceolfT-TONGsY65wUoBUtZinP1w"),
    ] {
        let info = w.import_private_key(chain, key, "imported").unwrap_or_else(|e| panic!("{chain:?}: {e}"));
        assert_eq!((info.address.as_str(), info.kind, info.can_sign), (want, "imported", true), "{chain:?}");
    }
    assert!(w
        .import_private_key(Chain::Bitcoin, "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617", "dup")
        .is_err());
    for (chain, bad) in [
        (Chain::Bitcoin, "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ"),
        (Chain::Bitcoin, "T3TccUZx4EXBZaHnFiP9eTr8igDEZoqSjNvbA56Z8vV74oyAcjTK"),
        (Chain::Ethereum, "0x0000000000000000000000000000000000000000000000000000000000000000"),
        (Chain::Ethereum, "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141"),
        (Chain::Ethereum, "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617"),
        (Chain::Solana, "99eUso3aSbE9tqGSTXzo3TLfKb9RkMTURrHKQ1K7Zh3StnzFNUx8FKCPPPPpR479qsw5zv2WNBKmgiz7WqgAJfN"),
        (Chain::Stellar, "GDVEU3DD4KOFECV66VIHWEZOYX4ZKR3WV27L464SIIPOU2IUI3JCZA57"),
        (Chain::Near, sol),
        (Chain::Ton, "abc"),
    ] {
        assert!(w.import_private_key(chain, bad, "").is_err(), "{chain:?} accepted {bad}");
    }

    let mut fresh = Wallet::restore(ABANDON, "").unwrap();
    let evm = fixture("evm.json");
    let eth = fresh
        .import_private_key(Chain::Ethereum, "0x1ab42cc412b618bdea3a599e3c9bae199ebf030895b039e9db1e30dafb12b727", "e")
        .unwrap();
    let case = &evm["transactions"][0];
    let signed = fresh.sign_with_account(eth.id, &case["tx"]).unwrap();
    assert_eq!(format!("0x{}", hex::encode(signed.raw)), case["raw"].as_str().unwrap());
    let btc =
        fresh.import_private_key(Chain::Bitcoin, "KyZpNDKnfs94vbrwhJneDi77V6jF64PWPF8x5cdJb8ifgg2DUc9d", "b").unwrap();
    let utxo = fixture("utxo.json");
    assert_eq!(
        hex::encode(fresh.sign_with_account(btc.id, &utxo[0]["tx"]).unwrap().raw),
        utxo[0]["raw"].as_str().unwrap()
    );
    assert!(fresh.sign_with_account(btc.id, &utxo[1]["tx"]).is_err(), "derived indices must not resolve");
    let s = fresh
        .import_private_key(
            Chain::Solana,
            "27npWoNE4HfmLeQo1TyWcW7NEA28qnsnDK7kcttDQEWrCWnro83HMJ97rMmpvYYZRwDAvG4KRuB7hTBacvwD7bgi",
            "s",
        )
        .unwrap();
    let account = fixture("account.json");
    let sol_case = account.as_array().unwrap().iter().find(|c| c["chain"] == "sol" && c["account"] == 0).unwrap();
    assert_eq!(
        hex::encode(fresh.sign_with_account(s.id, &sol_case["tx"]).unwrap().raw),
        sol_case["raw"].as_str().unwrap()
    );
}

#[test]
fn watch_only_accounts_derive_but_never_sign() {
    let mut w = Wallet::restore(ABANDON, "").unwrap();
    let zpub = "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs";
    let ypub = "ypub6Ww3ibxVfGzLrAH1PNcjyAWenMTbbAosGNB6VvmSEgytSER9azLDWCxoJwW7Ke7icmizBMXrzBx9979FfaHxHcrArf3zbeJJJUZPf663zsP";
    let xpub = "xpub6BosfCnifzxcFwrSzQiqu2DBVTshkCXacvNsWGYJVVhhawA7d4R5WSWGFNbi8Aw6ZRc1brxMyWMzG3DSSSSoekkudhUd9yLb6qx39T9nMdj";
    let dgub = "dgub8rUhDtD3YFGZTUphBfpBbzvFxSMKQXYLzg87Me2ta78r2SdVLmypBUkkxrrn9RTnchsyiJSkHZyLWxD13ibBiXtuFWktBoDaGaZjQUBLNLs";
    let ltc = "zpub6rPo5mF47z5coVm5rvWv7fv181awb7Vckn5Cf3xQXBVKu18kuBHDhNi1Jrb4br6vVD3ZbrnXemEsWJoR18mZwkUdzwD8TQnHDUCGxqZ6swA";
    let eth = "xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";
    let bch = "xpub6ByHsPNSQXTWZ7PLESMY2FufyYWtLXagSUpMQq7Un96SiThZH2iJB1X7pwviH1WtKVeDP6K8d6xxFzzoaFzF3s8BKCZx8oEDdDkNnp4owAZ";
    let z = w.add_watch_only(Chain::Bitcoin, zpub, "cold").unwrap();
    assert_eq!((z.address.as_str(), z.can_sign), ("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu", false));
    for i in 0..3 {
        assert_eq!(w.account_address(z.id, false, i).unwrap(), w.address(Chain::Bitcoin, 0, i).unwrap());
    }
    let y = w.add_watch_only(Chain::Bitcoin, ypub, "").unwrap();
    assert_eq!(y.address, "37VucYSaXLCAsxYyAPfbSi9eh4iEcbShgf");
    assert_eq!(w.account_address(y.id, true, 2).unwrap(), "3Grd7y95JEDTSh9uiVF5q7z2qGzmkP19CV");
    let x = w.add_watch_only(Chain::Bitcoin, xpub, "").unwrap();
    assert_eq!(w.account_address(x.id, false, 5).unwrap(), "19a7HGg32ecPQo49rDeM2NSFJHPqrwSJto");
    assert_eq!(w.add_watch_only(Chain::Dogecoin, dgub, "").unwrap().address, w.address(Chain::Dogecoin, 0, 0).unwrap());
    assert_eq!(w.add_watch_only(Chain::Litecoin, ltc, "").unwrap().address, w.address(Chain::Litecoin, 0, 0).unwrap());
    assert_eq!(w.add_watch_only(Chain::Ethereum, eth, "").unwrap().address, w.address(Chain::Ethereum, 0, 0).unwrap());
    assert_eq!(
        w.add_watch_only(Chain::BitcoinCash, bch, "").unwrap().address,
        w.address(Chain::BitcoinCash, 0, 0).unwrap()
    );
    let a = w.add_watch_only(Chain::Solana, "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB", "").unwrap();
    assert_eq!(a.kind, "watch-address");
    assert!(w.account_address(a.id, false, 1).is_err());
    let x_addr = w.add_watch_only(Chain::Xrp, "XVMFQQBMhdouRqhPMuawgBMN1AVFTofPAdRsXG5RkPtUPNQ", "").unwrap();
    assert_eq!(x_addr.address, "rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3");

    let utxo = fixture("utxo.json");
    assert!(w.sign_with_account(z.id, &utxo[0]["tx"]).is_err());
    for (chain, bad) in [
        (Chain::Bitcoin, "xpub661MyMwAqRbcFkPHucMnrGNzDwb6teAX1RbKQmqtEF8kK3Z7LZ59qafCjB9eCRLiTVG3uxBxgKvRgbubRhqSKXnGGb1aoaqLrpMBDrVxga8"),
        (Chain::Bitcoin, "xprv9xpXFhFpqdQK3TmytPBqXtGSwS3DLjojFhTGht8gwAAii8py5X6pxeBnQ6ehJiyJ6nDjWGJfZ95WxByFXVkDxHXrqu53WCRGypk2ttuqncb"),
        (Chain::Ethereum, zpub),
        (Chain::Dogecoin, ltc),
        (Chain::Bitcoin, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyv"),
        (Chain::Solana, zpub),
    ] {
        assert!(w.add_watch_only(chain, bad, "").is_err(), "{chain:?} accepted {bad}");
    }
    assert!(w
        .add_watch_only(Chain::Bitcoin, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu", "x".repeat(65).as_str())
        .is_err());
    assert!(w.add_watch_only(Chain::Bitcoin, "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu", "a\nb").is_err());
}

#[test]
fn extra_accounts_survive_the_vault_and_old_vaults_open() {
    let fast = KdfParams { m_cost: 8, t_cost: 1, p_cost: 1 };
    let mut w = Wallet::restore(ABANDON, "TREZOR").unwrap();
    let old = w.seal("pw", fast).unwrap();
    let i = w.import_private_key(Chain::Ethereum, &"11".repeat(32), "hot \"wallet\" ✓").unwrap();
    let z = w
        .add_watch_only(
            Chain::Bitcoin,
            "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs",
            "cold",
        )
        .unwrap();
    w.add_watch_only(Chain::Ton, "EQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-U9d", "").unwrap();
    w.remove_account(z.id).unwrap();
    assert!(w.remove_account(z.id).is_err());
    let before = w.accounts().unwrap();
    let (back, _) = Wallet::open(&w.seal("pw", fast).unwrap(), "pw").unwrap();
    assert_eq!(back.accounts().unwrap(), before);
    assert_eq!(back.accounts().unwrap()[0].label, "hot \"wallet\" ✓");
    assert_eq!(back.address(Chain::Ethereum, 0, 0).unwrap(), "0x9c32F71D4DB8Fb9e1A58B0a80dF79935e7256FA6");
    let tx = &fixture("evm.json")["transactions"][0]["tx"];
    assert_eq!(back.sign_with_account(i.id, tx).unwrap(), w.sign_with_account(i.id, tx).unwrap());
    let (legacy, _) = Wallet::open(&old, "pw").unwrap();
    assert!(legacy.accounts().unwrap().is_empty());
    assert_eq!(legacy.address(Chain::Ethereum, 0, 0).unwrap(), "0x9c32F71D4DB8Fb9e1A58B0a80dF79935e7256FA6");
}

#[test]
fn eip3009_authorizations_match_ethers() {
    use cicada_core::dollars::{gasless::Request, Usd};
    let w = Wallet::restore(ABANDON, "").unwrap();
    let now = 1_767_225_600;
    for case in fixture("eip3009.json").as_array().unwrap() {
        let token = case["token"].as_str().unwrap();
        let coin = cicada_core::dollars::find(token).unwrap();
        let units: u128 = case["value"].as_str().unwrap().parse().unwrap();
        let nonce: [u8; 32] = hex::decode(&case["nonce"].as_str().unwrap()[2..]).unwrap().try_into().unwrap();
        let req = Request {
            token,
            to: case["to"].as_str().unwrap(),
            amount: coin.to_usd(units).unwrap(),
            valid_after: case["validAfter"].as_u64().unwrap(),
            valid_before: case["validBefore"].as_u64().unwrap(),
            nonce: Some(nonce),
            now,
        };
        let auth = w.sign_usd_authorization(&req, 0, 0).unwrap();
        assert_eq!(format!("0x{}", hex::encode(auth.signature)), case["signature"].as_str().unwrap(), "{token}");
        assert_eq!(auth.typed_data["message"]["value"], case["value"]);
    }
    let base = |f: &dyn Fn(&mut Request)| {
        let mut r = Request {
            token: "base:usdc",
            to: "0x3535353535353535353535353535353535353535",
            amount: Usd::parse("5").unwrap(),
            valid_after: 0,
            valid_before: now + 600,
            nonce: None,
            now,
        };
        f(&mut r);
        w.sign_usd_authorization(&r, 0, 0)
    };
    let a = base(&|_| {}).unwrap();
    let b = base(&|_| {}).unwrap();
    assert_ne!(a.typed_data["message"]["nonce"], b.typed_data["message"]["nonce"], "nonces must be random");
    for (why, edit) in [
        ("no EIP-3009", &(|r: &mut Request| r.token = "ethereum:usdt") as &dyn Fn(&mut Request)),
        ("bsc", &|r| r.token = "bsc:usdc"),
        ("solana", &|r| r.token = "solana:usdc"),
        ("zero", &|r| r.amount = Usd::ZERO),
        ("self", &|r| r.to = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"),
        ("zero address", &|r| r.to = "0x0000000000000000000000000000000000000000"),
        ("contract", &|r| r.to = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
        ("expired", &|r| r.valid_before = now),
        ("window", &|r| r.valid_before = now + 86_401),
        ("future", &|r| {
            r.valid_after = now + 90_000;
            r.valid_before = now + 90_600;
        }),
        ("bad checksum", &|r| r.to = "0x9858EfFD232B4033E47d90003D41EC34EcaEda95"),
    ] {
        assert!(base(edit).is_err(), "accepted: {why}");
    }
    assert!(base(&|r| r.valid_before = now + 86_400).is_ok());
}

#[test]
fn dollar_balance_and_send_planning() {
    use cicada_core::dollars::plan::{balance, holdings, plan_send, rails};
    use cicada_core::dollars::Usd;
    let usd = |s: &str| Usd::parse(s).unwrap();
    let held = holdings(&serde_json::json!([
        { "token": "base:usdc", "units": "3000000" },
        { "token": "solana:usdc", "units": "10000000" },
        { "token": "ethereum:usdt", "units": "50000000" },
        { "token": "bsc:usdc", "units": "1999999999999999999" }
    ]))
    .unwrap();
    let b = balance(&held).unwrap();
    assert_eq!(b.total, usd("64.999999"));
    assert_eq!(b.total.display(), "$64.99");
    assert_eq!(b.rows[0].0.id(), "ethereum:usdt");

    let to = rails(&serde_json::json!([
        { "network": "base", "address": "0x3535353535353535353535353535353535353535" },
        { "network": "solana", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" },
        { "network": "ethereum", "address": "0x3535353535353535353535353535353535353535" }
    ]))
    .unwrap();
    let gas = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let ids = |legs: &[cicada_core::dollars::plan::Leg]| {
        legs.iter().map(|l| (l.coin.id(), l.usd.exact(), l.gasless)).collect::<Vec<_>>()
    };

    let p = plan_send(&held, &to, usd("2.50"), &gas(&[])).unwrap();
    assert_eq!(ids(&p), vec![("base:usdc".into(), "2.50".into(), true)]);
    assert_eq!(p[0].units, 2_500_000);
    let p = plan_send(&held, &to, usd("5"), &gas(&["solana"])).unwrap();
    assert_eq!(ids(&p), vec![("solana:usdc".into(), "5.00".into(), false)], "one leg beats a split");
    let p = plan_send(&held, &to, usd("12"), &gas(&["solana"])).unwrap();
    assert_eq!(ids(&p), vec![("base:usdc".into(), "3.00".into(), true), ("solana:usdc".into(), "9.00".into(), false)]);
    let total: u128 = p.iter().map(|l| l.usd.micros()).sum();
    assert_eq!(total, usd("12").micros());
    let p = plan_send(&held, &to, usd("12"), &gas(&["solana", "ethereum"])).unwrap();
    assert_eq!(ids(&p), vec![("ethereum:usdt".into(), "12.00".into(), false)]);

    let short = plan_send(&held, &to, usd("100"), &gas(&["solana", "ethereum"])).unwrap_err().to_string();
    assert!(short.contains("insufficient funds: short by $35.00"), "{short}");
    let only_base =
        rails(&serde_json::json!([{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }]))
            .unwrap();
    let unreachable = plan_send(&held, &only_base, usd("10"), &gas(&["solana"])).unwrap_err().to_string();
    assert!(unreachable.contains("cannot reach this recipient"), "{unreachable}");
    let no_gas = plan_send(&held, &to, usd("5"), &gas(&[])).unwrap_err().to_string();
    assert!(no_gas.contains("cannot reach"), "{no_gas}");
    assert!(plan_send(&held, &to, Usd::ZERO, &gas(&[])).is_err());
    assert!(plan_send(&held, &[], usd("1"), &gas(&[])).is_err());

    let usdt_only = rails(&serde_json::json!([
        { "network": "ethereum", "address": "0x3535353535353535353535353535353535353535", "tokens": ["usdc"] }
    ]))
    .unwrap();
    assert!(plan_send(&held, &usdt_only, usd("1"), &gas(&["ethereum"])).is_err(), "recipient refuses USDT");

    for (bad, why) in [
        (
            serde_json::json!([{ "network": "base", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" }]),
            "wrong chain",
        ),
        (serde_json::json!([{ "network": "base", "address": "0x0000000000000000000000000000000000000000" }]), "zero"),
        (serde_json::json!([{ "network": "dogechain", "address": "x" }]), "network"),
        (
            serde_json::json!([{ "network": "base", "address": "0x3535353535353535353535353535353535353535", "tokens": ["dai"] }]),
            "token",
        ),
        (
            serde_json::json!([
                { "network": "base", "address": "0x3535353535353535353535353535353535353535" },
                { "network": "BASE", "address": "0x3535353535353535353535353535353535353535" }
            ]),
            "duplicate",
        ),
    ] {
        assert!(rails(&bad).is_err(), "accepted rail: {why}");
    }
    assert!(holdings(
        &serde_json::json!([{ "token": "base:usdc", "units": "1" }, { "token": "base:usdc", "units": "2" }])
    )
    .is_err());
    assert!(holdings(&serde_json::json!([{ "token": "ethereum:dai", "units": "1" }])).is_err());
    assert!(holdings(&serde_json::json!([{ "token": "base:usdc", "units": "1", "frozen": "yes" }])).is_err());

    let with_frozen = holdings(&serde_json::json!([
        { "token": "base:usdc", "units": "3000000", "frozen": true },
        { "token": "solana:usdc", "units": "10000000" }
    ]))
    .unwrap();
    let evm =
        rails(&serde_json::json!([{ "network": "evm", "address": "0x3535353535353535353535353535353535353535" }]))
            .unwrap();
    let nets: Vec<&str> = evm.iter().map(|r| r.network.as_str()).collect();
    assert_eq!(nets, ["ethereum", "base", "arbitrum", "optimism", "polygon", "avalanche", "bsc"]);
    let p = plan_send(&held, &evm, usd("2"), &gas(&[])).unwrap();
    assert_eq!(ids(&p), vec![("base:usdc".into(), "2.00".into(), true)], "one EVM address receives on every EVM chain");
    assert!(rails(&serde_json::json!([{ "network": "evm", "address": "0x3535353535353535353535353535353535353535", "tokens": ["usdc"] }])).is_err());
    assert!(rails(
        &serde_json::json!([{ "network": "evm", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" }])
    )
    .is_err());
    let b = balance(&with_frozen).unwrap();
    assert_eq!((b.total, b.frozen), (usd("10"), usd("3")));
    assert_eq!(b.rows.last().unwrap().0.id(), "base:usdc");
    let p = plan_send(&with_frozen, &to, usd("2"), &gas(&["solana"])).unwrap();
    assert_eq!(ids(&p), vec![("solana:usdc".into(), "2.00".into(), false)], "frozen USDC is never spent");
    let err = plan_send(&with_frozen, &to, usd("11"), &gas(&["solana"])).unwrap_err().to_string();
    assert!(err.contains("insufficient funds: short by $1.00"), "{err}");
}

#[test]
fn planned_legs_sign_on_their_chain() {
    use cicada_core::dollars::plan::{holdings, plan_send, rails};
    use cicada_core::dollars::{gasless::Request, Usd};
    let w = Wallet::restore(ABANDON, "").unwrap();
    let held = holdings(&serde_json::json!([
        { "token": "base:usdc", "units": "1000000" },
        { "token": "solana:pyusd", "units": "5000000" },
        { "token": "polygon:usdt", "units": "5000000" },
        { "token": "tron:usdt", "units": "5000000" }
    ]))
    .unwrap();
    let to = rails(&serde_json::json!([
        { "network": "base", "address": "0x3535353535353535353535353535353535353535" },
        { "network": "polygon", "address": "0x3535353535353535353535353535353535353535" },
        { "network": "solana", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" },
        { "network": "tron", "address": "TDkLewmd4x2WsEvaYJNSP6YvnmRrf68hK8" }
    ]))
    .unwrap();
    let gas: Vec<String> = ["polygon", "solana", "tron"].iter().map(|s| s.to_string()).collect();
    let legs = plan_send(&held, &to, Usd::parse("16").unwrap(), &gas).unwrap();
    let order: Vec<String> = legs.iter().map(|l| l.coin.id()).collect();
    assert_eq!(order, ["base:usdc", "polygon:usdt", "solana:pyusd", "tron:usdt"]);
    for leg in &legs {
        let req = leg.request();
        match req["method"].as_str().unwrap() {
            "eip3009" => {
                let r = Request {
                    token: req["token"].as_str().unwrap(),
                    to: req["to"].as_str().unwrap(),
                    amount: Usd::parse(req["amount"].as_str().unwrap()).unwrap(),
                    valid_after: 0,
                    valid_before: 1_767_226_200,
                    nonce: None,
                    now: 1_767_225_600,
                };
                let a = w.sign_usd_authorization(&r, 0, 0).unwrap();
                assert_eq!(a.typed_data["message"]["value"], "1000000");
            }
            _ => {
                let chain = Chain::from_id(req["chain"].as_str().unwrap()).unwrap();
                let mut tx = req["tx"].clone();
                match chain {
                    Chain::Ethereum => {
                        for (k, v) in [
                            ("nonce", "0"),
                            ("gas", "65000"),
                            ("maxFeePerGas", "100000000000"),
                            ("maxPriorityFeePerGas", "30000000000"),
                        ] {
                            tx[k] = v.into();
                        }
                        let review = w.review_evm_transaction(&tx, 0, 0).unwrap();
                        assert_eq!(
                            (review.action, review.details["amount"].as_str()),
                            ("erc20-transfer", Some("5000000"))
                        );
                    }
                    Chain::Solana => {
                        tx["recentBlockhash"] = "US517G5965aydkZ46HS38QLi7UQiSojurfbQfKCELFx".into();
                        assert_eq!(tx["tokenProgram"], "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");
                    }
                    Chain::Tron => {
                        for (k, v) in [
                            ("feeLimit", Value::from(30_000_000u64)),
                            ("refBlockBytes", "a1b2".into()),
                            ("refBlockHash", "0102030405060708".into()),
                            ("timestamp", 1_767_225_600_000u64.into()),
                            ("expiration", 1_767_225_660_000u64.into()),
                        ] {
                            tx[k] = v;
                        }
                    }
                    _ => unreachable!(),
                }
                w.sign_transaction(chain, &tx, 0, 0).unwrap_or_else(|e| panic!("{chain:?} leg {tx}: {e}"));
            }
        }
    }
}

#[test]
fn pay_requests_are_signed_and_interoperable() {
    use cicada_core::dollars::request::PayRequest;
    use cicada_core::dollars::Usd;
    let w = Wallet::restore(ABANDON, "").unwrap();
    let now = 1_767_225_600;
    let spec = serde_json::json!({
        "rails": [
            { "network": "base", "address": "0x3535353535353535353535353535353535353535" },
            { "network": "solana", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB", "tokens": ["usdc"] }
        ],
        "amount": "12.50",
        "name": "Ana & Co",
        "memo": "Pizza 🍕 #42",
        "id": "inv-42",
        "expires": now + 3600
    });
    let uri = w.create_pay_request(&spec, 0, 0).unwrap();
    assert!(uri.starts_with("cicada:pay?r="));
    let req = PayRequest::parse(&uri, now).unwrap();
    assert_eq!(cicada_core::address::eip55(&req.signer), "0x9858EfFD232B4033E47d90003D41EC34EcaEda94");
    assert_eq!(req.amount, Some(Usd::parse("12.5").unwrap()));
    assert_eq!(req.rails.len(), 2);
    assert_eq!(
        req.solana_pay("solana:usdc").unwrap(),
        "solana:GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB?amount=12.5&spl-token=EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v&label=Ana+%26+Co&message=Pizza+%F0%9F%8D%95+%2342&memo=inv-42"
    );
    assert!(req.solana_pay("solana:usdt").is_err(), "recipient only accepts USDC on solana");
    assert_eq!(
        req.eip681("base:usdc").unwrap(),
        "ethereum:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913@8453/transfer?address=0x3535353535353535353535353535353535353535&uint256=12500000"
    );
    assert!(req.eip681("ethereum:usdc").is_err(), "no ethereum rail");

    let open = w
        .create_pay_request(
            &serde_json::json!({ "rails": [{ "network": "solana", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" }] }),
            0,
            0,
        )
        .unwrap();
    let open = PayRequest::parse(&open, now).unwrap();
    assert_eq!(
        open.solana_pay("solana:usdc").unwrap(),
        "solana:GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB?spl-token=EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
    );
    let tiny = w
        .create_pay_request(
            &serde_json::json!({ "rails": [{ "network": "solana", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" }], "amount": "0.000001" }),
            0,
            0,
        )
        .unwrap();
    assert!(PayRequest::parse(&tiny, now).unwrap().solana_pay("solana:usdc").unwrap().contains("amount=0.000001&"));

    assert!(PayRequest::parse(&uri, now + 3600).is_err(), "expired");
    let (body, sig) = uri.split_once("&s=").unwrap();
    let tampered_body = {
        let raw = body.strip_prefix("cicada:pay?r=").unwrap();
        let mut payload: Value = {
            let decoded = base64url(raw);
            serde_json::from_slice(&decoded).unwrap()
        };
        payload["rails"][0]["address"] = "0x29717BF51D8AFcA452459936d395668A576Bce66".into();
        format!("cicada:pay?r={}&s={sig}", base64url_encode(payload.to_string().as_bytes()))
    };
    let err = PayRequest::parse(&tampered_body, now).unwrap_err().to_string();
    assert!(err.contains("altered"), "{err}");
    let mut flipped = uri.clone().into_bytes();
    let last = flipped.len() - 3;
    flipped[last] = if flipped[last] == b'A' { b'B' } else { b'A' };
    assert!(PayRequest::parse(std::str::from_utf8(&flipped).unwrap(), now).is_err());
    for bad in ["cicada:pay?r=", "https://x", "cicada:pay?r=e30&s=", &format!("{uri}x")] {
        assert!(PayRequest::parse(bad, now).is_err(), "{bad}");
    }
    for (bad, why) in [
        (serde_json::json!({ "rails": [] }), "no rails"),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }], "amount": "0" }),
            "zero",
        ),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }], "memo": "x".repeat(141) }),
            "memo",
        ),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }], "id": "a b" }),
            "id",
        ),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }], "name": "a\u{0}" }),
            "control",
        ),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "0x3535353535353535353535353535353535353535" }], "extra": 1 }),
            "field",
        ),
        (
            serde_json::json!({ "rails": [{ "network": "base", "address": "GmaDrppBC7P5ARKV8g3djiwP89vz1jLK23V2GBjuAEGB" }] }),
            "rail",
        ),
    ] {
        assert!(w.create_pay_request(&bad, 0, 0).is_err(), "accepted: {why}");
    }
}

fn base64url(s: &str) -> Vec<u8> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let (mut acc, mut n, mut out) = (0u32, 0, vec![]);
    for c in s.bytes() {
        acc = acc << 6 | A.iter().position(|x| *x == c).unwrap() as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    out
}

fn base64url_encode(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let (mut acc, mut n, mut out) = (0u32, 0, String::new());
    for x in b {
        acc = acc << 8 | u32::from(*x);
        n += 8;
        while n >= 6 {
            n -= 6;
            out.push(A[(acc >> n & 63) as usize] as char);
        }
    }
    if n > 0 {
        out.push(A[(acc << (6 - n) & 63) as usize] as char);
    }
    out
}

#[test]
fn dollar_balances_are_proven_from_recorded_nodes() {
    use cicada_core::proof::{dollar_balance, dollar_balance_at, header, Header};
    let records = fixture("proofs.json");
    let mut proven = 0;
    for r in records.as_array().unwrap() {
        let network = r["network"].as_str().unwrap();
        let token = format!("{network}:usdc");
        if network == "avalanche" {
            assert!(header(&r["header"]).is_err(), "coreth headers carry extra fields we do not rebuild");
            let hex32 =
                |k: &str| <[u8; 32]>::try_from(hex::decode(&r["header"][k].as_str().unwrap()[2..]).unwrap()).unwrap();
            let h = Header { hash: hex32("hash"), number: 0, timestamp: 0, state_root: hex32("stateRoot") };
            for case in r["cases"].as_array().unwrap() {
                let err = dollar_balance_at(&token, case["holder"].as_str().unwrap(), &h, &case["proof"]).unwrap_err();
                assert!(err.to_string().contains("quorum"), "avalanche is not provable: {err}");
            }
            continue;
        }
        let h = header(&r["header"]).unwrap_or_else(|e| panic!("{network} header: {e}"));
        for case in r["cases"].as_array().unwrap() {
            let holder = case["holder"].as_str().unwrap();
            let got = dollar_balance_at(&token, holder, &h, &case["proof"])
                .unwrap_or_else(|e| panic!("{network} {holder}: {e}"));
            assert_eq!(got.units.to_string(), case["balance"].as_str().unwrap(), "{network} {holder}");
            assert_eq!(got.blacklisted, case["blacklisted"].as_bool().unwrap(), "{network} {holder} blacklist");
            assert_eq!(dollar_balance(&token, holder, &r["header"], &case["proof"]).unwrap(), got);
            proven += 1;
        }
    }
    assert_eq!(proven, 12);
}

#[test]
fn balance_proofs_reject_every_lie() {
    use cicada_core::proof::dollar_balance;
    let records = fixture("proofs.json");
    let r = &records[0];
    let case = &r["cases"][0];
    let holder = case["holder"].as_str().unwrap();
    let ok = |h: &Value, p: &Value| dollar_balance("ethereum:usdc", holder, h, p);
    assert!(ok(&r["header"], &case["proof"]).is_ok());

    let mut h = r["header"].clone();
    h["stateRoot"] = format!("0x{}", "11".repeat(32)).into();
    assert!(ok(&h, &case["proof"]).is_err(), "swapped state root breaks the block hash");
    let mut h = r["header"].clone();
    h["number"] = "0x1".into();
    assert!(ok(&h, &case["proof"]).is_err());
    let mut h = r["header"].clone();
    h.as_object_mut().unwrap().remove("withdrawalsRoot");
    assert!(ok(&h, &case["proof"]).is_err(), "fork fields must be contiguous");

    let flip = |path: &[&str], node: usize| {
        let mut p = case["proof"].clone();
        let mut cursor = &mut p;
        for k in path {
            cursor = if let Ok(i) = k.parse::<usize>() { &mut cursor[i] } else { &mut cursor[*k] };
        }
        let s = cursor[node].as_str().unwrap().to_string();
        let mut b = hex::decode(&s[2..]).unwrap();
        let at = b.len() - 3;
        b[at] ^= 1;
        cursor[node] = format!("0x{}", hex::encode(b)).into();
        p
    };
    for node in 0..case["proof"]["accountProof"].as_array().unwrap().len() {
        assert!(ok(&r["header"], &flip(&["accountProof"], node)).is_err(), "account node {node}");
    }
    for node in 0..case["proof"]["storageProof"][0]["proof"].as_array().unwrap().len() {
        assert!(ok(&r["header"], &flip(&["storageProof", "0", "proof"], node)).is_err(), "storage node {node}");
    }

    let mut p = case["proof"].clone();
    p["storageProof"][0]["proof"].as_array_mut().unwrap().pop();
    assert!(ok(&r["header"], &p).is_err(), "truncated proof");
    let mut p = case["proof"].clone();
    p["storageProof"].as_array_mut().unwrap().remove(1);
    assert!(ok(&r["header"], &p).is_err(), "implementation slot is required");
    let mut p = case["proof"].clone();
    p["address"] = "0x3535353535353535353535353535353535353535".into();
    assert!(ok(&r["header"], &p).is_err());

    let trusted: [u8; 32] = hex::decode(&r["header"]["hash"].as_str().unwrap()[2..]).unwrap().try_into().unwrap();
    assert!(cicada_core::proof::dollar_balance_trusted(
        "ethereum:usdc",
        holder,
        &r["header"],
        &case["proof"],
        &trusted
    )
    .is_ok());
    let mut other_hash = trusted;
    other_hash[0] ^= 1;
    assert!(
        cicada_core::proof::dollar_balance_trusted("ethereum:usdc", holder, &r["header"], &case["proof"], &other_hash)
            .is_err(),
        "a valid header that is not the trusted one"
    );
    let j = cicada_core::proof::prove_json(
        "ethereum:usdc",
        holder,
        &r["header"],
        &case["proof"],
        Some(r["header"]["hash"].as_str().unwrap()),
    )
    .unwrap();
    assert_eq!((j["headerTrusted"].as_bool(), j["units"].as_str()), (Some(true), case["balance"].as_str()));
    let other = &r["cases"][1];
    assert!(dollar_balance("ethereum:usdc", holder, &r["header"], &other["proof"]).is_err(), "another holder's proof");
    let polygon = &records[2];
    assert!(
        dollar_balance("ethereum:usdc", holder, &polygon["header"], &case["proof"]).is_err(),
        "proof from another chain"
    );
    assert!(dollar_balance("base:usdc", holder, &r["header"], &case["proof"]).is_err(), "wrong token");
    assert!(dollar_balance("ethereum:usdt", holder, &r["header"], &case["proof"]).is_err(), "USDT has no proof layout");
    assert!(dollar_balance("solana:usdc", holder, &r["header"], &case["proof"]).is_err());
}

#[test]
fn bip86_taproot_addresses() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    for (account, change, index, want) in [
        (0, false, 0, "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"),
        (0, false, 1, "bc1p4qhjn9zdvkux4e44uhx8tc55attvtyu358kutcqkudyccelu0was9fqzwh"),
        (0, true, 0, "bc1p3qkhfews2uk44qtvauqyr2ttdsw7svhkl9nkm9s9c3x4ax5h60wqwruhk7"),
        (1, false, 3, "bc1pnacmdf5ppsv9mqnuanthyyrxvvws09eke69gwsas8nzx9jreppfqjkaz79"),
    ] {
        assert_eq!(w.taproot_address(account, change, index).unwrap(), want);
    }
}

#[test]
fn taproot_rejects_unsafe_requests() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("utxo.json");
    let tr = cases[7]["tx"].clone();
    let reject = |chain: Chain, edit: &dyn Fn(&mut Value)| {
        let mut tx = tr.clone();
        edit(&mut tx);
        assert!(w.sign_transaction(chain, &tx, 0, 0).is_err(), "accepted {tx}");
    };
    reject(Chain::Bitcoin, &|t| t["inputs"][0]["taproot"] = "yes".into());
    reject(Chain::Bitcoin, &|t| t["outputs"][0]["taproot"] = true.into());
    reject(Chain::Litecoin, &|t| t["outputs"][0]["address"] = "ltc1qjmxnz78nmc8nq77wuxh25n2es7rzm5c2rkk4wh".into());
    let mut ltc = cases[2]["tx"].clone();
    ltc["inputs"][0]["taproot"] = true.into();
    assert!(w.sign_transaction(Chain::Litecoin, &ltc, 0, 0).is_err());
    let mut wrong_kind = tr.clone();
    wrong_kind["inputs"][0]["taproot"] = false.into();
    let signed = w.sign_transaction(Chain::Bitcoin, &wrong_kind, 0, 0).unwrap();
    assert_ne!(hex::encode(signed.raw), cases[7]["raw"].as_str().unwrap());
}

#[test]
fn utxo_change_output_derives_from_wallet() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let (_, mut tx) = (0, fixture("utxo.json")[0]["tx"].clone());
    let want = w.sign_transaction(Chain::Bitcoin, &tx, 0, 0).unwrap();
    tx["outputs"][1] = serde_json::json!({ "change": 0, "value": "39000" });
    assert_eq!(w.sign_transaction(Chain::Bitcoin, &tx, 0, 0).unwrap(), want);
}

#[test]
fn account_chains_match_official_sdks() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("account.json");
    let mut seen = std::collections::BTreeSet::new();
    for case in cases.as_array().unwrap() {
        let chain = Chain::from_id(case["chain"].as_str().unwrap()).unwrap();
        let (account, index) = (case["account"].as_u64().unwrap() as u32, case["index"].as_u64().unwrap_or(0) as u32);
        let signed =
            w.sign_transaction(chain, &case["tx"], account, index).unwrap_or_else(|e| panic!("{chain:?}: {e}"));
        assert_eq!(hex::encode(&signed.raw), case["raw"].as_str().unwrap(), "{chain:?} {}", case["tx"]);
        if let Some(id) = case["id"].as_str() {
            assert_eq!(signed.id, id, "{chain:?} id");
        }
        if let Some(sig) = case["signature"].as_str() {
            assert_eq!(hex::encode(signed.signature.unwrap()), sig, "{chain:?} signature");
        }
        seen.insert(chain.id());
    }
    assert_eq!(seen.len(), 8);
}

#[test]
fn account_chains_reject_unsafe_requests() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let cases = fixture("account.json");
    let first = |id: &str| cases.as_array().unwrap().iter().find(|c| c["chain"] == id).unwrap()["tx"].clone();
    let reject = |id: &str, edit: &dyn Fn(&mut Value)| {
        let mut tx = first(id);
        edit(&mut tx);
        let chain = Chain::from_id(id).unwrap();
        assert!(w.sign_transaction(chain, &tx, 0, 0).is_err(), "{id} accepted {tx}");
    };
    let set = |k: &'static str, v: Value| move |t: &mut Value| t[k] = v.clone();
    for id in ["sol", "near", "apt", "xlm", "xrp", "trx", "sui", "ton"] {
        reject(id, &set("unexpected", true.into()));
        reject(id, &|t| t["to"] = "not-an-address-at-all!".into());
    }
    for (id, k) in [
        ("sol", "lamports"),
        ("near", "amount"),
        ("apt", "amount"),
        ("xlm", "amount"),
        ("xrp", "amount"),
        ("trx", "amount"),
        ("sui", "amount"),
        ("ton", "amount"),
    ] {
        reject(id, &set(k, "0".into()));
        reject(id, &set(k, "-1".into()));
    }
    reject("sol", &set("to", "11111111111111111111111111111111".into()));
    reject("sol", &set("recentBlockhash", "abc".into()));
    reject("near", &set("nonce", "0".into()));
    reject("near", &set("to", "Cicada.near".into()));
    reject("apt", &set("chainId", 256.into()));
    reject("apt", &set("to", "0x01".into()));
    reject("xlm", &set("fee", "99".into()));
    reject("xlm", &set("memo", "x".repeat(29).into()));
    reject("xlm", &|t| {
        t["memo"] = "a".into();
        t["memoId"] = "1".into();
    });
    reject("xlm", &|t| {
        t["createAccount"] = true.into();
        t["amount"] = "9999999".into();
    });
    reject("xlm", &set("sequence", "9223372036854775807".into()));
    reject("xrp", &set("amount", "100000000000000001".into()));
    reject("xrp", &set("to", w.address(Chain::Xrp, 0, 0).unwrap().into()));
    reject("xrp", &set("sequence", "4294967296".into()));
    let issuer = "rvYAfWj5gh67oV6fW32ZzP3Aw4Eubs59B";
    let usd = |v: &str| serde_json::json!({ "currency": "USD", "issuer": issuer, "value": v });
    reject("xrp", &|t| t["amount"] = usd("0"));
    reject("xrp", &|t| t["amount"] = usd("-1"));
    reject("xrp", &|t| t["amount"] = usd("1.00000000000000001"));
    reject("xrp", &|t| t["amount"] = serde_json::json!({ "currency": "XRP", "issuer": issuer, "value": "1" }));
    reject("xrp", &|t| {
        t["amount"] =
            serde_json::json!({ "currency": "USD", "issuer": w.address(Chain::Xrp, 0, 0).unwrap(), "value": "1" })
    });
    reject("xrp", &|t| {
        t["amount"] = serde_json::json!({ "currency": "USD", "issuer": issuer, "value": "1", "extra": 1 })
    });
    reject("xrp", &|t| {
        t["to"] = "XVMFQQBMhdouRqhPMuawgBMN1AVFToDJjGL3vhmPNrNxcgS".into();
        t["destinationTag"] = 1.into();
    });
    reject("xrp", &set("to", "TVHLFWLKvbMv1LFzd6FA2Bf9MPpcy41LgSHbDjzuFYWrX2S".into()));
    reject("xrp", &set("type", "OfferCreate".into()));
    reject("xrp", &|t| {
        t["type"] = "TrustSet".into();
        t["limit"] = usd("1");
    });
    reject("trx", &set("expiration", 1767225600000u64.into()));
    reject("trx", &set("expiration", 1767312000001u64.into()));
    reject("trx", &set("feeLimit", 1.into()));
    reject("trx", &set("to", w.address(Chain::Tron, 0, 0).unwrap().into()));
    reject("trx", &set("refBlockBytes", "a1".into()));
    reject("sui", &set("gasPayment", serde_json::json!([])));
    reject("sui", &|t| {
        let coin = t["gasPayment"][0].clone();
        t["gasPayment"] = serde_json::json!([coin.clone(), coin]);
    });
    reject("sui", &set("to", "0x5c".into()));
    reject("ton", &set("to", "kQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-fTX".into()));
    reject("ton", &set("amount", "1329227995784915872903807060280344576".into()));
    reject("ton", &set("comment", "x".repeat(1025).into()));
    reject("ton", &set("validUntil", "0".into()));

    let spl = cases.as_array().unwrap().iter().find(|c| c["tx"]["mint"].is_string()).unwrap()["tx"].clone();
    let reject_spl = |edit: &dyn Fn(&mut Value)| {
        let mut tx = spl.clone();
        edit(&mut tx);
        assert!(w.sign_transaction(Chain::Solana, &tx, 0, 0).is_err(), "spl accepted {tx}");
    };
    reject_spl(&set("amount", "0".into()));
    reject_spl(&set("amount", "18446744073709551616".into()));
    reject_spl(&set("decimals", 256.into()));
    reject_spl(&|t| t.as_object_mut().unwrap().retain(|k, _| k != "decimals"));
    reject_spl(&set("lamports", "1".into()));
    reject_spl(&set("mint", "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA".into()));
    reject_spl(&set("to", "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL".into()));
    reject_spl(&set("to", w.address(Chain::Solana, 0, 0).unwrap().into()));
    reject_spl(&set("tokenProgram", "11111111111111111111111111111111".into()));
    reject_spl(&set("createAccount", "yes".into()));

    let jetton = cases.as_array().unwrap().iter().find(|c| c["tx"]["jettonWallet"].is_string()).unwrap()["tx"].clone();
    let own = w.address(Chain::Ton, 0, 0).unwrap();
    let reject_jetton = |edit: &dyn Fn(&mut Value)| {
        let mut tx = jetton.clone();
        edit(&mut tx);
        assert!(w.sign_transaction(Chain::Ton, &tx, 0, 0).is_err(), "jetton accepted {tx}");
    };
    reject_jetton(&set("amount", "0".into()));
    reject_jetton(&set("tonAmount", "0".into()));
    reject_jetton(&set("forwardTonAmount", "50000000".into()));
    reject_jetton(&set("comment", "hi".into()));
    reject_jetton(&set("bounce", false.into()));
    reject_jetton(&set("to", own.clone().into()));
    reject_jetton(&set("jettonWallet", own.into()));
    reject_jetton(&|t| t["to"] = t["jettonWallet"].clone());
    reject_jetton(&set("queryId", "18446744073709551616".into()));
    reject_jetton(&set("amount", "1329227995784915872903807060280344576".into()));
}

#[test]
fn every_chain_signs_and_ids_are_deterministic() {
    let w = Wallet::restore(ABANDON, "").unwrap();
    let account = fixture("account.json");
    let utxo = fixture("utxo.json");
    let evm = fixture("evm.json");
    let mut covered = std::collections::BTreeSet::new();
    let all = account.as_array().unwrap().iter().chain(utxo.as_array().unwrap());
    for case in all.chain(std::iter::once(&serde_json::json!({ "chain": "eth", "tx": evm["transactions"][0]["tx"] }))) {
        let chain = Chain::from_id(case["chain"].as_str().unwrap()).unwrap();
        let (a, i) = (case["account"].as_u64().unwrap_or(0) as u32, case["index"].as_u64().unwrap_or(0) as u32);
        let one = w.sign_transaction(chain, &case["tx"], a, i).unwrap();
        assert_eq!(one, w.sign_transaction(chain, &case["tx"], a, i).unwrap());
        assert!(!one.id.is_empty());
        covered.insert(chain);
    }
    assert_eq!(covered.len(), Chain::ALL.len());
}
