use serde_json::Value;

use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::hash::sha256;
use crate::signing::{base58, positive, Fields, Signed};

const ED25519: u8 = 0;
const TRANSFER: u8 = 3;

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let f = Fields::new(tx, &["to", "amount", "nonce", "blockHash"])?;
    let receiver = account_id(f.str("to")?)?;
    let amount = positive("amount", f.u128("amount")?)?;
    let nonce = positive("nonce", f.u64("nonce")?)?;
    let block = base58::<32>("blockHash", f.str("blockHash")?)?;
    let public = key.public();
    let body = [
        string(&hex::encode(public)),
        vec![ED25519],
        public.to_vec(),
        nonce.to_le_bytes().to_vec(),
        string(receiver),
        block.to_vec(),
        1u32.to_le_bytes().to_vec(),
        vec![TRANSFER],
        amount.to_le_bytes().to_vec(),
    ]
    .concat();
    let hash = sha256(&body);
    let signature = key.sign(&hash);
    Ok(Signed::new([body, vec![ED25519], signature.to_vec()].concat(), bs58::encode(hash).into_string()))
}

pub(crate) fn account_id(s: &str) -> Result<&str> {
    let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    match (2..=64).contains(&s.len()) && s.split('.').all(|part| part.split(['-', '_']).all(word)) {
        true => Ok(s),
        false => Err(invalid(format!("not a NEAR account id: {s}"))),
    }
}

fn string(s: &str) -> Vec<u8> {
    [&(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_id_rules() {
        for ok in ["aa", "cicada.near", "a-b_c.d", "0x1234", &"f".repeat(64)] {
            assert!(account_id(ok).is_ok(), "{ok}");
        }
        for bad in ["a", "A.near", "a..near", ".near", "near.", "a--b", "a_-b", "-a", &"f".repeat(65), "ü.near"] {
            assert!(account_id(bad).is_err(), "{bad}");
        }
    }
}
