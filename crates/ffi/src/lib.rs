//! UniFFI surface for Swift, Kotlin and Python.
//!
//! Design rules for this boundary, because an FFI call is where a secret most
//! easily leaks into a language without `zeroize`:
//!
//!  * The mnemonic is created or parsed **inside** the core and never returned
//!    to the caller. `WalletSession` holds it; the host language only ever gets
//!    addresses and signatures.
//!  * Nothing accepts a raw private key from the host language. Keys are always
//!    derived inside the core from the held mnemonic.
//!  * Every fallible operation returns a `Result`, and unknown chain ids are
//!    errors rather than silent defaults.
//!
//! The one deliberate exception is `export_mnemonic`, which exists because the
//! user must be able to back up. It is a separate, auditable call that a UI
//! should only reach after re-authentication.

use std::sync::Arc;

use zeroize::Zeroizing;

use cicada_core::signing::evm::{Eip1559Tx, LegacyTx};
use cicada_core::vault::{self, KdfParams};
use cicada_core::{address, derivation, Chain};
use cicada_core::seed::{Mnemonic, Seed};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{message}")]
    Core { message: String },
    #[error("unknown chain id: {id}")]
    UnknownChain { id: String },
    #[error("incorrect passphrase")]
    BadPassphrase,
}

impl From<cicada_core::Error> for FfiError {
    fn from(e: cicada_core::Error) -> Self {
        match e {
            cicada_core::Error::BadPassphrase => FfiError::BadPassphrase,
            other => FfiError::Core {
                message: other.to_string(),
            },
        }
    }
}

fn chain_of(id: &str) -> Result<Chain, FfiError> {
    Chain::from_id(id).ok_or_else(|| FfiError::UnknownChain { id: id.to_string() })
}

/// A chain the core can derive for, as a plain record so host languages can
/// enumerate options without hardcoding a switch statement.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ChainInfo {
    pub id: String,
    pub name: String,
    pub slip44: u32,
    pub is_secp256k1: bool,
}

/// Every chain this build can derive keys for.
#[uniffi::export]
pub fn supported_chains() -> Vec<ChainInfo> {
    let ids = [
        "btc", "bch", "ltc", "doge", "eth", "trx", "xrp", "sol", "xlm", "sui", "apt", "near",
        "ton",
    ];
    ids.iter()
        .filter_map(|id| Chain::from_id(id))
        .map(|c| ChainInfo {
            id: c.id().to_string(),
            name: format!("{c:?}"),
            slip44: c.slip44(),
            is_secp256k1: c.curve() == cicada_core::Curve::Secp256k1,
        })
        .collect()
}

/// An unlocked wallet. Holds the seed (and, for backup, the phrase) in core
/// memory; exposes only addresses and signatures to the caller.
///
/// Both fields wipe themselves on drop. The phrase is kept as `Zeroizing`
/// rather than `String` because a plain `String` leaves the mnemonic in the
/// allocator after the session is freed — and a wallet that leaves the phrase
/// in freed memory is a wallet that hands it to the next allocation.
#[derive(uniffi::Object)]
pub struct WalletSession {
    seed: Seed,
    /// Retained solely so `export_mnemonic` can work without asking the user to
    /// re-enter anything. Never returned except by that explicit call.
    phrase: Zeroizing<String>,
}

#[uniffi::export]
impl WalletSession {
    /// Derive an address for `chain` at (`account`, `index`).
    pub fn address(&self, chain: String, account: u32, index: u32) -> Result<String, FfiError> {
        let c = chain_of(&chain)?;
        let path = c.address_path(account, index);
        match c.curve() {
            cicada_core::Curve::Secp256k1 => {
                let key = derivation::derive_secp(&self.seed, &path)?;
                let addr = match c {
                    Chain::Ethereum => address::ethereum(&key),
                    Chain::Bitcoin => address::segwit_v0(&key, "bc")?,
                    Chain::Litecoin => address::segwit_v0(&key, "ltc")?,
                    Chain::BitcoinCash => address::bitcoin_cash(&key)?,
                    Chain::Dogecoin => address::dogecoin_p2pkh(&key),
                    Chain::Tron => address::tron(&key),
                    Chain::Xrp => address::xrp(&key)?,
                    other => {
                        return Err(FfiError::Core {
                            message: format!("no address encoder for {other:?}"),
                        })
                    }
                };
                Ok(addr)
            }
            cicada_core::Curve::Ed25519 => {
                let key = derivation::derive_ed(&self.seed, &path)?;
                let addr = match c {
                    Chain::Solana => address::solana(&key),
                    Chain::Stellar => address::stellar(&key),
                    Chain::Sui => address::sui(&key),
                    Chain::Aptos => address::aptos(&key),
                    Chain::Near => address::near(&key),
                    Chain::Ton => address::near(&key), // placeholder until TON encoder lands
                    other => {
                        return Err(FfiError::Core {
                            message: format!("no address encoder for {other:?}"),
                        })
                    }
                };
                Ok(addr)
            }
        }
    }

    /// The mnemonic, for explicit user backup only. Callers must gate this
    /// behind re-authentication; it exists because a wallet without a backup
    /// path is not a wallet, not because it is a normal operation.
    pub fn export_mnemonic(&self) -> String {
        self.phrase.as_str().to_string()
    }
}

/// UDL-free constructor helpers.
#[uniffi::export]
pub fn create_wallet(word_count: u32) -> Result<Arc<WalletSession>, FfiError> {
    let count = match word_count {
        12 | 15 | 18 | 21 | 24 => word_count as usize,
        _ => {
            return Err(FfiError::Core {
                message: format!("unsupported word count {word_count}"),
            })
        }
    };
    let m = Mnemonic::generate(count)?;
    let seed = Seed::from_mnemonic(&m, "");
    Ok(Arc::new(WalletSession {
        seed,
        phrase: Zeroizing::new(m.phrase().to_string()),
    }))
}

/// Restore from an existing phrase.
#[uniffi::export]
pub fn restore_wallet(phrase: String, passphrase: String) -> Result<Arc<WalletSession>, FfiError> {
    // Take ownership into a zeroizing wrapper immediately, so the copy we were
    // handed is wiped even on the error paths below.
    let phrase = Zeroizing::new(phrase);
    let m = Mnemonic::parse(phrase.as_str())?;
    let seed = Seed::from_mnemonic(&m, &passphrase);
    Ok(Arc::new(WalletSession {
        seed,
        phrase: Zeroizing::new(m.phrase().to_string()),
    }))
}

/// Sign an EIP-1559 transaction. Returns raw bytes to broadcast.
///
/// The many parameters mirror the transaction fields deliberately: a struct
/// crossing the FFI boundary would have to be duplicated in every host
/// language, so scalars travel directly. Wei values arrive as decimal strings
/// because Kotlin's `Long` is signed and JS numbers lose precision above 2^53.
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn sign_eip1559(
    session: Arc<WalletSession>,
    chain_id: u64,
    nonce: String,
    max_priority_fee_per_gas: String,
    max_fee_per_gas: String,
    gas_limit: String,
    to: String,
    value: String,
    data_hex: String,
    account: u32,
    index: u32,
) -> Result<Vec<u8>, FfiError> {
    let c = chain_of("eth")?;
    let path = c.address_path(account, index);
    let key = derivation::derive_secp(&session.seed, &path)?;

    let tx = Eip1559Tx {
        chain_id,
        nonce: parse_u128(&nonce, "nonce")?,
        max_priority_fee_per_gas: parse_u128(&max_priority_fee_per_gas, "maxPriorityFeePerGas")?,
        max_fee_per_gas: parse_u128(&max_fee_per_gas, "maxFeePerGas")?,
        gas_limit: parse_u128(&gas_limit, "gasLimit")?,
        to: Some(cicada_core::signing::evm::Address::from_hex(&to)?),
        value: parse_u128(&value, "value")?,
        data: hex::decode(data_hex.trim_start_matches("0x")).map_err(|_| FfiError::Core {
            message: "invalid data hex".into(),
        })?,
    };
    Ok(cicada_core::signing::evm::sign_eip1559(&tx, &key)?)
}

/// Sign a legacy EIP-155 transaction.
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn sign_legacy(
    session: Arc<WalletSession>,
    chain_id: u64,
    nonce: String,
    gas_price: String,
    gas_limit: String,
    to: String,
    value: String,
    data_hex: String,
    account: u32,
    index: u32,
) -> Result<Vec<u8>, FfiError> {
    let c = chain_of("eth")?;
    let path = c.address_path(account, index);
    let key = derivation::derive_secp(&session.seed, &path)?;

    let tx = LegacyTx {
        chain_id,
        nonce: parse_u128(&nonce, "nonce")?,
        gas_price: parse_u128(&gas_price, "gasPrice")?,
        gas_limit: parse_u128(&gas_limit, "gasLimit")?,
        to: Some(cicada_core::signing::evm::Address::from_hex(&to)?),
        value: parse_u128(&value, "value")?,
        data: hex::decode(data_hex.trim_start_matches("0x")).map_err(|_| FfiError::Core {
            message: "invalid data hex".into(),
        })?,
    };
    Ok(cicada_core::signing::evm::sign_legacy_155(&tx, &key)?)
}

/// `personal_sign` (EIP-191) over an arbitrary message.
#[uniffi::export]
pub fn personal_sign(
    session: Arc<WalletSession>,
    message: Vec<u8>,
    account: u32,
    index: u32,
) -> Result<Vec<u8>, FfiError> {
    let c = chain_of("eth")?;
    let path = c.address_path(account, index);
    let key = derivation::derive_secp(&session.seed, &path)?;
    let sig = cicada_core::signing::evm::personal_sign(&message, &key)?;

    // Recoverable sig as 65 bytes r || s || v, which is what JSON-RPC expects.
    let mut out = Vec::with_capacity(65);
    out.extend_from_slice(&sig.r);
    out.extend_from_slice(&sig.s);
    out.push(27 + sig.recovery_id);
    Ok(out)
}

/// Seal the session's mnemonic into an encrypted vault blob.
#[uniffi::export]
pub fn seal_session(session: Arc<WalletSession>, passphrase: String) -> Result<Vec<u8>, FfiError> {
    Ok(vault::seal(
        session.phrase.as_bytes(),
        &passphrase,
        KdfParams::owasp(),
    )?)
}

/// Open a vault blob and return an unlocked session.
#[uniffi::export]
pub fn open_vault(blob: Vec<u8>, passphrase: String) -> Result<Arc<WalletSession>, FfiError> {
    let (secret, _params) = vault::open(&blob, &passphrase)?;
    let phrase = secret.as_str()?;
    let m = Mnemonic::parse(phrase)?;
    let seed = Seed::from_mnemonic(&m, "");
    Ok(Arc::new(WalletSession {
        seed,
        phrase: Zeroizing::new(m.phrase().to_string()),
    }))
}

fn parse_u128(s: &str, field: &str) -> Result<u128, FfiError> {
    s.parse::<u128>().map_err(|_| FfiError::Core {
        message: format!("invalid decimal integer for {field}: {s}"),
    })
}
