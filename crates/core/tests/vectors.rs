//! Integration tests against published / independently-computed vectors.
//!
//! Every expected value here was obtained from a source outside this crate:
//! the BIP-39 reference vectors file, the BIP-32 and BIP-84 specifications, the
//! SLIP-0010 spec, or an independent Python implementation. If these pass, the
//! core derives the same keys every other wallet derives from the same seed.

use cicada_core::address;
use cicada_core::derivation::{derive_ed, derive_secp};
use cicada_core::seed::{Mnemonic, Seed};

const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn seed_of(phrase: &str, passphrase: &str) -> Seed {
    Seed::from_mnemonic(&Mnemonic::parse(phrase).unwrap(), passphrase)
}

// ---------------------------------------------------------------- BIP-39 ----

#[test]
fn bip39_all_official_english_vectors() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/bip39.json"
    ))
    .expect("vector file");
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let vectors = parsed["english"].as_array().expect("english array");
    assert!(
        vectors.len() >= 24,
        "expected the full english vector set, got {}",
        vectors.len()
    );

    for v in vectors {
        let entropy_hex = v[0].as_str().unwrap();
        let phrase = v[1].as_str().unwrap();
        let expected_seed = v[2].as_str().unwrap();

        // parse the phrase and check it round-trips
        let m = Mnemonic::parse(phrase).unwrap();

        // entropy -> phrase must match (checks wordlist + checksum)
        let entropy = hex::decode(entropy_hex).unwrap();
        let rebuilt = bip39::Mnemonic::from_entropy(&entropy).unwrap();
        assert_eq!(rebuilt.to_string(), phrase, "entropy->phrase mismatch");

        // seed derivation — the Trezor reference vectors use the BIP-39
        // passphrase "TREZOR", NOT the empty passphrase.
        let seed = Seed::from_mnemonic(&m, "TREZOR");
        assert_eq!(
            hex::encode(seed.as_bytes()),
            expected_seed,
            "seed mismatch for {phrase}"
        );
    }
}

#[test]
fn bip39_empty_passphrase_known_seed() {
    // The standard mnemonic with no passphrase has a well-known seed; this
    // guards the "" path that the TREZOR vectors above do not exercise.
    let seed = seed_of(ABANDON, "");
    assert_eq!(
        hex::encode(seed.as_bytes()),
        "5eb00bbddcf069084889a8ab9155568165f5c453ccb85e70811aaed6f6da5fc1\
         9a5ac40b389cd370d086206dec8aa6c43daea6690f20ad3d8d48b2d2ce9e38e4"
            .replace(char::is_whitespace, "")
    );
}

#[test]
fn bip39_rejects_bad_checksum() {
    // last word wrong -> checksum failure
    let bad = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon";
    assert!(Mnemonic::parse(bad).is_err());
}

#[test]
fn bip39_passphrase_changes_seed() {
    let a = seed_of(ABANDON, "");
    let b = seed_of(ABANDON, "TREZOR");
    assert_ne!(a.as_bytes(), b.as_bytes());
}

// ---------------------------------------------------------------- BIP-32 ----

#[test]
fn bip32_vector1_master_key() {
    let seed = Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap());

    let k = derive_secp(&seed, "m").unwrap();
    // BIP-32 test vector 1, chain m
    assert_eq!(
        hex::encode(k.secret.to_bytes()),
        "e8f32e723decf4051aefac8e2c93c9c5b214313817cdb01a1494b917c8436b35"
    );
}

#[test]
fn bip32_vector1_child_0h() {
    let seed = Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap());

    // BIP-32 test vector 1, chain m/0'
    let k = derive_secp(&seed, "m/0'").unwrap();
    assert_eq!(
        hex::encode(k.secret.to_bytes()),
        "edb2e14f9ee77d26dd93b4ecede8d16ed408ce149b6cd80b0715a2d911a0afea"
    );
}

// ------------------------------------------------------------- SLIP-0010 ----

#[test]
fn slip10_ed25519_vector1() {
    let seed = Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap());

    let m = derive_ed(&seed, "m").unwrap();
    assert_eq!(
        hex::encode(m.secret),
        "2b4be7f19ee27bbf30c667b642d5f4aa69fd169872f8fc3059c08ebae2eb19e7"
    );
    assert_eq!(
        hex::encode(m.chain_code),
        "90046a93de5380a72b5e45010748567d5ea02bbf6522f979e05c0d8d8ca9fffb"
    );

    let child = derive_ed(&seed, "m/0'").unwrap();
    assert_eq!(
        hex::encode(child.secret),
        "68e0fe46dfb67e368c75379acec591dad19df3cde26e63b93a8e704f1dade7a3"
    );

    let grand = derive_ed(&seed, "m/0'/1'").unwrap();
    assert_eq!(
        hex::encode(grand.secret),
        "b1d0bad404bf35da785a64ca1ac54b2617211d2777696fbffaf208f746ae84f2"
    );
}

// ---------------------------------------------------------------- BIP-84 ----

#[test]
fn bip84_first_native_segwit_address() {
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/84'/0'/0'/0/0").unwrap();
    // BIP-84 test vector, account 0 first receiving address
    assert_eq!(
        address::segwit_v0(&k, "bc").unwrap(),
        "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"
    );

    let k1 = derive_secp(&seed, "m/84'/0'/0'/0/1").unwrap();
    assert_eq!(
        address::segwit_v0(&k1, "bc").unwrap(),
        "bc1qnjg0jd8228aq7egyzacy8cys3knf9xvrerkf9g"
    );
}

// ------------------------------------------------------------------- EVM ----

#[test]
fn ethereum_known_address() {
    // Well-known derivation: the first Ethereum address from the standard
    // BIP-39 test mnemonic. Cross-checked against an independent implementation.
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/60'/0'/0/0").unwrap();
    assert_eq!(
        address::ethereum(&k),
        "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"
    );
}

#[test]
fn ethereum_eip55_checksum_is_mixed_case() {
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/60'/0'/0/0").unwrap();
    let addr = address::ethereum(&k);
    // EIP-55: at least one upper- and one lower-case hex letter for this addr
    let letters = addr.trim_start_matches("0x");
    assert!(letters.chars().any(|c| c.is_ascii_uppercase()));
    assert!(letters.chars().any(|c| c.is_ascii_lowercase()));
}

// --------------------------------------------------------------- Bitcoin ----

#[test]
fn bitcoin_p2pkh_known_address() {
    // BIP-44 account 0 first address for the standard test mnemonic.
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/0'/0'/0/0").unwrap();
    assert_eq!(address::bitcoin_p2pkh(&k), "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA");
}

// ---------------------------------------------------------------- others ----

#[test]
fn solana_matches_slip10_derivation() {
    let seed = seed_of(ABANDON, "");
    let k = derive_ed(&seed, "m/44'/501'/0'/0'").unwrap();
    let addr = address::solana(&k);
    // base58 of a 32-byte key is 32..44 chars and contains no 0/O/I/l
    assert!((32..=44).contains(&addr.len()), "got {addr}");
    assert!(!addr.contains(['0', 'O', 'I', 'l']));
}

#[test]
fn address_encoders_are_deterministic() {
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/60'/0'/0/0").unwrap();
    assert_eq!(address::ethereum(&k), address::ethereum(&k));

    let e = derive_ed(&seed, "m/44'/501'/0'/0'").unwrap();
    assert_eq!(address::solana(&e), address::solana(&e));
}

#[test]
fn tron_and_xrp_shapes() {
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/195'/0'/0/0").unwrap();
    let tron = address::tron(&k);
    assert!(tron.starts_with('T'), "tron addr {tron}");
    assert_eq!(tron.len(), 34, "tron addr length {tron}");

    let x = derive_secp(&seed, "m/44'/144'/0'/0/0").unwrap();
    let xrp = address::xrp(&x).unwrap();
    assert!(xrp.starts_with('r'), "xrp addr {xrp}");
    assert!((25..=35).contains(&xrp.len()), "xrp length {xrp}");
}

/// Exact addresses for every remaining tier-1 chain.
///
/// The expected values were produced by an independent implementation (Python
/// `ecdsa` + explicit BIP-32), which was itself validated against the BIP-32
/// and BIP-84 vectors above before being used to generate them. Comparing two
/// independent implementations is what catches encoder bugs that shape-only
/// assertions ("starts with T") cannot: a wrong version byte or a truncated
/// checksum still "looks like" an address.
#[test]
fn tier1_known_addresses_standard_mnemonic() {
    let seed = seed_of(ABANDON, "");

    let cases: &[(&str, &str, &str)] = &[
        // path, encoder label, expected address
        ("m/44'/195'/0'/0/0", "tron", "TUEZSdKsoDHQMeZwihtdoBiN46zxhGWYdH"),
        ("m/44'/144'/0'/0/0", "xrp", "rHsMGQEkVNJmpGWs8XUBoTBiAAbwxZN5v3"),
        ("m/44'/2'/0'/0/0", "ltc-p2pkh", "LUWPbpM43E2p7ZSh8cyTBEkvpHmr3cB8Ez"),
        ("m/84'/2'/0'/0/0", "ltc-bech32", "ltc1qjmxnz78nmc8nq77wuxh25n2es7rzm5c2rkk4wh"),
        ("m/44'/3'/0'/0/0", "doge", "DBus3bamQjgJULBJtYXpEzDWQRwF5iwxgC"),
        ("m/44'/60'/0'/0/0", "eth", "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"),
        ("m/44'/0'/0'/0/0", "btc-p2pkh", "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA"),
        ("m/84'/0'/0'/0/0", "btc-bech32", "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
    ];

    for (path, label, expected) in cases {
        let k = derive_secp(&seed, path).unwrap();
        let got = match *label {
            "tron" => address::tron(&k),
            "xrp" => address::xrp(&k).unwrap(),
            "ltc-p2pkh" => address::litecoin_p2pkh(&k),
            "ltc-bech32" => address::segwit_v0(&k, "ltc").unwrap(),
            "doge" => address::dogecoin_p2pkh(&k),
            "eth" => address::ethereum(&k),
            "btc-p2pkh" => address::bitcoin_p2pkh(&k),
            "btc-bech32" => address::segwit_v0(&k, "bc").unwrap(),
            other => panic!("unhandled encoder {other}"),
        };
        assert_eq!(&got, expected, "{label} at {path}");
    }
}

#[test]
fn bitcoin_cash_cashaddr_from_mnemonic() {
    // The encoder itself is covered by the BCH spec vectors in address.rs;
    // this checks it is wired to the right derivation and prefix.
    let seed = seed_of(ABANDON, "");
    let k = derive_secp(&seed, "m/44'/145'/0'/0/0").unwrap();
    let addr = address::bitcoin_cash(&k).unwrap();
    assert!(addr.starts_with("bitcoincash:q"), "got {addr}");
    // cashaddr payload is base32; the whole string is deterministic
    assert_eq!(addr, address::bitcoin_cash(&k).unwrap());
}

// ------------------------------------------------------------------- TON ----

/// TON v4r2 addresses at `m/44'/607'/acc'`.
///
/// These are not published constants: they were produced independently of this
/// crate by (a) a from-scratch Python SLIP-0010 implementation and (b) the
/// reference `@ton/ton` + `@ton/crypto` packages building `WalletContractV4`.
/// Both agree, which is what pins the cell layout, the fixed wallet id
/// (698983191 + workchain) and the CRC16-XModem checksum.
#[test]
fn ton_v4r2_addresses() {
    let legal = "legal winner thank year wave sausage worth useful legal winner thank yellow";

    let cases: &[(&str, u32, &str, &str, &str)] = &[
        // phrase, account, non-bounceable, bounceable, raw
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
            legal,
            0,
            "UQAT3OD7z1oIW9VfKvYxjBe5FHytgET5pnlf88Ed-bCnVflu",
            "EQAT3OD7z1oIW9VfKvYxjBe5FHytgET5pnlf88Ed-bCnVaSr",
            "0:13dce0fbcf5a085bd55f2af6318c17b9147cad8044f9a6795ff3c11df9b0a755",
        ),
    ];

    for (phrase, account, non_bounceable, bounceable, raw) in cases {
        let seed = seed_of(phrase, "");
        let path = format!("m/44'/607'/{account}'");
        let key = derive_ed(&seed, &path).unwrap();
        assert_eq!(&address::ton(&key), non_bounceable, "ton at {path}");
        assert_eq!(
            &address::ton_bounceable(&key),
            bounceable,
            "ton_bounceable at {path}"
        );
        assert_eq!(&address::ton_raw(&key), raw, "ton_raw at {path}");
    }
}

/// The v4r2 address must differ from the NEAR implicit account for the same
/// key: an earlier build aliased TON to the NEAR encoder, which derived a
/// perfectly valid-looking address on the wrong chain.
#[test]
fn ton_is_not_near() {
    let seed = seed_of(ABANDON, "");
    let key = derive_ed(&seed, "m/44'/607'/0'").unwrap();
    assert_ne!(address::ton(&key), address::near(&key));
    assert!(address::ton(&key).starts_with("UQ"), "got {}", address::ton(&key));
}
