use serde_json::Value;
use zeroize::Zeroizing;

use crate::derivation::{derive, derive_secp, Key, SecpKey};
use crate::error::{Error, Result};
use crate::seed::{Mnemonic, Seed};
use crate::signing::{eip712, evm, sign_prehash, utxo};
use crate::vault::{self, KdfParams};
use crate::{address, Chain};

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

    pub fn sign_transaction(&self, tx: &Value, account: u32, index: u32) -> Result<Vec<u8>> {
        Ok(evm::Transaction::from_json(tx)?.sign(&self.evm_key(account, index)?))
    }

    pub fn personal_sign(&self, message: &[u8], account: u32, index: u32) -> Result<[u8; 65]> {
        Ok(sign_prehash(&self.evm_key(account, index)?, &evm::personal_message_hash(message)).rsv())
    }

    pub fn sign_typed_data(&self, typed: &Value, account: u32, index: u32) -> Result<[u8; 65]> {
        Ok(sign_prehash(&self.evm_key(account, index)?, &eip712::digest(typed)?).rsv())
    }

    pub fn sign_utxo(&self, chain: Chain, tx: &Value, account: u32) -> Result<Vec<u8>> {
        let key = |change: bool, index: u32| derive_secp(&self.seed, &chain.branch_path(account, change, index));
        utxo::Transaction::from_json(chain, tx, &key)?.sign(&key)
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
