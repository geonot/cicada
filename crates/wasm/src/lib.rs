use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn json(s: &str) -> Result<serde_json::Value, JsError> {
    serde_json::from_str(s).map_err(|e| err(format!("invalid JSON: {e}")))
}

fn chain_of(id: &str) -> Result<Chain, JsError> {
    Chain::from_id(id).ok_or_else(|| err(format!("unknown chain id: {id}")))
}

#[derive(Clone)]
#[wasm_bindgen(getter_with_clone)]
pub struct SignedTransaction {
    pub raw: Vec<u8>,
    pub id: String,
    pub signature: Option<Vec<u8>>,
    pub vsize: Option<u32>,
}

#[wasm_bindgen(getter_with_clone)]
pub struct SignedPsbt {
    pub psbt: Vec<u8>,
    #[wasm_bindgen(js_name = signedInputs)]
    pub signed_inputs: Vec<u32>,
    pub fee: String,
    #[wasm_bindgen(js_name = outputsJson)]
    pub outputs_json: String,
    pub transaction: Option<SignedTransaction>,
}

fn signed(s: cicada_core::signing::Signed) -> Result<SignedTransaction, JsError> {
    let vsize = s.vsize.map(u32::try_from).transpose().map_err(err)?;
    Ok(SignedTransaction { raw: s.raw, id: s.id, signature: s.signature, vsize })
}

#[wasm_bindgen]
pub struct WasmWallet(Wallet);

#[wasm_bindgen]
impl WasmWallet {
    pub fn generate(words: u32) -> Result<WasmWallet, JsError> {
        Wallet::generate(words as usize).map(WasmWallet).map_err(err)
    }

    pub fn restore(phrase: &str, passphrase: &str) -> Result<WasmWallet, JsError> {
        Wallet::restore(phrase, passphrase).map(WasmWallet).map_err(err)
    }

    pub fn open(vault: &[u8], passphrase: &str) -> Result<WasmWallet, JsError> {
        Wallet::open(vault, passphrase).map(|(w, _)| WasmWallet(w)).map_err(err)
    }

    pub fn seal(&self, passphrase: &str) -> Result<Vec<u8>, JsError> {
        self.0.seal(passphrase, KdfParams::MOBILE).map_err(err)
    }

    pub fn mnemonic(&self) -> String {
        self.0.phrase().to_owned()
    }

    pub fn address(&self, chain: &str, account: u32, index: u32) -> Result<String, JsError> {
        self.0.address(chain_of(chain)?, account, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signTransaction)]
    pub fn sign_transaction(
        &self,
        chain: &str,
        tx_json: &str,
        account: u32,
        index: u32,
    ) -> Result<SignedTransaction, JsError> {
        signed(self.0.sign_transaction(chain_of(chain)?, &json(tx_json)?, account, index).map_err(err)?)
    }

    #[wasm_bindgen(js_name = taprootAddress)]
    pub fn taproot_address(&self, account: u32, change: bool, index: u32) -> Result<String, JsError> {
        self.0.taproot_address(account, change, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signPsbt)]
    pub fn sign_psbt(&self, psbt: &[u8]) -> Result<SignedPsbt, JsError> {
        let s = self.0.sign_psbt(psbt).map_err(err)?;
        let outputs: Vec<serde_json::Value> = s
            .outputs
            .iter()
            .map(|o| {
                serde_json::json!({
                    "address": o.address,
                    "script": hex::encode(&o.script),
                    "value": o.value.to_string(),
                    "change": o.change,
                })
            })
            .collect();
        Ok(SignedPsbt {
            psbt: s.psbt,
            signed_inputs: s.signed_inputs,
            fee: s.fee.to_string(),
            outputs_json: serde_json::Value::from(outputs).to_string(),
            transaction: s.tx.map(signed).transpose()?,
        })
    }

    #[wasm_bindgen(js_name = personalSign)]
    pub fn personal_sign(&self, message: &[u8], account: u32, index: u32) -> Result<Vec<u8>, JsError> {
        self.0.personal_sign(message, account, index).map(Vec::from).map_err(err)
    }

    #[wasm_bindgen(js_name = signTypedData)]
    pub fn sign_typed_data(&self, typed_json: &str, account: u32, index: u32) -> Result<Vec<u8>, JsError> {
        self.0.sign_typed_data(&json(typed_json)?, account, index).map(Vec::from).map_err(err)
    }
}

#[wasm_bindgen(js_name = supportedChains)]
pub fn supported_chains() -> Vec<String> {
    Chain::ALL.iter().map(|c| c.id().to_owned()).collect()
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}
