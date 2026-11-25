//! wasm-bindgen surface for the MV3 extension's service worker.
//!
//! This mirrors the UniFFI surface but in the shape JavaScript expects. Two
//! constraints specific to the browser drove the design:
//!
//!  * A Chrome MV3 service worker **can be terminated after 30 s idle**, so a
//!    session must never be assumed to stay alive in worker global scope. The
//!    JS wrapper is expected to keep the sealed vault and re-open it per
//!    interaction. Nothing here holds implicit global state.
//!  * `getrandom` cannot discover entropy on `wasm32-unknown-unknown`; it is
//!    wired to `crypto.getRandomValues` through the `js` feature. Without that
//!    the whole crate panics on first mnemonic generation.
//!
//! Secrets cross this boundary only as the mnemonic during explicit
//! create/backup, and never as a derived private key.

use wasm_bindgen::prelude::*;
use zeroize::Zeroizing;

use cicada_core::signing::evm::{self, Address, Eip1559Tx, LegacyTx};
use cicada_core::vault::{self, KdfParams};
use cicada_core::{address, derivation, Chain};
use cicada_core::seed::{Mnemonic, Seed};

/// Error type exposed to JS. wasm-bindgen converts `Result<_, JsValue>` into a
/// thrown exception, which the extension catches and renders.
fn err(msg: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&msg.to_string())
}

fn chain_of(id: &str) -> Result<Chain, JsValue> {
    Chain::from_id(id).ok_or_else(|| err(format!("unknown chain id: {id}")))
}

/// A wallet session held for the lifetime of one JS object.
///
/// The extension should drop this as soon as the user's interaction completes;
/// it is cheap to re-create from the sealed vault on the next message.
#[wasm_bindgen]
pub struct WasmWallet {
    seed: Seed,
    phrase: Zeroizing<String>,
}

#[wasm_bindgen]
impl WasmWallet {
    /// Generate a fresh wallet. Returns the object; inspect `mnemonic()` for
    /// the backup phrase the user must record.
    pub fn create(word_count: u32) -> Result<WasmWallet, JsValue> {
        let count = match word_count {
            12 | 15 | 18 | 21 | 24 => word_count as usize,
            _ => return Err(err(format!("unsupported word count {word_count}"))),
        };
        let m = Mnemonic::generate(count).map_err(err)?;
        let seed = Seed::from_mnemonic(&m, "");
        Ok(WasmWallet {
            seed,
            phrase: Zeroizing::new(m.phrase().to_string()),
        })
    }

    /// Restore from an existing phrase and optional BIP-39 passphrase.
    pub fn restore(phrase: &str, passphrase: &str) -> Result<WasmWallet, JsValue> {
        let m = Mnemonic::parse(phrase).map_err(err)?;
        let seed = Seed::from_mnemonic(&m, passphrase);
        Ok(WasmWallet {
            seed,
            phrase: Zeroizing::new(m.phrase().to_string()),
        })
    }

    /// The mnemonic, for the explicit backup screen only.
    pub fn mnemonic(&self) -> String {
        self.phrase.as_str().to_string()
    }

    /// Derive an address for a chain id at (account, index).
    pub fn address(&self, chain: &str, account: u32, index: u32) -> Result<String, JsValue> {
        let c = chain_of(chain)?;
        let path = c.address_path(account, index);
        match c.curve() {
            cicada_core::Curve::Secp256k1 => {
                let key = derivation::derive_secp(&self.seed, &path).map_err(err)?;
                let addr = match c {
                    Chain::Ethereum => address::ethereum(&key),
                    Chain::Bitcoin => address::segwit_v0(&key, "bc").map_err(err)?,
                    Chain::Litecoin => address::segwit_v0(&key, "ltc").map_err(err)?,
                    Chain::BitcoinCash => address::bitcoin_cash(&key).map_err(err)?,
                    Chain::Dogecoin => address::dogecoin_p2pkh(&key),
                    Chain::Tron => address::tron(&key),
                    Chain::Xrp => address::xrp(&key).map_err(err)?,
                    other => return Err(err(format!("no encoder for {other:?}"))),
                };
                Ok(addr)
            }
            cicada_core::Curve::Ed25519 => {
                let key = derivation::derive_ed(&self.seed, &path).map_err(err)?;
                let addr = match c {
                    Chain::Solana => address::solana(&key),
                    Chain::Stellar => address::stellar(&key),
                    Chain::Sui => address::sui(&key),
                    Chain::Aptos => address::aptos(&key),
                    Chain::Near => address::near(&key),
                    Chain::Ton => address::ton(&key),
                    other => return Err(err(format!("no encoder for {other:?}"))),
                };
                Ok(addr)
            }
        }
    }

    /// Seal this wallet into an encrypted blob (Argon2id + XChaCha20-Poly1305).
    pub fn seal(&self, passphrase: &str) -> Result<Vec<u8>, JsValue> {
        vault::seal(self.phrase.as_bytes(), passphrase, KdfParams::mobile()).map_err(err)
    }

    /// Open a sealed blob. Static constructor; the JS side re-opens per
    /// interaction rather than holding a session in a worker that may die.
    pub fn open(blob: &[u8], passphrase: &str) -> Result<WasmWallet, JsValue> {
        let (secret, _params) = vault::open(blob, passphrase).map_err(err)?;
        let phrase = secret.as_str().map_err(err)?;
        let m = Mnemonic::parse(phrase).map_err(err)?;
        let seed = Seed::from_mnemonic(&m, "");
        Ok(WasmWallet {
            seed,
            phrase: Zeroizing::new(m.phrase().to_string()),
        })
    }

    /// EIP-191 `personal_sign`. Returns 65 bytes r||s||v as hex, which is what
    /// JSON-RPC `eth_sign`-style callers expect.
    pub fn personal_sign(&self, message: &[u8], account: u32, index: u32) -> Result<String, JsValue> {
        let key = self.evm_key(account, index)?;
        let sig = evm::personal_sign(message, &key).map_err(err)?;
        let mut out = Vec::with_capacity(65);
        out.extend_from_slice(&sig.r);
        out.extend_from_slice(&sig.s);
        out.push(27 + sig.recovery_id);
        Ok(hex::encode(out))
    }

    /// EIP-712: sign a caller-supplied digest. The *hashing* of typed data is
    /// done in JS by the provider shim (it needs the full type tree), so this
    /// only ever sees a 32-byte digest.
    pub fn sign_digest(&self, digest_hex: &str, account: u32, index: u32) -> Result<String, JsValue> {
        let bytes = hex::decode(digest_hex.trim_start_matches("0x"))
            .map_err(|_| err("invalid digest hex"))?;
        if bytes.len() != 32 {
            return Err(err("digest must be 32 bytes"));
        }
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&bytes);
        let key = self.evm_key(account, index)?;
        let sig = evm::sign_hash(&digest, &key).map_err(err)?;
        let mut out = Vec::with_capacity(65);
        out.extend_from_slice(&sig.r);
        out.extend_from_slice(&sig.s);
        out.push(27 + sig.recovery_id);
        Ok(hex::encode(out))
    }

    /// Sign an EIP-1559 transaction; returns raw bytes as hex.
    ///
    /// Every numeric argument is a decimal string. That is not stylistic:
    /// wasm-bindgen maps `u64` to JS `BigInt`, so a caller writing the natural
    /// `sign_eip1559(1, ...)` throws `Cannot convert 1 to a BigInt`. Strings
    /// keep the JS API uniform and avoid the 2^53 precision cliff entirely.
    #[allow(clippy::too_many_arguments)]
    pub fn sign_eip1559(
        &self,
        chain_id: &str,
        nonce: &str,
        max_priority_fee_per_gas: &str,
        max_fee_per_gas: &str,
        gas_limit: &str,
        to: &str,
        value: &str,
        data_hex: &str,
        account: u32,
        index: u32,
    ) -> Result<String, JsValue> {
        let key = self.evm_key(account, index)?;
        let tx = Eip1559Tx {
            chain_id: parse_u64(chain_id, "chainId")?,
            nonce: parse_u128(nonce, "nonce")?,
            max_priority_fee_per_gas: parse_u128(max_priority_fee_per_gas, "maxPriorityFeePerGas")?,
            max_fee_per_gas: parse_u128(max_fee_per_gas, "maxFeePerGas")?,
            gas_limit: parse_u128(gas_limit, "gasLimit")?,
            to: Some(Address::from_hex(to).map_err(err)?),
            value: parse_u128(value, "value")?,
            data: hex::decode(data_hex.trim_start_matches("0x"))
                .map_err(|_| err("invalid data hex"))?,
        };
        let raw = evm::sign_eip1559(&tx, &key).map_err(err)?;
        Ok(hex::encode(raw))
    }

    /// Sign a legacy EIP-155 transaction; returns raw bytes as hex.
    #[allow(clippy::too_many_arguments)]
    pub fn sign_legacy(
        &self,
        chain_id: &str,
        nonce: &str,
        gas_price: &str,
        gas_limit: &str,
        to: &str,
        value: &str,
        data_hex: &str,
        account: u32,
        index: u32,
    ) -> Result<String, JsValue> {
        let key = self.evm_key(account, index)?;
        let tx = LegacyTx {
            chain_id: parse_u64(chain_id, "chainId")?,
            nonce: parse_u128(nonce, "nonce")?,
            gas_price: parse_u128(gas_price, "gasPrice")?,
            gas_limit: parse_u128(gas_limit, "gasLimit")?,
            to: Some(Address::from_hex(to).map_err(err)?),
            value: parse_u128(value, "value")?,
            data: hex::decode(data_hex.trim_start_matches("0x"))
                .map_err(|_| err("invalid data hex"))?,
        };
        let raw = evm::sign_legacy_155(&tx, &key).map_err(err)?;
        Ok(hex::encode(raw))
    }

    fn evm_key(&self, account: u32, index: u32) -> Result<derivation::SecpKey, JsValue> {
        let path = Chain::Ethereum.address_path(account, index);
        derivation::derive_secp(&self.seed, &path).map_err(err)
    }
}

fn parse_u128(s: &str, field: &str) -> Result<u128, JsValue> {
    s.parse::<u128>()
        .map_err(|_| err(format!("invalid decimal integer for {field}: {s}")))
}

fn parse_u64(s: &str, field: &str) -> Result<u64, JsValue> {
    s.parse::<u64>()
        .map_err(|_| err(format!("invalid decimal integer for {field}: {s}")))
}

/// The chain ids this build can derive for.
///
/// Returns a real `Vec<String>` (a JS array), not a hand-built JSON string —
/// hand-built JSON in an FFI surface is a parsing bug waiting to happen and
/// forces every caller to `JSON.parse` something the binding layer could have
/// typed for them.
#[wasm_bindgen]
pub fn supported_chain_ids() -> Vec<String> {
    [
        "btc", "bch", "ltc", "doge", "eth", "trx", "xrp", "sol", "xlm", "sui", "apt", "near",
        "ton",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Library version, useful for cache-busting the extension bundle.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
