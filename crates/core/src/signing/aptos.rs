use serde_json::Value;

use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::hash::sha3_256;
use crate::signing::{positive, uleb, Fields, Signed};

const ENTRY_FUNCTION: u8 = 2;
const ED25519: u8 = 0;
const USER_TRANSACTION: u8 = 0;

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let f =
        Fields::new(tx, &["to", "amount", "sequenceNumber", "maxGasAmount", "gasUnitPrice", "expiration", "chainId"])?;
    let to = address(f.str("to")?)?;
    let chain_id = u8::try_from(positive("chainId", f.u64("chainId")?)?).map_err(|_| invalid("chainId exceeds u8"))?;
    let public = key.public();
    let mut framework = [0u8; 32];
    framework[31] = 1;
    let raw = [
        &sha3_256(&[&public[..], &[ED25519]].concat())[..],
        &f.u64("sequenceNumber")?.to_le_bytes(),
        &[ENTRY_FUNCTION],
        &framework,
        &string("aptos_account"),
        &string("transfer"),
        &uleb(0),
        &uleb(2),
        &uleb(32),
        &to,
        &uleb(8),
        &positive("amount", f.u64("amount")?)?.to_le_bytes(),
        &positive("maxGasAmount", f.u64("maxGasAmount")?)?.to_le_bytes(),
        &positive("gasUnitPrice", f.u64("gasUnitPrice")?)?.to_le_bytes(),
        &positive("expiration", f.u64("expiration")?)?.to_le_bytes(),
        &[chain_id],
    ]
    .concat();
    let signature = key.sign(&[&sha3_256(b"APTOS::RawTransaction")[..], &raw].concat());
    let signed = [&raw[..], &[ED25519], &uleb(32), &public, &uleb(64), &signature].concat();
    let id = sha3_256(&[&sha3_256(b"APTOS::Transaction")[..], &[USER_TRANSACTION], &signed].concat());
    Ok(Signed::new(signed, format!("0x{}", hex::encode(id))))
}

pub(crate) fn address(s: &str) -> Result<[u8; 32]> {
    let bad = || invalid(format!("not an Aptos address: {s}"));
    let digits = s.strip_prefix("0x").ok_or_else(bad)?;
    if digits.len() != 64 && digits.len() != 1 {
        return Err(bad());
    }
    let mut out = [0u8; 32];
    hex::decode_to_slice(format!("{digits:0>64}"), &mut out).map_err(|_| bad())?;
    Ok(out)
}

fn string(s: &str) -> Vec<u8> {
    [uleb(s.len() as u64), s.as_bytes().to_vec()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_forms() {
        assert_eq!(address("0x1").unwrap()[31], 1);
        assert_eq!(address(&format!("0x{}", "ab".repeat(32))).unwrap(), [0xab; 32]);
        for bad in ["1", "0x", "0x01", "0xg", &format!("0x{}", "ab".repeat(31))] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
