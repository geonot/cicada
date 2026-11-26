use bip32::{DerivationPath, XPrv};
use hmac::{Hmac, Mac};
use k256::ecdsa::SigningKey;
use k256::elliptic_curve::sec1::ToEncodedPoint;
use sha2::Sha512;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{Error, Result};
use crate::seed::Seed;
use crate::{Chain, Curve};

const HARDENED: u32 = 0x8000_0000;

pub enum Key {
    Secp(SecpKey),
    Ed(EdKey),
}

pub fn derive(seed: &Seed, chain: Chain, account: u32, index: u32) -> Result<Key> {
    let path = chain.path(account, index);
    Ok(match chain.curve() {
        Curve::Secp256k1 => Key::Secp(derive_secp(seed, &path)?),
        Curve::Ed25519 => Key::Ed(derive_ed(seed, &path)?),
    })
}

pub struct SecpKey(SigningKey);

impl SecpKey {
    pub fn from_bytes(secret: &[u8]) -> Result<Self> {
        SigningKey::from_slice(secret).map(SecpKey).map_err(|_| Error::InvalidPrivateKey)
    }

    pub fn signing_key(&self) -> &SigningKey {
        &self.0
    }

    pub fn public_compressed(&self) -> [u8; 33] {
        self.public(true)
    }

    pub fn public_uncompressed(&self) -> [u8; 65] {
        self.public(false)
    }

    fn public<const N: usize>(&self, compress: bool) -> [u8; N] {
        let point = self.0.verifying_key().as_affine().to_encoded_point(compress);
        point.as_bytes().try_into().expect("sec1 length is fixed by compression")
    }
}

impl std::fmt::Debug for SecpKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecpKey(<redacted>)")
    }
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct EdKey {
    pub secret: [u8; 32],
    pub chain_code: [u8; 32],
}

impl EdKey {
    pub fn public(&self) -> [u8; 32] {
        ed25519_dalek::SigningKey::from_bytes(&self.secret).verifying_key().to_bytes()
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        use ed25519_dalek::Signer;
        ed25519_dalek::SigningKey::from_bytes(&self.secret).sign(message).to_bytes()
    }
}

impl std::fmt::Debug for EdKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EdKey(<redacted>)")
    }
}

pub fn derive_secp(seed: &Seed, path: &str) -> Result<SecpKey> {
    let parsed: DerivationPath = path.parse().map_err(|e| Error::DerivationPath(format!("{path}: {e}")))?;
    XPrv::derive_from_path(seed.as_bytes(), &parsed)
        .map(|x| SecpKey(x.private_key().clone()))
        .map_err(|e| Error::DerivationPath(format!("{path}: {e}")))
}

pub fn derive_ed(seed: &Seed, path: &str) -> Result<EdKey> {
    let mut key = EdKey { secret: [0; 32], chain_code: [0; 32] };
    slip10(&mut key, b"ed25519 seed", &[seed.as_bytes()]);
    for index in hardened_indices(path)? {
        let parent = Zeroizing::new((key.secret, key.chain_code));
        slip10(&mut key, &parent.1, &[&[0], &parent.0, &index.to_be_bytes()]);
    }
    Ok(key)
}

fn slip10(key: &mut EdKey, mac_key: &[u8], data: &[&[u8]]) {
    let mut mac = Hmac::<Sha512>::new_from_slice(mac_key).expect("hmac accepts any key length");
    data.iter().for_each(|d| mac.update(d));
    let out = Zeroizing::new(<[u8; 64]>::from(mac.finalize().into_bytes()));
    key.secret.copy_from_slice(&out[..32]);
    key.chain_code.copy_from_slice(&out[32..]);
}

fn hardened_indices(path: &str) -> Result<Vec<u32>> {
    let bad = |why: &str| Error::DerivationPath(format!("{why}: {path}"));
    let mut parts = path.split('/');
    if parts.next() != Some("m") {
        return Err(bad("must start with m"));
    }
    parts
        .map(|seg| {
            let digits = seg
                .strip_suffix('\'')
                .or_else(|| seg.strip_suffix('h'))
                .ok_or_else(|| bad("SLIP-0010 ed25519 requires hardened segments"))?;
            match digits.parse::<u32>() {
                Ok(n) if n < HARDENED && n.to_string() == digits => Ok(n | HARDENED),
                _ => Err(bad("bad index")),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector_seed() -> Seed {
        Seed::from_raw(&hex::decode("000102030405060708090a0b0c0d0e0f").unwrap())
    }

    #[test]
    fn rejects_malformed_ed_paths() {
        for p in ["m/44'/501'/0'/0", "44'/501'", "m//0'", "m/2147483648'", "m/x'", "m/+1'", "m/01'"] {
            assert!(derive_ed(&vector_seed(), p).is_err(), "{p}");
        }
    }

    #[test]
    fn accepts_h_notation() {
        assert_eq!(
            derive_ed(&vector_seed(), "m/0h/1h").unwrap().secret,
            derive_ed(&vector_seed(), "m/0'/1'").unwrap().secret
        );
    }
}
