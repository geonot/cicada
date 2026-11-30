use std::sync::{Arc, RwLock};

use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use zeroize::Zeroizing;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{message}")]
    Core { code: String, message: String },
    #[error("unknown chain id: {id}")]
    UnknownChain { id: String },
    #[error("incorrect passphrase")]
    BadPassphrase,
}

impl FfiError {
    pub fn code(&self) -> &str {
        match self {
            FfiError::Core { code, .. } => code,
            FfiError::UnknownChain { .. } => "unknown_chain",
            FfiError::BadPassphrase => "bad_passphrase",
        }
    }
}

impl From<cicada_core::Error> for FfiError {
    fn from(e: cicada_core::Error) -> Self {
        match e {
            cicada_core::Error::BadPassphrase => FfiError::BadPassphrase,
            e => FfiError::Core { code: e.code().into(), message: e.to_string() },
        }
    }
}

#[uniffi::export]
pub fn api_version() -> u32 {
    cicada_core::API_VERSION
}

#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

#[uniffi::export]
pub fn error_codes() -> Vec<String> {
    cicada_core::Error::CODES.iter().chain(&["invalid_json", "unknown_chain"]).map(|c| c.to_string()).collect()
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChainInfo {
    pub id: String,
    pub slip44: u32,
    pub is_secp256k1: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct KdfInfo {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub profile: Option<String>,
}

impl From<KdfParams> for KdfInfo {
    fn from(p: KdfParams) -> Self {
        KdfInfo { m_cost: p.m_cost, t_cost: p.t_cost, p_cost: p.p_cost, profile: p.profile().map(str::to_owned) }
    }
}

#[uniffi::export]
pub fn needs_rekey(params: KdfInfo, target_profile: String) -> Result<bool, FfiError> {
    let cur = KdfParams { m_cost: params.m_cost, t_cost: params.t_cost, p_cost: params.p_cost };
    Ok(cur.needs_rekey(KdfParams::from_profile(&target_profile)?))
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
pub struct WalletSession(RwLock<Wallet>);

impl WalletSession {
    fn new(w: Wallet) -> Arc<Self> {
        Arc::new(WalletSession(RwLock::new(w)))
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Wallet> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Wallet> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Account {
    pub id: u32,
    pub chain: String,
    pub kind: String,
    pub label: String,
    pub address: String,
    pub can_sign: bool,
}

impl From<cicada_core::accounts::AccountInfo> for Account {
    fn from(a: cicada_core::accounts::AccountInfo) -> Self {
        Account {
            id: a.id,
            chain: a.chain.id().into(),
            kind: a.kind.into(),
            label: a.label,
            address: a.address,
            can_sign: a.can_sign,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ValidatedAddress {
    pub normalized: String,
    pub kind: String,
    pub tag: Option<u32>,
}

#[uniffi::export]
pub fn validate_address(chain: String, address: String) -> Result<ValidatedAddress, FfiError> {
    let v = cicada_core::validate::validate(self::chain(chain)?, &address)?;
    Ok(ValidatedAddress { normalized: v.normalized, kind: v.kind.into(), tag: v.tag })
}

#[uniffi::export]
pub fn review_typed_data(typed_json: String, expected_chain_id: Option<u64>, now: u64) -> Result<String, FfiError> {
    Ok(cicada_core::review::typed_data(&json(&typed_json)?, expected_chain_id, now)?.to_json().to_string())
}

#[uniffi::export]
pub fn review_personal_message(message: Vec<u8>) -> String {
    cicada_core::review::personal_message(&message).to_json().to_string()
}

#[uniffi::export]
pub fn dollar_tokens() -> String {
    cicada_core::dollars::api::registry_json().to_string()
}

#[uniffi::export]
pub fn parse_usd(amount: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::api::parse_usd(&amount)?.to_string())
}

#[uniffi::export]
pub fn dollar_balance(holdings_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::api::balance_json(&json(&holdings_json)?)?.to_string())
}

#[uniffi::export]
pub fn plan_send(
    holdings_json: String,
    rails_json: String,
    amount: String,
    gas_networks_json: String,
) -> Result<String, FfiError> {
    let plan = cicada_core::dollars::api::plan_send_json(
        &json(&holdings_json)?,
        &json(&rails_json)?,
        &amount,
        &json(&gas_networks_json)?,
    )?;
    Ok(plan.to_string())
}

#[uniffi::export]
pub fn diagnose_send(
    holdings_json: String,
    rails_json: String,
    amount: String,
    gas_networks_json: String,
) -> Result<String, FfiError> {
    let out = cicada_core::dollars::api::diagnose_send_json(
        &json(&holdings_json)?,
        &json(&rails_json)?,
        &amount,
        &json(&gas_networks_json)?,
    )?;
    Ok(out.to_string())
}

#[uniffi::export]
pub fn prove_dollar_balance(
    token: String,
    holder: String,
    header_json: String,
    proof_json: String,
    trusted_block_hash: Option<String>,
) -> Result<String, FfiError> {
    let out = cicada_core::proof::prove_json(
        &token,
        &holder,
        &json(&header_json)?,
        &json(&proof_json)?,
        trusted_block_hash.as_deref(),
    )?;
    Ok(out.to_string())
}

#[uniffi::export]
pub fn read_pay_request(uri: String, now: u64) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::api::read_pay_request(&uri, now)?.to_string())
}

#[uniffi::export]
pub fn holdings_queries(addresses_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::holdings_queries(&json(&addresses_json)?)?.to_string())
}

#[uniffi::export]
pub fn holdings_from_responses(responses_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::holdings_from(&json(&responses_json)?)?.to_string())
}

#[uniffi::export]
pub fn prepare_queries(plan_json: String, addresses_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::prepare_queries(&json(&plan_json)?, &json(&addresses_json)?)?.to_string())
}

#[uniffi::export]
pub fn prepare_send(
    plan_json: String,
    addresses_json: String,
    responses_json: String,
    now: u64,
) -> Result<String, FfiError> {
    let out =
        cicada_core::dollars::rpc::prepare(&json(&plan_json)?, &json(&addresses_json)?, &json(&responses_json)?, now)?;
    Ok(out.to_string())
}

#[uniffi::export]
pub fn broadcast_query(network: String, raw: Vec<u8>) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::broadcast_query(&network, &raw)?.to_string())
}

#[uniffi::export]
pub fn broadcast_result(network: String, response_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::broadcast_result(&network, &json(&response_json)?)?)
}

#[uniffi::export]
pub fn status_query(network: String, txid: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::status_query(&network, &txid)?.to_string())
}

#[uniffi::export]
pub fn status_result(network: String, response_json: String) -> Result<String, FfiError> {
    Ok(cicada_core::dollars::rpc::status_result(&network, &json(&response_json)?)?.to_string())
}

#[uniffi::export]
impl WalletSession {
    #[uniffi::constructor]
    pub fn generate(words: u32) -> Result<Arc<Self>, FfiError> {
        Ok(Self::new(Wallet::generate(words as usize)?))
    }

    #[uniffi::constructor]
    pub fn restore(phrase: String, passphrase: String) -> Result<Arc<Self>, FfiError> {
        let (phrase, passphrase) = (Zeroizing::new(phrase), Zeroizing::new(passphrase));
        Ok(Self::new(Wallet::restore(&phrase, &passphrase)?))
    }

    #[uniffi::constructor]
    pub fn open(vault: Vec<u8>, passphrase: String) -> Result<Arc<Self>, FfiError> {
        let passphrase = Zeroizing::new(passphrase);
        Ok(Self::new(Wallet::open(&vault, &passphrase)?.0))
    }

    #[uniffi::constructor]
    pub fn open_with_key(vault: Vec<u8>, key: Vec<u8>) -> Result<Arc<Self>, FfiError> {
        let key = Zeroizing::new(key);
        Ok(Self::new(Wallet::open_with_key(&vault, &key)?))
    }

    pub fn seal(&self, passphrase: String) -> Result<Vec<u8>, FfiError> {
        Ok(self.read().seal(&Zeroizing::new(passphrase), KdfParams::OWASP)?)
    }

    pub fn seal_with_profile(&self, passphrase: String, profile: String) -> Result<Vec<u8>, FfiError> {
        let params = KdfParams::from_profile(&profile)?;
        Ok(self.read().seal(&Zeroizing::new(passphrase), params)?)
    }

    pub fn seal_with_key(&self, key: Vec<u8>) -> Result<Vec<u8>, FfiError> {
        let key = Zeroizing::new(key);
        Ok(self.read().seal_with_key(&key)?)
    }

    pub fn kdf_params(&self) -> Option<KdfInfo> {
        self.read().kdf_params().map(KdfInfo::from)
    }

    pub fn export_mnemonic(&self) -> String {
        self.read().phrase().to_owned()
    }

    pub fn address(&self, chain: String, account: u32, index: u32) -> Result<String, FfiError> {
        Ok(self.read().address(self::chain(chain)?, account, index)?)
    }

    pub fn sign_transaction(
        &self,
        chain: String,
        tx_json: String,
        account: u32,
        index: u32,
    ) -> Result<SignedTransaction, FfiError> {
        Ok(signed(self.read().sign_transaction(self::chain(chain)?, &json(&tx_json)?, account, index)?))
    }

    pub fn taproot_address(&self, account: u32, change: bool, index: u32) -> Result<String, FfiError> {
        Ok(self.read().taproot_address(account, change, index)?)
    }

    pub fn sign_psbt(&self, psbt: Vec<u8>) -> Result<SignedPsbt, FfiError> {
        let s = self.read().sign_psbt(&psbt)?;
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
        Ok(self.read().personal_sign(&message, account, index)?.to_vec())
    }

    pub fn sign_typed_data(&self, typed_json: String, account: u32, index: u32) -> Result<Vec<u8>, FfiError> {
        Ok(self.read().sign_typed_data(&json(&typed_json)?, account, index)?.to_vec())
    }

    pub fn review_evm_transaction(&self, tx_json: String, account: u32, index: u32) -> Result<String, FfiError> {
        Ok(self.read().review_evm_transaction(&json(&tx_json)?, account, index)?.to_json().to_string())
    }

    pub fn evm_replacement(
        &self,
        tx_json: String,
        cancel: bool,
        fees_json: Option<String>,
        account: u32,
        index: u32,
    ) -> Result<String, FfiError> {
        let fees = fees_json.map(|f| json(&f)).transpose()?;
        Ok(self.read().evm_replacement(&json(&tx_json)?, cancel, fees.as_ref(), account, index)?.to_string())
    }

    pub fn import_private_key(&self, chain: String, key: String, label: String) -> Result<Account, FfiError> {
        let key = Zeroizing::new(key);
        Ok(self.write().import_private_key(self::chain(chain)?, &key, &label)?.into())
    }

    pub fn add_watch_only(&self, chain: String, address_or_xpub: String, label: String) -> Result<Account, FfiError> {
        Ok(self.write().add_watch_only(self::chain(chain)?, &address_or_xpub, &label)?.into())
    }

    pub fn accounts(&self) -> Result<Vec<Account>, FfiError> {
        Ok(self.read().accounts()?.into_iter().map(Account::from).collect())
    }

    pub fn remove_account(&self, id: u32) -> Result<(), FfiError> {
        Ok(self.write().remove_account(id)?)
    }

    pub fn account_address(&self, id: u32, change: bool, index: u32) -> Result<String, FfiError> {
        Ok(self.read().account_address(id, change, index)?)
    }

    pub fn sign_usd_authorization(
        &self,
        request_json: String,
        now: u64,
        account: u32,
        index: u32,
    ) -> Result<String, FfiError> {
        Ok(self.read().sign_usd_authorization_json(&json(&request_json)?, now, account, index)?.to_string())
    }

    pub fn create_pay_request(&self, spec_json: String, account: u32, index: u32) -> Result<String, FfiError> {
        Ok(self.read().create_pay_request(&json(&spec_json)?, account, index)?)
    }

    pub fn sign_with_account(&self, id: u32, tx_json: String) -> Result<SignedTransaction, FfiError> {
        Ok(signed(self.read().sign_with_account(id, &json(&tx_json)?)?))
    }
}

fn json(s: &str) -> Result<serde_json::Value, FfiError> {
    serde_json::from_str(s)
        .map_err(|e| FfiError::Core { code: "invalid_json".into(), message: format!("invalid JSON: {e}") })
}
