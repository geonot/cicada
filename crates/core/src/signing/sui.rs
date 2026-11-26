use serde_json::Value;

use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::hash::blake2b256;
use crate::signing::{base58, hex_fixed, positive, uleb, Fields, Signed};

const MAX_GAS_COINS: usize = 256;

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let f = Fields::new(tx, &["to", "amount", "gasPrice", "gasBudget", "gasPayment"])?;
    let to = address(f.str("to")?)?;
    let public = key.public();
    let sender = blake2b256(&[&[0][..], &public].concat());
    let coins = f.req("gasPayment")?.as_array().filter(|c| (1..=MAX_GAS_COINS).contains(&c.len()));
    let coins = coins.ok_or_else(|| invalid(format!("gasPayment must hold 1..={MAX_GAS_COINS} coins")))?;
    let mut payment = uleb(coins.len() as u64);
    let mut seen = vec![];
    for c in coins {
        let c = Fields::new(c, &["objectId", "version", "digest"])?;
        let id = address(c.str("objectId")?)?;
        if seen.contains(&id) {
            return Err(invalid("duplicate gas coin"));
        }
        seen.push(id);
        payment.extend(
            [&id[..], &c.u64("version")?.to_le_bytes(), &[32], &base58::<32>("digest", c.str("digest")?)?].concat(),
        );
    }
    let data = [
        &[0, 0, 2][..],
        &[0, 8],
        &positive("amount", f.u64("amount")?)?.to_le_bytes(),
        &[0, 32],
        &to,
        &[2, 2, 0, 1, 1, 0, 0, 1, 1, 3, 0, 0, 0, 0, 1, 1, 0],
        &sender,
        &payment,
        &sender,
        &positive("gasPrice", f.u64("gasPrice")?)?.to_le_bytes(),
        &positive("gasBudget", f.u64("gasBudget")?)?.to_le_bytes(),
        &[0],
    ]
    .concat();
    let signature = key.sign(&blake2b256(&[&[0, 0, 0][..], &data].concat()));
    let id = bs58::encode(blake2b256(&[&b"TransactionData::"[..], &data].concat())).into_string();
    Ok(Signed { signature: Some([&[0][..], &signature, &public].concat()), ..Signed::new(data, id) })
}

pub(crate) fn address(s: &str) -> Result<[u8; 32]> {
    match s.strip_prefix("0x").filter(|h| h.len() == 64) {
        Some(_) => hex_fixed("Sui address", s),
        None => Err(invalid(format!("Sui addresses are 0x + 64 hex: {s}"))),
    }
}
