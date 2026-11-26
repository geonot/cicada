use std::sync::Arc;

use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use zeroize::Zeroizing;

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
            e => FfiError::Core { message: e.to_string() },
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChainInfo {
    pub id: String,
    pub slip44: u32,
    pub is_secp256k1: bool,
}

#[uniffi::export]
pub fn supported_chains() -> Vec<ChainInfo> {
    Chain::ALL
        .iter()
        .map(|c| ChainInfo {
            id: c.id().into(),
            slip44: c.slip44(),
            is_secp256k1: c.curve() == cicada_core::Curve::Secp256k1,
        })
        .collect()
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SignedTransaction {
    pub raw: Vec<u8>,
    pub id: String,
    pub signature: Option<Vec<u8>>,
    pub vsize: Option<u64>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PsbtOutput {
    pub address: Option<String>,
    pub script: Vec<u8>,
    pub value: u64,
    pub change: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SignedPsbt {
    pub psbt: Vec<u8>,
    pub signed_inputs: Vec<u32>,
    pub fee: u64,
    pub outputs: Vec<PsbtOutput>,
    pub transaction: Option<SignedTransaction>,
}

fn signed(s: cicada_core::signing::Signed) -> SignedTransaction {
    SignedTransaction { raw: s.raw, id: s.id, signature: s.signature, vsize: s.vsize }
}

fn chain(id: String) -> Result<Chain, FfiError> {
    Chain::from_id(&id).ok_or(FfiError::UnknownChain { id })
}

#[derive(uniffi::Object)]
pub struct WalletSession(Wallet);

#[uniffi::export]
impl WalletSession {
    #[uniffi::constructor]
    pub fn generate(words: u32) -> Result<Arc<Self>, FfiError> {
        Ok(Arc::new(WalletSession(Wallet::generate(words as usize)?)))
    }

    #[uniffi::constructor]
    pub fn restore(phrase: String, passphrase: String) -> Result<Arc<Self>, FfiError> {
        let (phrase, passphrase) = (Zeroizing::new(phrase), Zeroizing::new(passphrase));
        Ok(Arc::new(WalletSession(Wallet::restore(&phrase, &passphrase)?)))
    }

    #[uniffi::constructor]
    pub fn open(vault: Vec<u8>, passphrase: String) -> Result<Arc<Self>, FfiError> {
        let passphrase = Zeroizing::new(passphrase);
        Ok(Arc::new(WalletSession(Wallet::open(&vault, &passphrase)?.0)))
    }

    pub fn seal(&self, passphrase: String) -> Result<Vec<u8>, FfiError> {
        Ok(self.0.seal(&Zeroizing::new(passphrase), KdfParams::OWASP)?)
    }

    pub fn export_mnemonic(&self) -> String {
        self.0.phrase().to_owned()
    }

    pub fn address(&self, chain: String, account: u32, index: u32) -> Result<String, FfiError> {
        Ok(self.0.address(self::chain(chain)?, account, index)?)
    }

    pub fn sign_transaction(
        &self,
        chain: String,
        tx_json: String,
        account: u32,
        index: u32,
    ) -> Result<SignedTransaction, FfiError> {
        Ok(signed(self.0.sign_transaction(self::chain(chain)?, &json(&tx_json)?, account, index)?))
    }

    pub fn taproot_address(&self, account: u32, change: bool, index: u32) -> Result<String, FfiError> {
        Ok(self.0.taproot_address(account, change, index)?)
    }

    pub fn sign_psbt(&self, psbt: Vec<u8>) -> Result<SignedPsbt, FfiError> {
        let s = self.0.sign_psbt(&psbt)?;
        Ok(SignedPsbt {
            psbt: s.psbt,
            signed_inputs: s.signed_inputs,
            fee: s.fee,
            outputs: s
                .outputs
                .into_iter()
                .map(|o| PsbtOutput { address: o.address, script: o.script, value: o.value, change: o.change })
                .collect(),
            transaction: s.tx.map(signed),
        })
    }

    pub fn personal_sign(&self, message: Vec<u8>, account: u32, index: u32) -> Result<Vec<u8>, FfiError> {
        Ok(self.0.personal_sign(&message, account, index)?.to_vec())
    }

    pub fn sign_typed_data(&self, typed_json: String, account: u32, index: u32) -> Result<Vec<u8>, FfiError> {
        Ok(self.0.sign_typed_data(&json(&typed_json)?, account, index)?.to_vec())
    }
}

fn json(s: &str) -> Result<serde_json::Value, FfiError> {
    serde_json::from_str(s).map_err(|e| FfiError::Core { message: format!("invalid JSON: {e}") })
}
