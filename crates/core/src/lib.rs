pub mod accounts;
pub mod address;
pub mod derivation;
pub mod dollars;
pub mod error;
pub mod hash;
pub mod num;
pub mod proof;
pub mod review;
pub mod rlp;
pub mod seed;
pub mod signing;
pub mod swap;
pub mod validate;
pub mod vault;
pub mod wallet;

pub use error::{Error, Result};

pub const API_VERSION: u32 = 1;
pub use wallet::Wallet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Curve {
    Secp256k1,
    Ed25519,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Chain {
    Bitcoin,
    BitcoinCash,
    Litecoin,
    Dogecoin,
    Ethereum,
    Tron,
    Xrp,
    Solana,
    Stellar,
    Sui,
    Aptos,
    Near,
    Ton,
}

impl Chain {
    pub const ALL: [Chain; 13] = [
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

    pub fn from_id(id: &str) -> Option<Chain> {
        let id = id.trim().to_ascii_lowercase();
        Chain::ALL.into_iter().find(|c| c.id() == id).or(match id.as_str() {
            "bitcoin" => Some(Chain::Bitcoin),
            "bitcoin-cash" | "bitcoincash" => Some(Chain::BitcoinCash),
            "litecoin" => Some(Chain::Litecoin),
            "dogecoin" => Some(Chain::Dogecoin),
            "ethereum" | "evm" => Some(Chain::Ethereum),
            "tron" => Some(Chain::Tron),
            "ripple" | "xrpl" => Some(Chain::Xrp),
            "solana" => Some(Chain::Solana),
            "stellar" => Some(Chain::Stellar),
            "aptos" => Some(Chain::Aptos),
            _ => None,
        })
    }

    pub fn slip44(self) -> u32 {
        match self {
            Chain::Bitcoin => 0,
            Chain::Litecoin => 2,
            Chain::Dogecoin => 3,
            Chain::Ethereum => 60,
            Chain::Xrp => 144,
            Chain::BitcoinCash => 145,
            Chain::Stellar => 148,
            Chain::Tron => 195,
            Chain::Near => 397,
            Chain::Solana => 501,
            Chain::Ton => 607,
            Chain::Aptos => 637,
            Chain::Sui => 784,
        }
    }

    pub fn curve(self) -> Curve {
        match self {
            Chain::Bitcoin
            | Chain::BitcoinCash
            | Chain::Litecoin
            | Chain::Dogecoin
            | Chain::Ethereum
            | Chain::Tron
            | Chain::Xrp => Curve::Secp256k1,
            Chain::Solana | Chain::Stellar | Chain::Sui | Chain::Aptos | Chain::Near | Chain::Ton => Curve::Ed25519,
        }
    }

    pub fn path(self, account: u32, index: u32) -> String {
        self.branch_path(account, false, index)
    }

    pub fn taproot_path(self, account: u32, change: bool, index: u32) -> Option<String> {
        (self == Chain::Bitcoin).then(|| format!("m/86'/0'/{account}'/{}/{index}", change as u8))
    }

    pub fn branch_path(self, account: u32, change: bool, index: u32) -> String {
        let (coin, branch) = (self.slip44(), change as u8);
        match self {
            Chain::Bitcoin | Chain::Litecoin => format!("m/84'/{coin}'/{account}'/{branch}/{index}"),
            Chain::BitcoinCash | Chain::Dogecoin | Chain::Ethereum | Chain::Tron | Chain::Xrp => {
                format!("m/44'/{coin}'/{account}'/{branch}/{index}")
            }
            Chain::Solana => format!("m/44'/{coin}'/{account}'/0'"),
            Chain::Sui | Chain::Aptos => format!("m/44'/{coin}'/{account}'/0'/0'"),
            Chain::Stellar | Chain::Near | Chain::Ton => format!("m/44'/{coin}'/{account}'"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_are_listed_and_unique() {
        let samples = [
            Error::Mnemonic(String::new()),
            Error::DerivationPath(String::new()),
            Error::InvalidPrivateKey,
            Error::InvalidAddress(String::new()),
            Error::Invalid(String::new()),
            Error::VaultCorrupt,
            Error::VaultVersion(0),
            Error::BadPassphrase,
            Error::Rejected(String::new()),
            Error::Crypto(String::new()),
        ];
        let codes: Vec<_> = samples.iter().map(Error::code).collect();
        assert_eq!(codes, Error::CODES);
        let set: std::collections::BTreeSet<_> = codes.iter().collect();
        assert_eq!(set.len(), codes.len());
    }

    #[test]
    fn ids_roundtrip() {
        for c in Chain::ALL {
            assert_eq!(Chain::from_id(c.id()), Some(c));
        }
    }

    #[test]
    fn aliases_and_unknowns() {
        assert_eq!(Chain::from_id(" ETH "), Some(Chain::Ethereum));
        assert_eq!(Chain::from_id("bitcoincash"), Some(Chain::BitcoinCash));
        assert_eq!(Chain::from_id("not-a-chain"), None);
        assert_eq!(Chain::from_id(""), None);
    }

    #[test]
    fn secp_paths_end_in_receive_index() {
        assert_eq!(Chain::Ethereum.path(0, 7), "m/44'/60'/0'/0/7");
        assert_eq!(Chain::Bitcoin.path(0, 0), "m/84'/0'/0'/0/0");
        assert_eq!(Chain::Litecoin.path(1, 2), "m/84'/2'/1'/0/2");
        assert_eq!(Chain::Xrp.path(0, 3), "m/44'/144'/0'/0/3");
    }

    #[test]
    fn ed25519_paths_are_fully_hardened() {
        for c in Chain::ALL.into_iter().filter(|c| c.curve() == Curve::Ed25519) {
            let p = c.path(3, 5);
            assert!(p.split('/').skip(1).all(|s| s.ends_with('\'')), "{c:?} {p}");
            assert!(p.contains("/3'"), "{c:?} must vary by account: {p}");
        }
    }
}
