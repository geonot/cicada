use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn json(s: &str) -> Result<serde_json::Value, JsError> {
    serde_json::from_str(s).map_err(|e| err(format!("invalid JSON: {e}")))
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
        let c = Chain::from_id(chain).ok_or_else(|| err(format!("unknown chain id: {chain}")))?;
        self.0.address(c, account, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signTransaction)]
    pub fn sign_transaction(&self, tx_json: &str, account: u32, index: u32) -> Result<Vec<u8>, JsError> {
        self.0.sign_transaction(&json(tx_json)?, account, index).map_err(err)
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
