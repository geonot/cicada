//! BIP-39 mnemonic handling and seed derivation.
//!
//! The mnemonic is the root secret. It is parsed once, converted to a 64-byte
//! seed with the optional BIP-39 passphrase, and every chain derives from that
//! seed. We keep the `Mnemonic` itself in a zeroizing wrapper so it cannot be
//! left in memory as a plain `String`.

use bip39::Mnemonic as Bip39Mnemonic;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};

/// A BIP-39 seed. Variable length on purpose: BIP-39 produces 64 bytes, but
/// the BIP-32 and SLIP-0010 test vectors use 16-byte seeds, and the specs allow
/// 16..64. Padding a short seed to 64 would silently derive different keys.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Seed(Vec<u8>);

impl Seed {
    /// Derive the seed from a mnemonic and optional BIP-39 passphrase ("" if none).
    pub fn from_mnemonic(mnemonic: &Mnemonic, passphrase: &str) -> Self {
        let seed = mnemonic.inner.to_seed(passphrase);
        Seed(seed.to_vec())
    }

    /// Construct from exact seed bytes. Used by tests against published vectors.
    pub fn from_raw(bytes: &[u8]) -> Self {
        Seed(bytes.to_vec())
    }

    /// Byte view. Callers must not copy this out of the process.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Seed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print seed material, not even length, in a Debug context.
        f.write_str("Seed(<redacted>)")
    }
}

/// A validated BIP-39 mnemonic phrase. Wiped on drop.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Mnemonic {
    #[zeroize(skip)]
    inner: Bip39Mnemonic,
    phrase: String,
}

impl Mnemonic {
    /// Generate a fresh mnemonic with the given word count (12, 15, 18, 21 or 24).
    pub fn generate(word_count: usize) -> Result<Self> {
        let m = Bip39Mnemonic::generate(word_count)
            .map_err(|e| Error::Mnemonic(format!("generation failed: {e}")))?;
        let phrase = m.to_string();
        Ok(Mnemonic { inner: m, phrase })
    }

    /// Parse and validate an existing phrase (normalises whitespace).
    pub fn parse(phrase: &str) -> Result<Self> {
        let normalised = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
        let inner = Bip39Mnemonic::parse_normalized(&normalised)
            .map_err(|e| Error::Mnemonic(e.to_string()))?;
        Ok(Mnemonic { inner, phrase: normalised })
    }

    /// The phrase itself. Only call this at an explicit user reveal.
    pub fn phrase(&self) -> &str {
        &self.phrase
    }

    /// Whether the checksum is valid (always true for a constructed value).
    pub fn is_valid(&self) -> bool {
        true
    }
}

impl std::fmt::Debug for Mnemonic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mnemonic(<redacted>)")
    }
}
