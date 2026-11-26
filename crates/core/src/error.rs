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

impl Error {
    pub const CODES: [&'static str; 10] = [
        "mnemonic",
        "derivation_path",
        "invalid_private_key",
        "invalid_address",
        "invalid_input",
        "vault_corrupt",
        "vault_version",
        "bad_passphrase",
        "rejected",
        "crypto",
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Error::Mnemonic(_) => "mnemonic",
            Error::DerivationPath(_) => "derivation_path",
            Error::InvalidPrivateKey => "invalid_private_key",
            Error::InvalidAddress(_) => "invalid_address",
            Error::Invalid(_) => "invalid_input",
            Error::VaultCorrupt => "vault_corrupt",
            Error::VaultVersion(_) => "vault_version",
            Error::BadPassphrase => "bad_passphrase",
            Error::Rejected(_) => "rejected",
            Error::Crypto(_) => "crypto",
        }
    }
}

pub(crate) fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Invalid(what.to_string())
}
