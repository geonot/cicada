use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{Error, Result};

pub struct Mnemonic(bip39::Mnemonic);

impl Mnemonic {
    pub fn generate(words: usize) -> Result<Self> {
        bip39::Mnemonic::generate(words).map(Mnemonic).map_err(|e| Error::Mnemonic(e.to_string()))
    }

    pub fn parse(phrase: &str) -> Result<Self> {
        let lower = Zeroizing::new(phrase.to_lowercase());
        bip39::Mnemonic::parse(lower.as_str()).map(Mnemonic).map_err(|e| Error::Mnemonic(e.to_string()))
    }

    pub fn phrase(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.to_string())
    }
}

impl std::fmt::Debug for Mnemonic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mnemonic(<redacted>)")
    }
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Seed(Vec<u8>);

impl Seed {
    pub fn from_mnemonic(mnemonic: &Mnemonic, passphrase: &str) -> Self {
        Seed(Zeroizing::new(mnemonic.0.to_seed(passphrase)).to_vec())
    }

    pub fn from_raw(bytes: &[u8]) -> Self {
        Seed(bytes.to_vec())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Seed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Seed(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_normalises_case_and_whitespace() {
        let a = Mnemonic::parse(
            "  ABANDON abandon abandon abandon abandon abandon\tabandon abandon abandon abandon abandon about ",
        )
        .unwrap();
        assert_eq!(
            a.phrase().as_str(),
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
        );
    }

    #[test]
    fn debug_is_redacted() {
        let m = Mnemonic::generate(12).unwrap();
        assert_eq!(format!("{m:?}"), "Mnemonic(<redacted>)");
        assert_eq!(format!("{:?}", Seed::from_mnemonic(&m, "")), "Seed(<redacted>)");
    }
}
