use serde_json::Value;
use zeroize::Zeroizing;

use crate::accounts::{self, AccountInfo, Entry, Extra};
use crate::derivation::{derive, derive_secp, Key, SecpKey};
use crate::error::{Error, Result};
use crate::seed::{Mnemonic, Seed};
use crate::signing::{
    aptos, eip712, evm, near, psbt, sign_prehash, solana, stellar, sui, taproot, ton, tron, utxo, xrp, Signed,
};
use crate::vault::{self, KdfParams};
use crate::{address, dollars, review, Chain};

pub struct Wallet {
    seed: Seed,
    phrase: Zeroizing<String>,
    passphrase: Zeroizing<String>,
    extras: Vec<Entry>,
    kdf: Option<KdfParams>,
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
        let mut wallet = Self::decode_secret(&secret)?;
        wallet.kdf = Some(params);
        Ok((wallet, params))
    }

    pub fn open_with_key(blob: &[u8], key: &[u8]) -> Result<Self> {
        let secret = vault::open_with_key(blob, key)?;
        Self::decode_secret(&secret)
    }

    fn decode_secret(secret: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(secret).map_err(|_| Error::VaultCorrupt)?;
        let mut parts = text.splitn(3, '\0');
        let (phrase, passphrase) = (parts.next().unwrap_or_default(), parts.next().ok_or(Error::VaultCorrupt)?);
        let mut wallet = Self::restore(phrase, passphrase)?;
        if let Some(extras) = parts.next() {
            wallet.extras = accounts::deserialize(extras)?;
        }
        Ok(wallet)
    }

    fn encode_secret(&self) -> Zeroizing<String> {
        Zeroizing::new(format!("{}\0{}\0{}", *self.phrase, *self.passphrase, *accounts::serialize(&self.extras)))
    }

    fn from_mnemonic(m: &Mnemonic, passphrase: &str) -> Self {
        Wallet {
            seed: Seed::from_mnemonic(m, passphrase),
            phrase: m.phrase(),
            passphrase: Zeroizing::new(passphrase.into()),
            extras: vec![],
            kdf: None,
        }
    }

    pub fn kdf_params(&self) -> Option<KdfParams> {
        self.kdf
    }

    pub fn seal(&self, vault_passphrase: &str, params: KdfParams) -> Result<Vec<u8>> {
        vault::seal(self.encode_secret().as_bytes(), vault_passphrase, params)
    }

    pub fn seal_with_key(&self, key: &[u8]) -> Result<Vec<u8>> {
        vault::seal_with_key(self.encode_secret().as_bytes(), key)
    }

    fn add(&mut self, chain: Chain, label: &str, extra: Extra) -> Result<AccountInfo> {
        let label = accounts::label(label)?;
        let entry = Entry { id: self.extras.iter().map(|e| e.id + 1).max().unwrap_or(1), chain, label, extra };
        let address = entry.address(false, 0)?;
        if self.extras.iter().any(|e| e.chain == chain && e.address(false, 0).ok().as_deref() == Some(&address)) {
            return Err(Error::Invalid(format!("{address} is already an account in this wallet")));
        }
        let info = entry.info()?;
        self.extras.push(entry);
        Ok(info)
    }

    pub fn import_private_key(&mut self, chain: Chain, key: &str, label: &str) -> Result<AccountInfo> {
        let raw = accounts::parse_private_key(chain, key)?;
        self.add(chain, label, Extra::Imported(raw))
    }

    pub fn add_watch_only(&mut self, chain: Chain, address_or_xpub: &str, label: &str) -> Result<AccountInfo> {
        let extra = accounts::watch(chain, address_or_xpub)?;
        self.add(chain, label, extra)
    }

    pub fn accounts(&self) -> Result<Vec<AccountInfo>> {
        self.extras.iter().map(Entry::info).collect()
    }

    pub fn remove_account(&mut self, id: u32) -> Result<()> {
        let before = self.extras.len();
        self.extras.retain(|e| e.id != id);
        match self.extras.len() < before {
            true => Ok(()),
            false => Err(Error::Invalid(format!("no account {id}"))),
        }
    }

    fn entry(&self, id: u32) -> Result<&Entry> {
        self.extras.iter().find(|e| e.id == id).ok_or_else(|| Error::Invalid(format!("no account {id}")))
    }

    pub fn account_address(&self, id: u32, change: bool, index: u32) -> Result<String> {
        self.entry(id)?.address(change, index)
    }

    pub fn sign_with_account(&self, id: u32, tx: &Value) -> Result<Signed> {
        let entry = self.entry(id)?;
        let Extra::Imported(raw) = &entry.extra else {
            return Err(Error::Invalid("watch-only accounts cannot sign".into()));
        };
        let chain = entry.chain;
        let utxo_key = |taproot: bool, change: bool, index: u32| match (taproot, change, index) {
            (false, false, 0) => SecpKey::from_bytes(raw.as_ref()),
            _ => Err(Error::Invalid("imported accounts have a single address: no taproot or derived indices".into())),
        };
        sign_with(chain, &accounts::key(chain, raw)?, tx, &utxo_key)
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
        let utxo_key = |taproot: bool, change: bool, index: u32| {
            let path = match taproot {
                true => chain
                    .taproot_path(account, change, index)
                    .ok_or_else(|| Error::Invalid("taproot is bitcoin-only".into()))?,
                false => chain.branch_path(account, change, index),
            };
            derive_secp(&self.seed, &path)
        };
        sign_with(chain, &key, tx, &utxo_key)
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

    pub fn sign_usd_authorization(
        &self,
        req: &dollars::gasless::Request,
        account: u32,
        index: u32,
    ) -> Result<dollars::gasless::Authorization> {
        dollars::gasless::authorize(&self.evm_key(account, index)?, &self.evm_address(account, index)?, req)
    }

    pub fn sign_usd_authorization_json(&self, req: &Value, now: u64, account: u32, index: u32) -> Result<Value> {
        let (r, _) = dollars::api::usd_request(req, now)?;
        Ok(self.sign_usd_authorization(&r, account, index)?.to_json())
    }

    pub fn create_pay_request(&self, spec: &Value, account: u32, index: u32) -> Result<String> {
        dollars::request::PayRequest::create(&self.evm_key(account, index)?, spec)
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

fn sign_with(chain: Chain, key: &Key, tx: &Value, utxo_key: &utxo::KeyFn) -> Result<Signed> {
    match (chain, key) {
        (Chain::Bitcoin | Chain::Litecoin | Chain::BitcoinCash | Chain::Dogecoin, _) => {
            utxo::Transaction::from_json(chain, tx, utxo_key)?.sign(utxo_key)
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
        _ => Err(Error::Crypto(format!("{chain:?} key is on the wrong curve"))),
    }
}

impl std::fmt::Debug for Wallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wallet(<redacted>)")
    }
}
