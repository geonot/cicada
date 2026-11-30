use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use wasm_bindgen::prelude::*;

fn fail(code: &str, message: impl std::fmt::Display) -> JsValue {
    let e = js_sys::Error::new(&message.to_string());
    e.set_name("CicadaError");
    let _ = js_sys::Reflect::set(&e, &"code".into(), &code.into());
    e.into()
}

fn err(e: cicada_core::Error) -> JsValue {
    fail(e.code(), e)
}

fn json(s: &str) -> Result<serde_json::Value, JsValue> {
    serde_json::from_str(s).map_err(|e| fail("invalid_json", format!("invalid JSON: {e}")))
}

fn chain_of(id: &str) -> Result<Chain, JsValue> {
    Chain::from_id(id).ok_or_else(|| fail("unknown_chain", format!("unknown chain id: {id}")))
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

fn signed(s: cicada_core::signing::Signed) -> Result<SignedTransaction, JsValue> {
    let vsize = s.vsize.map(u32::try_from).transpose().map_err(|e| fail("invalid_input", e))?;
    Ok(SignedTransaction { raw: s.raw, id: s.id, signature: s.signature, vsize })
}

#[wasm_bindgen]
pub struct WasmWallet(Wallet);

#[wasm_bindgen]
impl WasmWallet {
    pub fn generate(words: u32) -> Result<WasmWallet, JsValue> {
        Wallet::generate(words as usize).map(WasmWallet).map_err(err)
    }

    pub fn restore(phrase: &str, passphrase: &str) -> Result<WasmWallet, JsValue> {
        Wallet::restore(phrase, passphrase).map(WasmWallet).map_err(err)
    }

    pub fn open(vault: &[u8], passphrase: &str) -> Result<WasmWallet, JsValue> {
        Wallet::open(vault, passphrase).map(|(w, _)| WasmWallet(w)).map_err(err)
    }

    #[wasm_bindgen(js_name = openWithKey)]
    pub fn open_with_key(vault: &[u8], key: &[u8]) -> Result<WasmWallet, JsValue> {
        Wallet::open_with_key(vault, key).map(WasmWallet).map_err(err)
    }

    pub fn seal(&self, passphrase: &str, profile: Option<String>) -> Result<Vec<u8>, JsValue> {
        let params = match profile.as_deref() {
            Some(p) => KdfParams::from_profile(p).map_err(err)?,
            None => KdfParams::MOBILE,
        };
        self.0.seal(passphrase, params).map_err(err)
    }

    #[wasm_bindgen(js_name = sealWithKey)]
    pub fn seal_with_key(&self, key: &[u8]) -> Result<Vec<u8>, JsValue> {
        self.0.seal_with_key(key).map_err(err)
    }

    #[wasm_bindgen(js_name = kdfParams)]
    pub fn kdf_params(&self) -> Option<String> {
        self.0.kdf_params().map(|p| {
            serde_json::json!({
                "mCost": p.m_cost,
                "tCost": p.t_cost,
                "pCost": p.p_cost,
                "profile": p.profile(),
            })
            .to_string()
        })
    }

    pub fn mnemonic(&self) -> String {
        self.0.phrase().to_owned()
    }

    pub fn address(&self, chain: &str, account: u32, index: u32) -> Result<String, JsValue> {
        self.0.address(chain_of(chain)?, account, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signTransaction)]
    pub fn sign_transaction(
        &self,
        chain: &str,
        tx_json: &str,
        account: u32,
        index: u32,
    ) -> Result<SignedTransaction, JsValue> {
        signed(self.0.sign_transaction(chain_of(chain)?, &json(tx_json)?, account, index).map_err(err)?)
    }

    #[wasm_bindgen(js_name = taprootAddress)]
    pub fn taproot_address(&self, account: u32, change: bool, index: u32) -> Result<String, JsValue> {
        self.0.taproot_address(account, change, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signPsbt)]
    pub fn sign_psbt(&self, psbt: &[u8]) -> Result<SignedPsbt, JsValue> {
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
    pub fn personal_sign(&self, message: &[u8], account: u32, index: u32) -> Result<Vec<u8>, JsValue> {
        self.0.personal_sign(message, account, index).map(Vec::from).map_err(err)
    }

    #[wasm_bindgen(js_name = signTypedData)]
    pub fn sign_typed_data(&self, typed_json: &str, account: u32, index: u32) -> Result<Vec<u8>, JsValue> {
        self.0.sign_typed_data(&json(typed_json)?, account, index).map(Vec::from).map_err(err)
    }

    #[wasm_bindgen(js_name = reviewEvmTransaction)]
    pub fn review_evm_transaction(&self, tx_json: &str, account: u32, index: u32) -> Result<String, JsValue> {
        Ok(self.0.review_evm_transaction(&json(tx_json)?, account, index).map_err(err)?.to_json().to_string())
    }

    #[wasm_bindgen(js_name = evmReplacement)]
    pub fn evm_replacement(
        &self,
        tx_json: &str,
        cancel: bool,
        fees_json: Option<String>,
        account: u32,
        index: u32,
    ) -> Result<String, JsValue> {
        let fees = fees_json.as_deref().map(json).transpose()?;
        Ok(self.0.evm_replacement(&json(tx_json)?, cancel, fees.as_ref(), account, index).map_err(err)?.to_string())
    }

    #[wasm_bindgen(js_name = importPrivateKey)]
    pub fn import_private_key(&mut self, chain: &str, key: &str, label: &str) -> Result<String, JsValue> {
        Ok(account_json(&self.0.import_private_key(chain_of(chain)?, key, label).map_err(err)?).to_string())
    }

    #[wasm_bindgen(js_name = addWatchOnly)]
    pub fn add_watch_only(&mut self, chain: &str, address_or_xpub: &str, label: &str) -> Result<String, JsValue> {
        Ok(account_json(&self.0.add_watch_only(chain_of(chain)?, address_or_xpub, label).map_err(err)?).to_string())
    }

    #[wasm_bindgen(js_name = accountsJson)]
    pub fn accounts_json(&self) -> Result<String, JsValue> {
        let list: Vec<serde_json::Value> = self.0.accounts().map_err(err)?.iter().map(account_json).collect();
        Ok(serde_json::Value::from(list).to_string())
    }

    #[wasm_bindgen(js_name = removeAccount)]
    pub fn remove_account(&mut self, id: u32) -> Result<(), JsValue> {
        self.0.remove_account(id).map_err(err)
    }

    #[wasm_bindgen(js_name = accountAddress)]
    pub fn account_address(&self, id: u32, change: bool, index: u32) -> Result<String, JsValue> {
        self.0.account_address(id, change, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signUsdAuthorization)]
    pub fn sign_usd_authorization(
        &self,
        request_json: &str,
        now: f64,
        account: u32,
        index: u32,
    ) -> Result<String, JsValue> {
        let auth = self.0.sign_usd_authorization_json(&json(request_json)?, seconds(now)?, account, index);
        Ok(auth.map_err(err)?.to_string())
    }

    #[wasm_bindgen(js_name = createPayRequest)]
    pub fn create_pay_request(&self, spec_json: &str, account: u32, index: u32) -> Result<String, JsValue> {
        self.0.create_pay_request(&json(spec_json)?, account, index).map_err(err)
    }

    #[wasm_bindgen(js_name = signWithAccount)]
    pub fn sign_with_account(&self, id: u32, tx_json: &str) -> Result<SignedTransaction, JsValue> {
        signed(self.0.sign_with_account(id, &json(tx_json)?).map_err(err)?)
    }
}

fn account_json(a: &cicada_core::accounts::AccountInfo) -> serde_json::Value {
    serde_json::json!({
        "id": a.id,
        "chain": a.chain.id(),
        "kind": a.kind,
        "label": a.label,
        "address": a.address,
        "canSign": a.can_sign,
    })
}

#[wasm_bindgen(js_name = validateAddress)]
pub fn validate_address(chain: &str, address: &str) -> Result<String, JsValue> {
    let v = cicada_core::validate::validate(chain_of(chain)?, address).map_err(err)?;
    Ok(serde_json::json!({ "normalized": v.normalized, "kind": v.kind, "tag": v.tag }).to_string())
}

fn seconds(now: f64) -> Result<u64, JsValue> {
    match (0.0..=9_007_199_254_740_991.0).contains(&now) && now.fract() == 0.0 {
        true => Ok(now as u64),
        false => Err(fail("invalid_input", "now must be a non-negative integer of seconds")),
    }
}

#[wasm_bindgen(js_name = dollarTokens)]
pub fn dollar_tokens() -> String {
    cicada_core::dollars::api::registry_json().to_string()
}

#[wasm_bindgen(js_name = parseUsd)]
pub fn parse_usd(amount: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::api::parse_usd(amount).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = dollarBalance)]
pub fn dollar_balance(holdings_json: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::api::balance_json(&json(holdings_json)?).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = planSend)]
pub fn plan_send(
    holdings_json: &str,
    rails_json: &str,
    amount: &str,
    gas_networks_json: &str,
) -> Result<String, JsValue> {
    let plan = cicada_core::dollars::api::plan_send_json(
        &json(holdings_json)?,
        &json(rails_json)?,
        amount,
        &json(gas_networks_json)?,
    );
    Ok(plan.map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = diagnoseSend)]
pub fn diagnose_send(
    holdings_json: &str,
    rails_json: &str,
    amount: &str,
    gas_networks_json: &str,
) -> Result<String, JsValue> {
    let out = cicada_core::dollars::api::diagnose_send_json(
        &json(holdings_json)?,
        &json(rails_json)?,
        amount,
        &json(gas_networks_json)?,
    );
    Ok(out.map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = proveDollarBalance)]
pub fn prove_dollar_balance(
    token: &str,
    holder: &str,
    header_json: &str,
    proof_json: &str,
    trusted_block_hash: Option<String>,
) -> Result<String, JsValue> {
    let out = cicada_core::proof::prove_json(
        token,
        holder,
        &json(header_json)?,
        &json(proof_json)?,
        trusted_block_hash.as_deref(),
    );
    Ok(out.map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = readPayRequest)]
pub fn read_pay_request(uri: &str, now: f64) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::api::read_pay_request(uri, seconds(now)?).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = reviewTypedData)]
pub fn review_typed_data(typed_json: &str, expected_chain_id: Option<u32>, now: f64) -> Result<String, JsValue> {
    let review = cicada_core::review::typed_data(&json(typed_json)?, expected_chain_id.map(u64::from), seconds(now)?);
    Ok(review.map_err(err)?.to_json().to_string())
}

#[wasm_bindgen(js_name = reviewPersonalMessage)]
pub fn review_personal_message(message: &[u8]) -> String {
    cicada_core::review::personal_message(message).to_json().to_string()
}

#[wasm_bindgen(js_name = holdingsQueries)]
pub fn holdings_queries(addresses_json: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::rpc::holdings_queries(&json(addresses_json)?).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = holdingsFromResponses)]
pub fn holdings_from_responses(responses_json: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::rpc::holdings_from(&json(responses_json)?).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = prepareQueries)]
pub fn prepare_queries(plan_json: &str, addresses_json: &str) -> Result<String, JsValue> {
    let out = cicada_core::dollars::rpc::prepare_queries(&json(plan_json)?, &json(addresses_json)?);
    Ok(out.map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = prepareSend)]
pub fn prepare_send(plan_json: &str, addresses_json: &str, responses_json: &str, now: f64) -> Result<String, JsValue> {
    let out = cicada_core::dollars::rpc::prepare(
        &json(plan_json)?,
        &json(addresses_json)?,
        &json(responses_json)?,
        seconds(now)?,
    );
    Ok(out.map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = broadcastQuery)]
pub fn broadcast_query(network: &str, raw: &[u8]) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::rpc::broadcast_query(network, raw).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = broadcastResult)]
pub fn broadcast_result(network: &str, response_json: &str) -> Result<String, JsValue> {
    cicada_core::dollars::rpc::broadcast_result(network, &json(response_json)?).map_err(err)
}

#[wasm_bindgen(js_name = statusQuery)]
pub fn status_query(network: &str, txid: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::rpc::status_query(network, txid).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = statusResult)]
pub fn status_result(network: &str, response_json: &str) -> Result<String, JsValue> {
    Ok(cicada_core::dollars::rpc::status_result(network, &json(response_json)?).map_err(err)?.to_string())
}

#[wasm_bindgen(js_name = needsRekey)]
pub fn needs_rekey(params_json: &str, target_profile: &str) -> Result<bool, JsValue> {
    let v = json(params_json)?;
    let obj = v.as_object().ok_or_else(|| fail("invalid_input", "params must be an object"))?;
    let u = |k: &str| {
        obj.get(k)
            .and_then(|x| x.as_u64())
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| fail("invalid_input", format!("{k} must be a u32")))
    };
    let cur = KdfParams { m_cost: u("mCost")?, t_cost: u("tCost")?, p_cost: u("pCost")? };
    let target = KdfParams::from_profile(target_profile).map_err(err)?;
    Ok(cur.needs_rekey(target))
}

#[wasm_bindgen(js_name = supportedChains)]
pub fn supported_chains() -> Vec<String> {
    Chain::ALL.iter().map(|c| c.id().to_owned()).collect()
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

#[wasm_bindgen(js_name = apiVersion)]
pub fn api_version() -> u32 {
    cicada_core::API_VERSION
}

#[wasm_bindgen(js_name = errorCodes)]
pub fn error_codes() -> Vec<String> {
    cicada_core::Error::CODES.iter().chain(&["invalid_json", "unknown_chain"]).map(|c| c.to_string()).collect()
}
