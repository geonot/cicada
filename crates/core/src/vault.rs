use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use zeroize::Zeroizing;

use crate::error::{invalid, Error, Result};

const MAGIC: &[u8; 8] = b"CICADA01";
const VERSION: u16 = 2;
const SALT: std::ops::Range<usize> = 22..38;
const NONCE: std::ops::Range<usize> = 38..62;
const HEADER: usize = NONCE.end;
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
    if blob.len() < HEADER + TAG || &blob[..8] != MAGIC {
        return Err(Error::VaultCorrupt);
    }
    let version = u16::from_le_bytes([blob[8], blob[9]]);
    if version != VERSION {
        return Err(Error::VaultVersion(version));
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
}
