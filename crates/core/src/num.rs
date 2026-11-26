use serde_json::Value;

use crate::error::{invalid, Result};

pub type U256 = [u8; 32];

pub fn hex_bytes(s: &str) -> Result<Vec<u8>> {
    let digits = strip_0x(s).ok_or_else(|| invalid(format!("expected 0x-prefixed hex: {s}")))?;
    hex::decode(digits).map_err(|_| invalid(format!("bad hex: {s}")))
}

pub fn uint(v: &Value, bits: usize) -> Result<U256> {
    let (neg, m) = magnitude(v)?;
    if neg || high_bits(&m, bits).any(|b| b) {
        return Err(invalid(format!("{v} out of range for uint{bits}")));
    }
    Ok(m)
}

pub fn int(v: &Value, bits: usize) -> Result<U256> {
    let (neg, m) = magnitude(v)?;
    let tc = if neg { negate(m) } else { m };
    if high_bits(&tc, bits - 1).any(|b| b != neg) {
        return Err(invalid(format!("{v} out of range for int{bits}")));
    }
    Ok(tc)
}

pub fn u128(v: &Value) -> Result<u128> {
    Ok(u128::from_be_bytes(uint(v, 128)?[16..].try_into().unwrap()))
}

pub fn u64(v: &Value) -> Result<u64> {
    Ok(u64::from_be_bytes(uint(v, 64)?[24..].try_into().unwrap()))
}

fn strip_0x(s: &str) -> Option<&str> {
    s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
}

fn magnitude(v: &Value) -> Result<(bool, U256)> {
    let bad = || invalid(format!("not an integer: {v}"));
    let widen = |n: u128| {
        let mut out = [0u8; 32];
        out[16..].copy_from_slice(&n.to_be_bytes());
        out
    };
    if let Some(n) = v.as_u64() {
        return Ok((false, widen(n.into())));
    }
    if let Some(n) = v.as_i64() {
        return Ok((true, widen(n.unsigned_abs().into())));
    }
    let s = v.as_str().ok_or_else(bad)?.trim();
    let (neg, s) = s.strip_prefix('-').map_or((false, s), |t| (true, t));
    let mut out = [0u8; 32];
    match strip_0x(s) {
        Some(h) => {
            let h = h.trim_start_matches('0');
            if s.len() == 2 || h.len() > 64 {
                return Err(bad());
            }
            hex::decode_to_slice(format!("{h:0>64}"), &mut out).map_err(|_| bad())?;
        }
        None => {
            if s.is_empty() || !s.bytes().all(|d| d.is_ascii_digit()) {
                return Err(bad());
            }
            for d in s.bytes() {
                let mut carry = u32::from(d - b'0');
                for b in out.iter_mut().rev() {
                    let x = u32::from(*b) * 10 + carry;
                    *b = x as u8;
                    carry = x >> 8;
                }
                if carry != 0 {
                    return Err(bad());
                }
            }
        }
    }
    Ok((neg && out != [0; 32], out))
}

fn high_bits(v: &U256, from: usize) -> impl Iterator<Item = bool> + '_ {
    (from..256).map(move |i| v[31 - i / 8] >> (i % 8) & 1 == 1)
}

fn negate(mut m: U256) -> U256 {
    let mut carry = true;
    for b in m.iter_mut().rev() {
        (*b, carry) = (!*b).overflowing_add(carry as u8);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_every_notation() {
        for v in [json!(255), json!("255"), json!("0xff"), json!("0x00ff"), json!(" 0XFF ")] {
            assert_eq!(u64(&v).unwrap(), 255, "{v}");
        }
        assert_eq!(u64(&json!("0x0")).unwrap(), 0);
        assert_eq!(u64(&json!("-0")).unwrap(), 0);
    }

    #[test]
    fn rejects_garbage_and_lossy_values() {
        for v in [json!("0x"), json!(""), json!("12a"), json!(1.5), json!(null), json!("-1"), json!(-1)] {
            assert!(u64(&v).is_err(), "{v}");
        }
        assert!(u64(&json!("18446744073709551616")).is_err());
        assert!(uint(&json!(format!("0x1{}", "0".repeat(64))), 256).is_err());
    }

    #[test]
    fn signed_bounds_are_exact() {
        assert_eq!(int(&json!(-1), 8).unwrap(), [0xff; 32]);
        assert!(int(&json!(-128), 8).is_ok());
        assert!(int(&json!(-129), 8).is_err());
        assert!(int(&json!(127), 8).is_ok());
        assert!(int(&json!(128), 8).is_err());
        let min = format!("-0x8{}", "0".repeat(63));
        assert_eq!(int(&json!(min), 256).unwrap()[0], 0x80);
        assert!(int(&json!(format!("-0x8{}1", "0".repeat(62))), 256).is_err());
    }
}
