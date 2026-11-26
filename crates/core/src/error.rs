pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid mnemonic: {0}")]
    Mnemonic(String),
    #[error("invalid derivation path: {0}")]
    DerivationPath(String),
    #[error("invalid private key")]
    InvalidPrivateKey,
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("vault is corrupt or truncated")]
    VaultCorrupt,
    #[error("unsupported vault format version {0}")]
    VaultVersion(u16),
    #[error("incorrect passphrase")]
    BadPassphrase,
    #[error("swap rejected: {0}")]
    Rejected(String),
    #[error("cryptographic failure: {0}")]
    Crypto(String),
}

pub(crate) fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Invalid(what.to_string())
}
