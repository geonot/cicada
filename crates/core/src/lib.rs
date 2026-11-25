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

    /// Parse a stable string id into a chain. Accepts the canonical short code
    /// (`"btc"`) or the family name (`"bitcoin"`), case-insensitively.
    ///
    /// Bindings use string ids because enums crossing an FFI boundary are a
    /// versioning trap: adding a variant breaks older consumers. An unknown id
    /// returns `None` so callers must handle it explicitly rather than
    /// defaulting to Ethereum.
    pub fn from_id(id: &str) -> Option<Chain> {
        let s = id.trim().to_ascii_lowercase();
        Some(match s.as_str() {
            "btc" | "bitcoin" => Chain::Bitcoin,
            "bch" | "bitcoin-cash" | "bitcoincash" => Chain::BitcoinCash,
            "ltc" | "litecoin" => Chain::Litecoin,
            "doge" | "dogecoin" => Chain::Dogecoin,
            "eth" | "ethereum" | "evm" => Chain::Ethereum,
            "trx" | "tron" => Chain::Tron,
            "xrp" | "ripple" | "xrpl" => Chain::Xrp,
            "sol" | "solana" => Chain::Solana,
            "xlm" | "stellar" => Chain::Stellar,
            "sui" => Chain::Sui,
            "apt" | "aptos" => Chain::Aptos,
            "near" => Chain::Near,
            "ton" => Chain::Ton,
            _ => return None,
        })
    }

    /// Stable string id, matching what `from_id` accepts.
    pub fn id(self) -> &'static str {
        match self {
            Chain::Bitcoin => "btc",
            Chain::BitcoinCash => "bch",
            Chain::Litecoin => "ltc",
            Chain::Dogecoin => "doge",
            Chain::Ethereum => "eth",
            Chain::Tron => "trx",
            Chain::Xrp => "xrp",
            Chain::Solana => "sol",
            Chain::Stellar => "xlm",
            Chain::Sui => "sui",
            Chain::Aptos => "apt",
            Chain::Near => "near",
            Chain::Ton => "ton",
        }
    }

    /// The default account-level derivation path for this chain (no address index).
    ///
    /// BIP-84 (`m/84'/0'/acc'`) for Bitcoin and Litecoin because native segwit
    /// is the sane default; BIP-44 elsewhere. Solana uses the hardened
    /// `m/44'/501'/{account}'/0'` profile that Phantom/Solflare use, so a seed
    /// restores to the same addresses in the wallets users already have.
    ///
    /// Use [`Chain::address_path`] to get a path that actually yields a key.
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
            _ => format!("m/44'/{coin}'/{account}'"),
        }
    }

    /// The **full path to a signing key** for (account, index).
    ///
    /// Chains whose address book model has no separate receive index (Solana,
    /// Sui, Aptos, Stellar, NEAR, TON) vary the *account* level instead, so
    /// `index` is ignored there. This is documented rather than silently droped
    /// because an ignored argument that a caller believes matters is a
    /// fund-loss bug.
    ///
    /// Every ed25519 chain must be listed in the first arm: SLIP-0010 has no
    /// non-hardened derivation, so falling through to the default path yields
    /// `…/0/0` and `derive_ed` rejects it. NEAR used to fall through here and
    /// every NEAR address call was an error.
    pub fn address_path(self, account: u32, index: u32) -> String {
        match self {
            Chain::Bitcoin => format!("m/84'/0'/{account}'/0/{index}"),
            Chain::Litecoin => format!("m/84'/2'/{account}'/0/{index}"),
            Chain::Solana
            | Chain::Sui
            | Chain::Aptos
            | Chain::Stellar
            | Chain::Near
            | Chain::Ton => self.account_path(account),
            _ => format!("m/44'/{}'/{account}'/0/{index}", self.slip44()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Secp256k1,
    Ed25519,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every chain must survive a round-trip through its string id, because the
    /// FFI layer stores chains as strings and a mismatch there would silently
    /// derive an address on the wrong chain.
    #[test]
    fn chain_ids_roundtrip() {
        let all = [
            Chain::Bitcoin,
            Chain::BitcoinCash,
            Chain::Litecoin,
            Chain::Dogecoin,
            Chain::Ethereum,
            Chain::Tron,
            Chain::Xrp,
            Chain::Solana,
            Chain::Stellar,
            Chain::Sui,
            Chain::Aptos,
            Chain::Near,
            Chain::Ton,
        ];
        for c in all {
            assert_eq!(Chain::from_id(c.id()), Some(c), "roundtrip failed for {c:?}");
        }
    }

    #[test]
    fn unknown_chain_id_is_none_not_a_default() {
        // Must not silently fall back to Ethereum: a wrong-chain send is
        // unrecoverable, so an unknown id has to be an explicit error path.
        assert_eq!(Chain::from_id("not-a-chain"), None);
        assert_eq!(Chain::from_id(""), None);
    }

    #[test]
    fn chain_aliases_are_accepted() {
        assert_eq!(Chain::from_id("ETH"), Some(Chain::Ethereum));
        assert_eq!(Chain::from_id("ethereum"), Some(Chain::Ethereum));
        assert_eq!(Chain::from_id(" bitcoincash "), Some(Chain::BitcoinCash));
    }

    /// `address_path` must end in a non-hardened receive index for UTXO/EVM
    /// chains, because that is what BIP-44/84 specifies for addresses.
    #[test]
    fn address_paths_are_full_key_paths() {
        assert_eq!(Chain::Ethereum.address_path(0, 0), "m/44'/60'/0'/0/0");
        assert_eq!(Chain::Ethereum.address_path(0, 7), "m/44'/60'/0'/0/7");
        assert_eq!(Chain::Bitcoin.address_path(0, 0), "m/84'/0'/0'/0/0");
        assert_eq!(Chain::Litecoin.address_path(1, 2), "m/84'/2'/1'/0/2");
        assert_eq!(Chain::Tron.address_path(0, 0), "m/44'/195'/0'/0/0");
        assert_eq!(Chain::Xrp.address_path(0, 3), "m/44'/144'/0'/0/3");
    }

    /// ed25519 chains have no separate receive index; the path must still be
    /// hardened all the way down or SLIP-0010 derivation refuses it.
    #[test]
    fn ed25519_paths_are_fully_hardened() {
        for c in [Chain::Solana, Chain::Sui, Chain::Aptos, Chain::Stellar, Chain::Ton] {
            let p = c.address_path(0, 5);
            for seg in p.split('/').skip(1) {
                assert!(
                    seg.ends_with('\''),
                    "{c:?} path {p} has non-hardened segment {seg}"
                );
            }
        }
    }

    #[test]
    fn slip44_matches_registry() {
        assert_eq!(Chain::Bitcoin.slip44(), 0);
        assert_eq!(Chain::Ethereum.slip44(), 60);
        assert_eq!(Chain::BitcoinCash.slip44(), 145);
        assert_eq!(Chain::Xrp.slip44(), 144);
        assert_eq!(Chain::Solana.slip44(), 501);
    }

    #[test]
    fn curves_are_assigned_correctly() {
        assert_eq!(Chain::Ethereum.curve(), Curve::Secp256k1);
        assert_eq!(Chain::Bitcoin.curve(), Curve::Secp256k1);
        assert_eq!(Chain::Xrp.curve(), Curve::Secp256k1);
        assert_eq!(Chain::Solana.curve(), Curve::Ed25519);
        assert_eq!(Chain::Ton.curve(), Curve::Ed25519);
    }
}
