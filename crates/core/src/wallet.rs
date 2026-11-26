use serde_json::Value;
use zeroize::Zeroizing;

use crate::derivation::{derive, derive_secp, Key, SecpKey};
use crate::error::{Error, Result};
use crate::seed::{Mnemonic, Seed};
use crate::signing::{
    aptos, eip712, evm, near, psbt, sign_prehash, solana, stellar, sui, taproot, ton, tron, utxo, xrp, Signed,
};
use crate::vault::{self, KdfParams};
use crate::{address, review, Chain};

pub struct Wallet {
    seed: Seed,
    phrase: Zeroizing<String>,
    passphrase: Zeroizing<String>,
}

impl Wallet {
    pub fn generate(words: usize) -> Result<Self> {
        Ok(Self::from_mnemonic(&Mnemonic::generate(words)?, ""))
    }

    pub fn restore(phrase: &str, passphrase: &str) -> Result<Self> {
        Ok(Self::from_mnemonic(&Mnemonic::parse(phrase)?, passphrase))
    }

    pub fn open(blob: &[u8], vault_passphrase: &str) -> Result<(Self, KdfParams)> {
        let (secret, params) = vault::open(blob, vault_passphrase)?;
        let text = std::str::from_utf8(&secret).map_err(|_| Error::VaultCorrupt)?;
        let (phrase, passphrase) = text.split_once('\0').ok_or(Error::VaultCorrupt)?;
        Ok((Self::restore(phrase, passphrase)?, params))
    }

    fn from_mnemonic(m: &Mnemonic, passphrase: &str) -> Self {
        Wallet {
            seed: Seed::from_mnemonic(m, passphrase),
            phrase: m.phrase(),
            passphrase: Zeroizing::new(passphrase.into()),
        }
    }

    pub fn seal(&self, vault_passphrase: &str, params: KdfParams) -> Result<Vec<u8>> {
        let secret = Zeroizing::new(format!("{}\0{}", *self.phrase, *self.passphrase));
        vault::seal(secret.as_bytes(), vault_passphrase, params)
    }

    pub fn phrase(&self) -> &str {
        &self.phrase
    }

    pub fn address(&self, chain: Chain, account: u32, index: u32) -> Result<String> {
        address::encode(chain, &derive(&self.seed, chain, account, index)?)
    }

    pub fn taproot_address(&self, account: u32, change: bool, index: u32) -> Result<String> {
        let path = Chain::Bitcoin.taproot_path(account, change, index).expect("bitcoin has a taproot path");
        address::taproot("bc", &taproot::output_x(&derive_secp(&self.seed, &path)?)?)
    }

    pub fn sign_transaction(&self, chain: Chain, tx: &Value, account: u32, index: u32) -> Result<Signed> {
        let key = derive(&self.seed, chain, account, index)?;
        match (chain, &key) {
            (Chain::Bitcoin | Chain::Litecoin | Chain::BitcoinCash | Chain::Dogecoin, _) => {
                let key = |taproot: bool, change: bool, index: u32| {
                    let path = match taproot {
                        true => chain
                            .taproot_path(account, change, index)
                            .ok_or_else(|| Error::Invalid("taproot is bitcoin-only".into()))?,
                        false => chain.branch_path(account, change, index),
                    };
                    derive_secp(&self.seed, &path)
                };
                utxo::Transaction::from_json(chain, tx, &key)?.sign(&key)
            }
            (Chain::Ethereum, Key::Secp(k)) => {
                let sender = address::parse_ethereum(&address::ethereum(&k.public_uncompressed()))?;
                Ok(evm::Transaction::from_request(tx, &sender)?.sign(k))
            }
            (Chain::Tron, Key::Secp(k)) => tron::sign(tx, k),
            (Chain::Xrp, Key::Secp(k)) => xrp::sign(tx, k),
            (Chain::Solana, Key::Ed(k)) => solana::sign(tx, k),
            (Chain::Stellar, Key::Ed(k)) => stellar::sign(tx, k),
            (Chain::Sui, Key::Ed(k)) => sui::sign(tx, k),
            (Chain::Aptos, Key::Ed(k)) => aptos::sign(tx, k),
            (Chain::Near, Key::Ed(k)) => near::sign(tx, k),
            (Chain::Ton, Key::Ed(k)) => ton::sign(tx, k),
            _ => unreachable!("Chain::curve and derive agree"),
        }
    }

    pub fn sign_psbt(&self, psbt: &[u8]) -> Result<psbt::SignedPsbt> {
        psbt::sign(&self.seed, psbt)
    }

    pub fn evm_address(&self, account: u32, index: u32) -> Result<[u8; 20]> {
        address::parse_ethereum(&address::ethereum(&self.evm_key(account, index)?.public_uncompressed()))
    }

    pub fn review_evm_transaction(&self, tx: &Value, account: u32, index: u32) -> Result<review::Review> {
        review::transaction(tx, &self.evm_address(account, index)?)
    }

    pub fn evm_replacement(
        &self,
        tx: &Value,
        cancel: bool,
        fees: Option<&Value>,
        account: u32,
        index: u32,
    ) -> Result<Value> {
        let sender = self.evm_address(account, index)?;
        evm::Transaction::from_request(tx, &sender)?.replacement(cancel, &sender, fees)
    }

    pub fn personal_sign(&self, message: &[u8], account: u32, index: u32) -> Result<[u8; 65]> {
        Ok(sign_prehash(&self.evm_key(account, index)?, &evm::personal_message_hash(message)).rsv())
    }

    pub fn sign_typed_data(&self, typed: &Value, account: u32, index: u32) -> Result<[u8; 65]> {
        Ok(sign_prehash(&self.evm_key(account, index)?, &eip712::digest(typed)?).rsv())
    }

    fn evm_key(&self, account: u32, index: u32) -> Result<SecpKey> {
        match derive(&self.seed, Chain::Ethereum, account, index)? {
            Key::Secp(k) => Ok(k),
            Key::Ed(_) => unreachable!("ethereum is secp256k1"),
        }
    }
}

impl std::fmt::Debug for Wallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wallet(<redacted>)")
    }
}
