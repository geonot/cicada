use serde_json::Value;

use crate::address::{decode_x_address, decode_xrp};
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::{hash160, sha512_half};
use crate::signing::{positive, sign_prehash, Fields, Signed};

const MAX_DROPS: u64 = 100_000_000_000_000_000;
const TF_SET_NO_RIPPLE: u32 = 0x0002_0000;
const MIN_MANTISSA: u64 = 1_000_000_000_000_000;
const MAX_MANTISSA: u64 = 9_999_999_999_999_999;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Amount {
    Drops(u64),
    Issued { value: u64, currency: [u8; 20], issuer: [u8; 20] },
}

impl Amount {
    fn encode(&self) -> Vec<u8> {
        match self {
            Amount::Drops(d) => (d | 1 << 62).to_be_bytes().to_vec(),
            Amount::Issued { value, currency, issuer } => [&value.to_be_bytes()[..], currency, issuer].concat(),
        }
    }
}

pub fn issued_value(s: &str) -> Result<u64> {
    let bad = || invalid(format!("not an XRPL decimal amount: {s}"));
    let (num, exp) = match s.split_once(['e', 'E']) {
        Some((n, e)) => (n, e.parse::<i32>().map_err(|_| bad())?),
        None => (s, 0),
    };
    let (int, frac) = num.split_once('.').unwrap_or((num, ""));
    if int.is_empty() && frac.is_empty() || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let digits = format!("{int}{frac}");
    let mut exp = exp.checked_sub(frac.len() as i32).ok_or_else(bad)?;
    let trimmed = digits.trim_start_matches('0');
    let significant = trimmed.trim_end_matches('0');
    if significant.is_empty() {
        return Ok(1 << 63);
    }
    exp += (trimmed.len() - significant.len()) as i32;
    if significant.len() > 16 {
        return Err(invalid(format!("{s} has more than 16 significant digits")));
    }
    let mut mantissa: u64 = significant.parse().map_err(|_| bad())?;
    while mantissa < MIN_MANTISSA {
        mantissa *= 10;
        exp -= 1;
    }
    debug_assert!(mantissa <= MAX_MANTISSA);
    if !(-96..=80).contains(&exp) {
        return Err(invalid(format!("{s} is outside the XRPL issued-amount range")));
    }
    Ok(1 << 63 | 1 << 62 | ((exp + 97) as u64) << 54 | mantissa)
}

fn currency(code: &str) -> Result<[u8; 20]> {
    let mut out = [0u8; 20];
    match code.len() {
        3 if code.bytes().all(|b| b.is_ascii_alphanumeric() || b"?!@#$%^&*<>(){}[]|".contains(&b)) => {
            if code == "XRP" {
                return Err(invalid("XRP is not an issued currency"));
            }
            out[12..15].copy_from_slice(code.as_bytes());
        }
        40 => {
            hex::decode_to_slice(code, &mut out).map_err(|_| invalid(format!("bad currency hex: {code}")))?;
            if out[0] == 0 {
                return Err(invalid("40-hex currency codes must not start with 0x00"));
            }
        }
        _ => return Err(invalid(format!("currency must be a 3-character code or 40 hex: {code}"))),
    }
    Ok(out)
}

fn issued(v: &Value, account: &[u8; 20], allow_zero: bool) -> Result<Amount> {
    let f = Fields::new(v, &["currency", "issuer", "value"])?;
    let issuer = decode_xrp(f.str("issuer")?)?;
    if issuer == *account {
        return Err(invalid("refusing an issued amount whose issuer is this account"));
    }
    let value = issued_value(f.str("value")?)?;
    if value == 1 << 63 && !allow_zero {
        return Err(invalid("issued amount must be positive"));
    }
    Ok(Amount::Issued { value, currency: currency(f.str("currency")?)?, issuer })
}

fn drops(f: &Fields, k: &str) -> Result<u64> {
    let n = positive(k, f.u64(k)?)?;
    match n <= MAX_DROPS {
        true => Ok(n),
        false => Err(invalid(format!("{k} exceeds the XRP supply"))),
    }
}

fn uint32(field: u8, n: u32) -> Vec<u8> {
    match field {
        0..=15 => [&[0x20 | field][..], &n.to_be_bytes()].concat(),
        _ => [&[0x20, field][..], &n.to_be_bytes()].concat(),
    }
}

pub fn sign(tx: &Value, key: &SecpKey) -> Result<Signed> {
    let trust = tx.get("type").and_then(Value::as_str) == Some("TrustSet");
    let allowed: &[&str] = match trust {
        true => &["type", "limit", "noRipple", "fee", "sequence", "lastLedgerSequence"],
        false => &["type", "to", "amount", "fee", "sequence", "lastLedgerSequence", "destinationTag"],
    };
    let f = Fields::new(tx, allowed)?;
    if let Some(t) = f.opt("type", Fields::str)? {
        if t != "Payment" && t != "TrustSet" {
            return Err(invalid(format!("unsupported XRPL transaction type {t}")));
        }
    }
    let public = key.public_compressed();
    let account = hash160(&public);
    let fee = drops(&f, "fee")?;
    let (sequence, last) = (f.u32("sequence")?, f.u32("lastLedgerSequence")?);

    let (kind, flags, tag, amount_field, destination) = match trust {
        true => {
            let limit = issued(f.req("limit")?, &account, true)?;
            let flags = match f.bool("noRipple")?.unwrap_or(true) {
                true => TF_SET_NO_RIPPLE,
                false => 0,
            };
            (20u16, flags, None, [&[0x63][..], &limit.encode()].concat(), None)
        }
        false => {
            let to = f.str("to")?;
            let explicit = f.opt("destinationTag", Fields::u32)?;
            let (destination, tag) = match to.starts_with('X') {
                true => {
                    let (d, embedded) = decode_x_address(to)?;
                    if let (Some(a), Some(b)) = (embedded, explicit) {
                        if a != b {
                            return Err(invalid(format!("X-address tag {a} conflicts with destinationTag {b}")));
                        }
                    }
                    (d, embedded.or(explicit))
                }
                false => (decode_xrp(to)?, explicit),
            };
            if destination == account {
                return Err(invalid("refusing to pay the source account"));
            }
            let amount = match f.req("amount")? {
                v @ Value::Object(_) => issued(v, &account, false)?,
                _ => Amount::Drops(drops(&f, "amount")?),
            };
            (0u16, 0, tag, [&[0x61][..], &amount.encode()].concat(), Some(destination))
        }
    };

    let serialize = |signature: Option<&[u8]>| {
        [
            &[&[0x12][..], &kind.to_be_bytes()].concat()[..],
            &uint32(2, flags),
            &uint32(4, sequence),
            &tag.map(|t| uint32(14, t)).unwrap_or_default(),
            &uint32(27, last),
            &amount_field,
            &[&[0x68][..], &Amount::Drops(fee).encode()].concat(),
            &[&[0x73, 33][..], &public].concat(),
            &signature.map(|s| [&[0x74, s.len() as u8][..], s].concat()).unwrap_or_default(),
            &[&[0x81, 20][..], &account].concat(),
            &destination.map(|d| [&[0x83, 20][..], &d].concat()).unwrap_or_default(),
        ]
        .concat()
    };
    let signature = sign_prehash(key, &sha512_half(&[b"STX\0", &serialize(None)[..]].concat())).der();
    let raw = serialize(Some(&signature));
    let id = hex::encode_upper(sha512_half(&[b"TXN\0", &raw[..]].concat()));
    Ok(Signed::new(raw, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issued_value_encoding() {
        assert_eq!(issued_value("0").unwrap(), 0x8000_0000_0000_0000);
        assert_eq!(issued_value("0.000").unwrap(), 0x8000_0000_0000_0000);
        assert_eq!(issued_value("1").unwrap(), 0xd483_8d7e_a4c6_8000);
        assert_eq!(issued_value("1.0").unwrap(), issued_value("10e-1").unwrap());
        assert_eq!(issued_value("0001").unwrap(), issued_value("1").unwrap());
        assert!(issued_value("1.00000000000000001").is_err());
        assert!(issued_value("9999999999999999e80").is_ok());
        assert!(issued_value("1e95").is_ok());
        assert!(issued_value("1e96").is_err());
        assert!(issued_value("1e-81").is_ok());
        assert!(issued_value("1e-82").is_err());
        for bad in ["", ".", "-1", "1.2.3", "abc", "1e", "+1", " 1"] {
            assert!(issued_value(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn currency_codes() {
        assert_eq!(&currency("USD").unwrap()[12..15], b"USD");
        assert!(currency("XRP").is_err());
        assert!(currency("US").is_err());
        assert!(currency(&"00".repeat(20)).is_err());
        assert_eq!(currency(&"AB".repeat(20)).unwrap(), [0xab; 20]);
    }
}
