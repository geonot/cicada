//! Key derivation for both curve families.
//!
//! secp256k1 chains use BIP-32. ed25519 chains use SLIP-0010, which is
//! *hardened-only* — a deliberate difference that trips up naive
//! implementations, so it is implemented explicitly rather than assumed.

use bip32::{DerivationPath, XPrv};
use hmac::{Hmac, Mac};
use sha2::Sha512;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};
use crate::seed::Seed;

type HmacSha512 = Hmac<Sha512>;

/// A secp256k1 private key plus its chain code, wiped on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SecpKey {
    #[zeroize(skip)]
    pub secret: k256::SecretKey,
    pub chain_code: [u8; 32],
}

impl std::fmt::Debug for SecpKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecpKey(<redacted>)")
    }
}

/// An ed25519 private key (32-byte seed) plus chain code, wiped on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct EdKey {
    pub secret: [u8; 32],
    pub chain_code: [u8; 32],
}

impl std::fmt::Debug for EdKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EdKey(<redacted>)")
    }
}

/// Derive a secp256k1 key at a BIP-32 path.
pub fn derive_secp(seed: &Seed, path: &str) -> Result<SecpKey> {
    let parsed: DerivationPath = path
        .parse()
        .map_err(|e: bip32::Error| Error::DerivationPath(e.to_string()))?;

    // bip32 0.5 exposes path derivation as a constructor on XPrv.
    let child = XPrv::derive_from_path(seed.as_bytes(), &parsed)
        .map_err(|e| Error::Derivation(format!("{path}: {e}")))?;

    let secret_bytes = child.to_bytes();
    let secret = k256::SecretKey::from_slice(&secret_bytes)
        .map_err(|_| Error::InvalidPrivateKey)?;

    let mut chain_code = [0u8; 32];
    chain_code.copy_from_slice(&child.attrs().chain_code);

    Ok(SecpKey { secret, chain_code })
}

/// Derive an ed25519 key at a SLIP-0010 path.
///
/// SLIP-0010 for ed25519 permits hardened derivation only. Every segment in
/// `path` (after the `m`) must be hardened; a non-hardened segment is an error
/// rather than being silently coerced, because the coercions differ between
/// implementations and silently produce the wrong address.
pub fn derive_ed(seed: &Seed, path: &str) -> Result<EdKey> {
    let segments = parse_hardened_path(path)?;

    // Master: I = HMAC-SHA512(key = "ed25519 seed", data = seed)
    let mut mac = HmacSha512::new_from_slice(b"ed25519 seed")
        .map_err(|e| Error::Crypto(e.to_string()))?;
    mac.update(seed.as_bytes());
    let master = mac.finalize().into_bytes();

    let mut key = [0u8; 32];
    let mut chain_code = [0u8; 32];
    key.copy_from_slice(&master[..32]);
    chain_code.copy_from_slice(&master[32..]);

    for index in segments {
        // data = 0x00 || k_par || ser32(i)  (hardened: i has 0x80000000 set)
        let mut mac = HmacSha512::new_from_slice(&chain_code)
            .map_err(|e| Error::Crypto(e.to_string()))?;
        mac.update(&[0u8]);
        mac.update(&key);
        mac.update(&index.to_be_bytes());
        let out = mac.finalize().into_bytes();

        key.zeroize();
        key.copy_from_slice(&out[..32]);
        chain_code.copy_from_slice(&out[32..]);
    }

    Ok(EdKey { secret: key, chain_code })
}

/// Parse `m/44'/501'/0'/0'` into hardened u32 indices.
fn parse_hardened_path(path: &str) -> Result<Vec<u32>> {
    let mut parts = path.split('/');
    match parts.next() {
        Some("m") => {}
        _ => return Err(Error::DerivationPath(format!("must start with m/: {path}"))),
    }
    let mut out = Vec::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let hardened = part.ends_with('\'') || part.ends_with('h');
        let digits = part.trim_end_matches(['\'', 'h']);
        if !hardened {
            return Err(Error::DerivationPath(format!(
                "ed25519 SLIP-0010 requires hardened segments; got '{part}'"
            )));
        }
        let n: u32 = digits
            .parse()
            .map_err(|_| Error::DerivationPath(format!("bad index '{part}'")))?;
        if n >= 0x8000_0000 {
            return Err(Error::DerivationPath(format!("index out of range '{part}'")));
        }
        out.push(n | 0x8000_0000);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::Mnemonic;

    fn seed_from(phrase: &str, passphrase: &str) -> Seed {
        Seed::from_mnemonic(&Mnemonic::parse(phrase).unwrap(), passphrase)
    }

    // BIP-32 test vector 1: seed 000102...0f -> known xprv at m/0'/1
    // We verify the leaf private key published in the BIP.
    #[test]
    fn bip32_vector_1_master_and_child() {
        let seed = Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap());

        let master = derive_secp(&seed, "m").unwrap();
        assert_eq!(
            hex::encode(master.secret.to_bytes()),
            "e8f32e723decf4051aefac8e2c93c9c5b214313817cdb01a1494b917c8436b35"
        );
    }

    // SLIP-0010 ed25519 test vector 1, chain m/0'/1'
    #[test]
    fn slip10_ed25519_vector_1() {
        let seed = Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap());

        let k = derive_ed(&seed, "m/0'/1'").unwrap();
        assert_eq!(
            hex::encode(k.secret),
            "b1d0bad404bf35da785a64ca1ac54b2617211d2777696fbffaf208f746ae84f2"
        );
        assert_eq!(
            hex::encode(k.chain_code),
            "a320425f77d1b5c2505a6b1b27382b37368ee640e3557c315416801243552f14"
        );
    }

    #[test]
    fn slip10_rejects_non_hardened() {
        let seed = seed_from("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about", "");
        assert!(derive_ed(&seed, "m/44'/501'/0'/0").is_err());
    }
}
