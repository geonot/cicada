//! Cicada wallet crypto core.
//!
//! This crate is the single implementation of key generation, derivation and
//! address encoding for every chain the wallet supports. It is compiled twice:
//! as a static library (UniFFI -> Swift/Kotlin, and linked into Tauri) and as
//! a `wasm32` module (the browser extension's service worker). Nothing that
//! touches a private key lives anywhere else.
//!
//! Design rules enforced here:
//!  * secrets are `Zeroize`d on drop and never formatted via `Debug`
//!  * every derivation path is explicit and testable against published vectors
//!  * address encoders are pure functions of a public key + chain params

pub mod address;
pub mod derivation;
pub mod error;
pub mod rlp;
pub mod seed;
pub mod signing;
pub mod swap;
pub mod vault;

pub use error::{Error, Result};

/// Chains this core can derive a key for today.
///
/// Kept deliberately separate from the fuller registry in `data/chains.json`:
/// that file describes *what the product knows about*, this enum describes
/// *what the core can actually sign for*. Adding a variant here is the
/// meaningful milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chain {
    // secp256k1 / BIP-32 family
    Ethereum,
    Bitcoin,
    BitcoinCash,
    Litecoin,
    Dogecoin,
    Tron,
    Xrp,
    // ed25519 / SLIP-0010 family
    Solana,
    Stellar,
    Sui,
    Aptos,
    Near,
    Ton,
}

impl Chain {
    /// The SLIP-0044 registered coin type used in level 2 of the BIP-44 path.
    pub fn slip44(self) -> u32 {
        match self {
            Chain::Bitcoin => 0,
            Chain::Litecoin => 2,
            Chain::Dogecoin => 3,
            Chain::Ethereum => 60,
            Chain::Xrp => 144,
            Chain::BitcoinCash => 145,
            Chain::Tron => 195,
            Chain::Solana => 501,
            Chain::Stellar => 148,
            Chain::Sui => 784,
            Chain::Aptos => 637,
            Chain::Near => 397,
            Chain::Ton => 607,
        }
    }

    /// Whether this chain's keys are secp256k1 (BIP-32) or ed25519 (SLIP-0010).
    pub fn curve(self) -> Curve {
        match self {
            Chain::Ethereum
            | Chain::Bitcoin
            | Chain::BitcoinCash
            | Chain::Litecoin
            | Chain::Dogecoin
            | Chain::Tron
            | Chain::Xrp => Curve::Secp256k1,
            Chain::Solana
            | Chain::Stellar
            | Chain::Sui
            | Chain::Aptos
            | Chain::Near
            | Chain::Ton => Curve::Ed25519,
        }
    }

    /// The default account-level derivation path for this chain.
    ///
    /// BIP-84 (`m/84'/0'/0'`) for Bitcoin and Litecoin because native segwit is
    /// the sane default; BIP-44 elsewhere. Solana uses the hardened
    /// `m/44'/501'/{account}'/0'` profile that Phantom/Solflare use, so seeds
    /// restore to the same addresses in the wallets users already have.
    pub fn account_path(self, account: u32) -> String {
        let coin = self.slip44();
        match self {
            Chain::Bitcoin => format!("m/84'/0'/{account}'"),
            Chain::Litecoin => format!("m/84'/2'/{account}'"),
            Chain::Solana => format!("m/44'/501'/{account}'/0'"),
            Chain::Sui => format!("m/44'/784'/{account}'/0'/0'"),
            Chain::Aptos => format!("m/44'/637'/{account}'/0'/0'"),
            Chain::Stellar => format!("m/44'/{coin}'/{account}'"),
            Chain::Ton => format!("m/44'/607'/{account}'"),
            _ => format!("m/44'/{coin}'/{account}'/0/0"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Secp256k1,
    Ed25519,
}
