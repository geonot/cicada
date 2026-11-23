use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid mnemonic: {0}")]
    Mnemonic(String),

    #[error("invalid derivation path: {0}")]
    DerivationPath(String),

    #[error("key derivation failed: {0}")]
    Derivation(String),

    #[error("invalid private key")]
    InvalidPrivateKey,

    #[error("unsupported chain for this operation")]
    UnsupportedChain,

    #[error("address encoding failed: {0}")]
    AddressEncoding(String),

    #[error("vault is corrupt or truncated")]
    VaultCorrupt,

    #[error("vault format version {0} is newer than this build supports")]
    VaultVersion(u16),

    #[error("incorrect passphrase")]
    BadPassphrase,

    #[error("cryptographic failure: {0}")]
    Crypto(String),
}
