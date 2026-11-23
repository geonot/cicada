//! Encrypted vault: the on-disk (or on-device) form of the mnemonic.
//!
//! Format (all integers little-endian):
//!
//! ```text
//! magic       8 bytes   b"CICADA01"
//! version     u16       format version (currently 1)
//! m_cost      u32       Argon2id memory in KiB
//! t_cost      u32       Argon2id iterations
//! p_cost      u32       Argon2id parallelism
//! salt        16 bytes  random, per vault
//! nonce       24 bytes  random, per seal
//! ciphertext  ..        XChaCha20-Poly1305(mnemonic_phrase || 0x00 * pad)
//! tag         16 bytes  (included in ciphertext by the AEAD)
//! ```
//!
//! Storing the KDF parameters in the header is what makes the vault
//! *upgradable*: a future build can raise the cost on the next successful
//! unlock without invalidating existing vaults. Changing the passphrase or the
//! cost re-seals with a fresh salt and nonce.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};

const MAGIC: &[u8; 8] = b"CICADA01";
const VERSION: u16 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;

/// OWASP-recommended Argon2id minimums, in KiB / iterations / lanes.
pub const OWASP_M_COST: u32 = 47_104; // 46 MiB
pub const OWASP_T_COST: u32 = 1;
pub const OWASP_P_COST: u32 = 1;

/// Constrained-device profile (mobile, low-memory).
pub const MOBILE_M_COST: u32 = 19_456; // 19 MiB
pub const MOBILE_T_COST: u32 = 2;
pub const MOBILE_P_COST: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl KdfParams {
    pub fn owasp() -> Self {
        KdfParams { m_cost: OWASP_M_COST, t_cost: OWASP_T_COST, p_cost: OWASP_P_COST }
    }
    pub fn mobile() -> Self {
        KdfParams { m_cost: MOBILE_M_COST, t_cost: MOBILE_T_COST, p_cost: MOBILE_P_COST }
    }
}

/// Derived 32-byte vault key. Wiped on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
struct VaultKey([u8; 32]);

fn derive_key(passphrase: &str, salt: &[u8], params: KdfParams) -> Result<VaultKey> {
    let p = Params::new(params.m_cost, params.t_cost, params.p_cost, Some(32))
        .map_err(|e| Error::Crypto(format!("argon2 params: {e}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, p);
    let mut out = [0u8; 32];
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|e| Error::Crypto(format!("argon2: {e}")))?;
    Ok(VaultKey(out))
}

/// Seal a secret (the mnemonic phrase) under a passphrase.
pub fn seal(secret: &[u8], passphrase: &str, params: KdfParams) -> Result<Vec<u8>> {
    let mut rng = rand::thread_rng();
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce);

    let key = derive_key(passphrase, &salt, params)?;
    let cipher = XChaCha20Poly1305::new((&key.0).into());
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce), secret)
        .map_err(|_| Error::Crypto("seal failed".into()))?;

    let mut out = Vec::with_capacity(8 + 2 + 12 + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&params.m_cost.to_le_bytes());
    out.extend_from_slice(&params.t_cost.to_le_bytes());
    out.extend_from_slice(&params.p_cost.to_le_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Open a sealed vault. Returns the secret and the KDF params it was sealed with.
pub fn open(vault: &[u8], passphrase: &str) -> Result<(ZeroizingSecret, KdfParams)> {
    if vault.len() < 8 + 2 + 12 + SALT_LEN + NONCE_LEN {
        return Err(Error::VaultCorrupt);
    }
    if &vault[..8] != MAGIC {
        return Err(Error::VaultCorrupt);
    }
    let version = u16::from_le_bytes([vault[8], vault[9]]);
    if version > VERSION {
        return Err(Error::VaultVersion(version));
    }
    let mut off = 10;
    let m_cost = u32::from_le_bytes(vault[off..off + 4].try_into().unwrap());
    off += 4;
    let t_cost = u32::from_le_bytes(vault[off..off + 4].try_into().unwrap());
    off += 4;
    let p_cost = u32::from_le_bytes(vault[off..off + 4].try_into().unwrap());
    off += 4;
    let salt = &vault[off..off + SALT_LEN];
    off += SALT_LEN;
    let nonce = &vault[off..off + NONCE_LEN];
    off += NONCE_LEN;
    let ciphertext = &vault[off..];

    let params = KdfParams { m_cost, t_cost, p_cost };
    let key = derive_key(passphrase, salt, params)?;
    let cipher = XChaCha20Poly1305::new((&key.0).into());
    let plaintext = cipher
        .decrypt(XNonce::from_slice(nonce), ciphertext)
        .map_err(|_| Error::BadPassphrase)?;

    Ok((ZeroizingSecret(plaintext), params))
}

/// Re-seal with new parameters (used to upgrade the KDF on unlock).
pub fn reseal(secret: &[u8], passphrase: &str, params: KdfParams) -> Result<Vec<u8>> {
    seal(secret, passphrase, params)
}

/// A secret byte buffer that wipes itself on drop.
pub struct ZeroizingSecret(Vec<u8>);

impl Drop for ZeroizingSecret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl ZeroizingSecret {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn as_str(&self) -> Result<&str> {
        std::str::from_utf8(&self.0).map_err(|_| Error::VaultCorrupt)
    }
}

impl std::fmt::Debug for ZeroizingSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZeroizingSecret(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use the cheap mobile profile in tests so the suite runs fast.
    #[test]
    fn roundtrip_with_correct_passphrase() {
        let secret = b"abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        let vault = seal(secret, "correct horse", KdfParams::mobile()).unwrap();
        let (out, params) = open(&vault, "correct horse").unwrap();
        assert_eq!(out.as_bytes(), secret);
        assert_eq!(params.m_cost, MOBILE_M_COST);
    }

    #[test]
    fn wrong_passphrase_is_rejected() {
        let vault = seal(b"secret", "right", KdfParams::mobile()).unwrap();
        assert!(matches!(open(&vault, "wrong"), Err(Error::BadPassphrase)));
    }

    #[test]
    fn tampering_is_detected() {
        let mut vault = seal(b"secret", "pw", KdfParams::mobile()).unwrap();
        let last = vault.len() - 1;
        vault[last] ^= 0xff;
        assert!(open(&vault, "pw").is_err());
    }

    #[test]
    fn params_survive_roundtrip_for_upgrade_path() {
        let vault = seal(b"x", "pw", KdfParams::owasp()).unwrap();
        let (_, params) = open(&vault, "pw").unwrap();
        assert_eq!(params.m_cost, OWASP_M_COST);
        // an upgrade re-seals at the same or higher cost
        let upgraded = reseal(b"x", "pw", KdfParams::owasp()).unwrap();
        assert!(open(&upgraded, "pw").is_ok());
    }

    #[test]
    fn truncated_vault_is_corrupt() {
        assert!(matches!(open(b"short", "pw"), Err(Error::VaultCorrupt)));
    }
}
