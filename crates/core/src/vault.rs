use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::{invalid, Error, Result};

const MAGIC: &[u8; 8] = b"CICADA01";
const VERSION: u16 = 2;
const VERSION_KEY: u16 = 3;
const SALT: std::ops::Range<usize> = 22..38;
const NONCE: std::ops::Range<usize> = 38..62;
const HEADER: usize = NONCE.end;
const KEY_SALT: std::ops::Range<usize> = 10..26;
const KEY_NONCE: std::ops::Range<usize> = 26..50;
const KEY_HEADER: usize = KEY_NONCE.end;
const KEY_INFO: &[u8] = b"cicada-vault-v3-prf";
const TAG: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl KdfParams {
    pub const OWASP: KdfParams = KdfParams { m_cost: 47_104, t_cost: 1, p_cost: 1 };
    pub const MOBILE: KdfParams = KdfParams { m_cost: 19_456, t_cost: 2, p_cost: 1 };

    pub fn from_profile(name: &str) -> Result<Self> {
        match name {
            "owasp" => Ok(Self::OWASP),
            "mobile" => Ok(Self::MOBILE),
            _ => Err(invalid(format!("unknown kdf profile {name:?} (expected \"owasp\" or \"mobile\")"))),
        }
    }

    pub fn profile(self) -> Option<&'static str> {
        match self {
            Self::OWASP => Some("owasp"),
            Self::MOBILE => Some("mobile"),
            _ => None,
        }
    }

    pub fn needs_rekey(self, target: KdfParams) -> bool {
        let work = |p: KdfParams| u64::from(p.m_cost) * u64::from(p.t_cost);
        self.m_cost < target.m_cost || work(self) < work(target) || self.p_cost < target.p_cost
    }

    fn bounded(self) -> bool {
        self.m_cost <= 1 << 18 && self.t_cost <= 16 && self.p_cost <= 8
    }
}

pub fn seal(secret: &[u8], passphrase: &str, params: KdfParams) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(HEADER + secret.len() + TAG);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    for v in [params.m_cost, params.t_cost, params.p_cost] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.resize(HEADER, 0);
    rand::thread_rng().fill_bytes(&mut out[SALT.start..]);
    let ct = cipher(passphrase, &out, params)?
        .encrypt(XNonce::from_slice(&out[NONCE]), Payload { msg: secret, aad: &out })
        .map_err(|_| Error::Crypto("seal failed".into()))?;
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn inspect(blob: &[u8]) -> Result<KdfParams> {
    if blob.len() < 10 || &blob[..8] != MAGIC {
        return Err(Error::VaultCorrupt);
    }
    let version = u16::from_le_bytes([blob[8], blob[9]]);
    if version != VERSION {
        return Err(Error::VaultVersion(version));
    }
    if blob.len() < HEADER + TAG {
        return Err(Error::VaultCorrupt);
    }
    let word = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap());
    let params = KdfParams { m_cost: word(10), t_cost: word(14), p_cost: word(18) };
    if !params.bounded() {
        return Err(Error::VaultCorrupt);
    }
    Ok(params)
}

pub fn open(blob: &[u8], passphrase: &str) -> Result<(Zeroizing<Vec<u8>>, KdfParams)> {
    let params = inspect(blob)?;
    let (header, ct) = blob.split_at(HEADER);
    let pt = cipher(passphrase, header, params)?
        .decrypt(XNonce::from_slice(&header[NONCE]), Payload { msg: ct, aad: header })
        .map_err(|_| Error::BadPassphrase)?;
    Ok((Zeroizing::new(pt), params))
}

fn check_key(key: &[u8]) -> Result<()> {
    if key.len() != 32 || key.iter().all(|&b| b == 0) {
        return Err(invalid("vault key must be 32 non-zero bytes"));
    }
    Ok(())
}

fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut extract = <Hmac<Sha256> as Mac>::new_from_slice(salt).expect("hmac accepts any key length");
    extract.update(ikm);
    let prk: Zeroizing<[u8; 32]> = Zeroizing::new(extract.finalize().into_bytes().into());
    let mut expand = <Hmac<Sha256> as Mac>::new_from_slice(prk.as_ref()).expect("hmac accepts any key length");
    expand.update(info);
    expand.update(&[1u8]);
    let okm: [u8; 32] = expand.finalize().into_bytes().into();
    Zeroizing::new(okm)
}

pub fn seal_with_key(secret: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    check_key(key)?;
    let mut out = Vec::with_capacity(KEY_HEADER + secret.len() + TAG);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION_KEY.to_le_bytes());
    out.resize(KEY_HEADER, 0);
    rand::thread_rng().fill_bytes(&mut out[KEY_SALT.start..]);
    let aead_key = hkdf_sha256(key, &out[KEY_SALT], KEY_INFO);
    let ct = XChaCha20Poly1305::new(aead_key.as_ref().into())
        .encrypt(XNonce::from_slice(&out[KEY_NONCE]), Payload { msg: secret, aad: &out })
        .map_err(|_| Error::Crypto("seal failed".into()))?;
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn open_with_key(blob: &[u8], key: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    check_key(key)?;
    if blob.len() < 10 || &blob[..8] != MAGIC {
        return Err(Error::VaultCorrupt);
    }
    let version = u16::from_le_bytes([blob[8], blob[9]]);
    if version != VERSION_KEY {
        return Err(Error::VaultVersion(version));
    }
    if blob.len() < KEY_HEADER + TAG {
        return Err(Error::VaultCorrupt);
    }
    let (header, ct) = blob.split_at(KEY_HEADER);
    let aead_key = hkdf_sha256(key, &header[KEY_SALT], KEY_INFO);
    let pt = XChaCha20Poly1305::new(aead_key.as_ref().into())
        .decrypt(XNonce::from_slice(&header[KEY_NONCE]), Payload { msg: ct, aad: header })
        .map_err(|_| Error::BadPassphrase)?;
    Ok(Zeroizing::new(pt))
}

fn cipher(passphrase: &str, header: &[u8], p: KdfParams) -> Result<XChaCha20Poly1305> {
    let params = Params::new(p.m_cost, p.t_cost, p.p_cost, Some(32))
        .map_err(|e| Error::Crypto(format!("argon2 params: {e}")))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), &header[SALT], key.as_mut())
        .map_err(|e| Error::Crypto(format!("argon2: {e}")))?;
    Ok(XChaCha20Poly1305::new(key.as_ref().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: KdfParams = KdfParams { m_cost: 8, t_cost: 1, p_cost: 1 };

    #[test]
    fn roundtrip_returns_secret_and_params() {
        let blob = seal(b"secret", "pw", FAST).unwrap();
        let (out, params) = open(&blob, "pw").unwrap();
        assert_eq!((out.as_slice(), params), (&b"secret"[..], FAST));
    }

    #[test]
    fn wrong_passphrase_is_rejected() {
        let blob = seal(b"secret", "right", FAST).unwrap();
        assert!(matches!(open(&blob, "wrong"), Err(Error::BadPassphrase)));
    }

    #[test]
    fn every_byte_is_authenticated() {
        let blob = seal(b"secret", "pw", FAST).unwrap();
        for i in 0..blob.len() {
            let mut t = blob.clone();
            t[i] ^= 1;
            assert!(open(&t, "pw").is_err(), "byte {i} is malleable");
        }
    }

    #[test]
    fn hostile_kdf_params_are_refused_before_allocating() {
        let mut blob = seal(b"secret", "pw", FAST).unwrap();
        blob[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(open(&blob, "pw"), Err(Error::VaultCorrupt)));
        for (at, v) in [(10, (1u32 << 18) + 1), (14, 17), (18, 9)] {
            let mut b = seal(b"secret", "pw", FAST).unwrap();
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
            assert!(matches!(open(&b, "pw"), Err(Error::VaultCorrupt)), "offset {at} value {v}");
        }
        assert!(KdfParams::OWASP.bounded() && KdfParams::MOBILE.bounded());
    }

    #[test]
    fn malformed_blobs() {
        assert!(matches!(open(b"short", "pw"), Err(Error::VaultCorrupt)));
        let mut blob = seal(b"x", "pw", FAST).unwrap();
        blob[8] = 1;
        assert!(matches!(open(&blob, "pw"), Err(Error::VaultVersion(1))));
    }

    #[test]
    fn profile_and_rekey_rules() {
        assert_eq!(KdfParams::from_profile("owasp").unwrap(), KdfParams::OWASP);
        assert_eq!(KdfParams::from_profile("mobile").unwrap(), KdfParams::MOBILE);
        assert!(KdfParams::from_profile("fast").is_err());
        assert_eq!(KdfParams::OWASP.profile(), Some("owasp"));
        assert_eq!(KdfParams::MOBILE.profile(), Some("mobile"));
        assert_eq!(FAST.profile(), None);

        assert!(KdfParams::MOBILE.needs_rekey(KdfParams::OWASP));
        assert!(!KdfParams::OWASP.needs_rekey(KdfParams::OWASP));
        assert!(!KdfParams::MOBILE.needs_rekey(KdfParams::MOBILE));
        assert!(!KdfParams::OWASP.needs_rekey(KdfParams::MOBILE));
        assert!(FAST.needs_rekey(KdfParams::MOBILE));
        assert!(FAST.needs_rekey(KdfParams::OWASP));
    }

    #[test]
    fn hkdf_matches_rfc5869_test_case_1() {
        let ikm = hex::decode("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b").unwrap();
        let salt = hex::decode("000102030405060708090a0b0c").unwrap();
        let info = hex::decode("f0f1f2f3f4f5f6f7f8f9").unwrap();
        let okm = hkdf_sha256(&ikm, &salt, &info);
        assert_eq!(hex::encode(*okm), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf");
    }

    #[test]
    fn key_wrapped_vault_roundtrip_tamper_and_wrong_key() {
        let key = [0x42u8; 32];
        let other = [0x43u8; 32];
        let blob = seal_with_key(b"secret", &key).unwrap();
        assert_eq!(open_with_key(&blob, &key).unwrap().as_slice(), b"secret");
        assert!(matches!(open_with_key(&blob, &other), Err(Error::BadPassphrase)));
        for i in 0..blob.len() {
            let mut t = blob.clone();
            t[i] ^= 1;
            assert!(open_with_key(&t, &key).is_err(), "byte {i} is malleable");
        }
        assert!(seal_with_key(b"x", &[0u8; 32]).is_err());
        assert!(seal_with_key(b"x", &[1u8; 31]).is_err());
        // Cross-version separation: v2 passphrase vault still opens with open(), v3 rejected by open() and vice versa
        let v2 = seal(b"legacy", "pw", FAST).unwrap();
        assert_eq!(open(&v2, "pw").unwrap().0.as_slice(), b"legacy");
        assert!(matches!(open_with_key(&v2, &key), Err(Error::VaultVersion(2))));
        assert!(matches!(open(&blob, "pw"), Err(Error::VaultVersion(3))));
    }
}
