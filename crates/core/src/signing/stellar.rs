use serde_json::Value;

use crate::address::decode_stellar;
use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::hash::sha256;
use crate::signing::{positive, Fields, Signed};

const NETWORK: &[u8] = b"Public Global Stellar Network ; September 2015";
const ENVELOPE_TX: u32 = 2;
const PRECOND_TIME: u32 = 1;
const MIN_FEE: u32 = 100;
const MIN_BALANCE: u64 = 10_000_000;

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let f = Fields::new(tx, &["to", "amount", "sequence", "fee", "validUntil", "createAccount", "memo", "memoId"])?;
    let to = decode_stellar(f.str("to")?)?;
    let amount = positive("amount", f.u64("amount")?)?;
    let create = f.bool("createAccount")?.unwrap_or(false);
    let sequence = f.u64("sequence")?.checked_add(1).filter(|s| *s <= i64::MAX as u64);
    let fee = f.u32("fee")?;
    let public = key.public();
    match () {
        _ if amount > i64::MAX as u64 => return Err(invalid("amount exceeds int64")),
        _ if fee < MIN_FEE => return Err(invalid(format!("fee {fee} below the {MIN_FEE} stroop minimum"))),
        _ if create && amount < MIN_BALANCE => return Err(invalid("createAccount below the 1 XLM base reserve")),
        _ if to == public => return Err(invalid("refusing to pay the source account")),
        _ => {}
    }
    let sequence = sequence.ok_or_else(|| invalid("sequence exhausted"))?;
    let memo = match (f.get("memo"), f.opt("memoId", Fields::u64)?) {
        (None, None) => u32be(0),
        (Some(_), None) => {
            let text = f.str("memo")?.as_bytes();
            if text.len() > 28 {
                return Err(invalid("memo exceeds 28 bytes"));
            }
            [u32be(1), opaque(text)].concat()
        }
        (None, Some(id)) => [u32be(2), id.to_be_bytes().to_vec()].concat(),
        _ => return Err(invalid("memo and memoId are mutually exclusive")),
    };
    let operation = match create {
        true => [u32be(0), u32be(0), u32be(0), to.to_vec(), amount.to_be_bytes().to_vec()].concat(),
        false => [u32be(0), u32be(1), u32be(0), to.to_vec(), u32be(0), amount.to_be_bytes().to_vec()].concat(),
    };
    let body = [
        u32be(0),
        public.to_vec(),
        u32be(fee),
        sequence.to_be_bytes().to_vec(),
        u32be(PRECOND_TIME),
        0u64.to_be_bytes().to_vec(),
        f.u64("validUntil")?.to_be_bytes().to_vec(),
        memo,
        u32be(1),
        operation,
        u32be(0),
    ]
    .concat();
    let hash = sha256(&[&sha256(NETWORK)[..], &u32be(ENVELOPE_TX), &body].concat());
    let signature = key.sign(&hash);
    let envelope = [u32be(ENVELOPE_TX), body, u32be(1), public[28..].to_vec(), opaque(&signature)].concat();
    Ok(Signed::new(envelope, hex::encode(hash)))
}

fn u32be(n: u32) -> Vec<u8> {
    n.to_be_bytes().to_vec()
}

fn opaque(b: &[u8]) -> Vec<u8> {
    [u32be(b.len() as u32), b.to_vec(), vec![0; (4 - b.len() % 4) % 4]].concat()
}
