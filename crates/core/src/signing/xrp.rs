use serde_json::Value;

use crate::address::decode_xrp;
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::{hash160, sha512_half};
use crate::signing::{positive, sign_prehash, Fields, Signed};

const MAX_DROPS: u64 = 100_000_000_000_000_000;

pub fn sign(tx: &Value, key: &SecpKey) -> Result<Signed> {
    let f = Fields::new(tx, &["to", "amount", "fee", "sequence", "lastLedgerSequence", "destinationTag"])?;
    let drops = |k: &str| {
        let n = positive(k, f.u64(k)?)?;
        match n <= MAX_DROPS {
            true => Ok(n),
            false => Err(invalid(format!("{k} exceeds the XRP supply"))),
        }
    };
    let destination = decode_xrp(f.str("to")?)?;
    let public = key.public_compressed();
    let account = hash160(&public);
    if destination == account {
        return Err(invalid("refusing to pay the source account"));
    }
    let (amount, fee) = (drops("amount")?, drops("fee")?);
    let (sequence, last) = (f.u32("sequence")?, f.u32("lastLedgerSequence")?);
    let tag = f.opt("destinationTag", Fields::u32)?;

    let serialize = |signature: Option<&[u8]>| {
        [
            &[0x12, 0, 0][..],
            &[0x22, 0, 0, 0, 0],
            &[&[0x24][..], &sequence.to_be_bytes()].concat(),
            &tag.map(|t| [&[0x2e][..], &t.to_be_bytes()].concat()).unwrap_or_default(),
            &[&[0x20, 0x1b][..], &last.to_be_bytes()].concat(),
            &[&[0x61][..], &(amount | 1 << 62).to_be_bytes()].concat(),
            &[&[0x68][..], &(fee | 1 << 62).to_be_bytes()].concat(),
            &[&[0x73, 33][..], &public].concat(),
            &signature.map(|s| [&[0x74, s.len() as u8][..], s].concat()).unwrap_or_default(),
            &[&[0x81, 20][..], &account].concat(),
            &[&[0x83, 20][..], &destination].concat(),
        ]
        .concat()
    };
    let signature = sign_prehash(key, &sha512_half(&[b"STX\0", &serialize(None)[..]].concat())).der();
    let raw = serialize(Some(&signature));
    let id = hex::encode_upper(sha512_half(&[b"TXN\0", &raw[..]].concat()));
    Ok(Signed::new(raw, id))
}
