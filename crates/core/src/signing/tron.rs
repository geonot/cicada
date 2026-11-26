use serde_json::Value;

use crate::address::decode_tron;
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::{keccak256, sha256};
use crate::signing::{hex_fixed, positive, sign_prehash, Fields, Signed};

const TRANSFER: u64 = 1;
const TRIGGER_SMART_CONTRACT: u64 = 31;
const MAX_VALIDITY_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_FEE_LIMIT: u64 = 15_000_000_000;

pub fn sign(tx: &Value, key: &SecpKey) -> Result<Signed> {
    let f = Fields::new(
        tx,
        &["to", "token", "amount", "feeLimit", "refBlockBytes", "refBlockHash", "expiration", "timestamp"],
    )?;
    let owner = [&[0x41][..], &keccak256(&key.public_uncompressed()[1..])[12..]].concat();
    let to = decode_tron(f.str("to")?)?;
    if to[..] == owner[..] {
        return Err(invalid("refusing to pay the source account"));
    }
    let amount = positive("amount", f.u64("amount")?)?;
    let (timestamp, expiration) = (f.u64("timestamp")?, f.u64("expiration")?);
    if expiration <= timestamp || expiration - timestamp > MAX_VALIDITY_MS {
        return Err(invalid("expiration must be within 24h after timestamp"));
    }
    let contract = match (f.opt("token", Fields::str)?, f.opt("feeLimit", Fields::u64)?) {
        (None, None) => {
            if amount > i64::MAX as u64 {
                return Err(invalid("amount exceeds int64"));
            }
            any(TRANSFER, "TransferContract", &[bytes(1, &owner), bytes(2, &to), varint(3, amount)].concat())
        }
        (Some(token), Some(limit)) if (1..=MAX_FEE_LIMIT).contains(&limit) => {
            let token = decode_tron(token)?;
            let mut call = [0xa9, 0x05, 0x9c, 0xbb].to_vec();
            call.extend([&[0u8; 12][..], &to[1..], &[0u8; 24], &amount.to_be_bytes()].concat());
            any(
                TRIGGER_SMART_CONTRACT,
                "TriggerSmartContract",
                &[bytes(1, &owner), bytes(2, &token), bytes(4, &call)].concat(),
            )
        }
        (Some(_), _) => return Err(invalid(format!("token transfers need feeLimit in 1..={MAX_FEE_LIMIT}"))),
        (None, Some(_)) => return Err(invalid("feeLimit without token")),
    };
    let raw = [
        bytes(1, &hex_fixed::<2>("refBlockBytes", f.str("refBlockBytes")?)?),
        bytes(4, &hex_fixed::<8>("refBlockHash", f.str("refBlockHash")?)?),
        varint(8, expiration),
        bytes(11, &contract),
        varint(14, timestamp),
        f.opt("feeLimit", Fields::u64)?.map(|l| varint(18, l)).unwrap_or_default(),
    ]
    .concat();
    let id = sha256(&raw);
    let sig = sign_prehash(key, &id).rsv();
    Ok(Signed::new([bytes(1, &raw), bytes(2, &sig)].concat(), hex::encode(id)))
}

fn any(kind: u64, name: &str, value: &[u8]) -> Vec<u8> {
    let url = format!("type.googleapis.com/protocol.{name}");
    [varint(1, kind), bytes(2, &[bytes(1, url.as_bytes()), bytes(2, value)].concat())].concat()
}

fn leb(mut n: u64) -> Vec<u8> {
    let mut out = vec![];
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    [out, vec![n as u8]].concat()
}

fn varint(field: u64, n: u64) -> Vec<u8> {
    [leb(field << 3), leb(n)].concat()
}

fn bytes(field: u64, b: &[u8]) -> Vec<u8> {
    [leb(field << 3 | 2), leb(b.len() as u64), b.to_vec()].concat()
}
