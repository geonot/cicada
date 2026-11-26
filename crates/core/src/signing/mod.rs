pub mod aptos;
pub mod eip712;
pub mod evm;
pub mod near;
pub mod psbt;
pub mod solana;
pub mod stellar;
pub mod sui;
pub mod taproot;
pub mod ton;
pub mod tron;
pub mod utxo;
pub mod xrp;

use serde_json::{Map, Value};

use crate::derivation::SecpKey;
use crate::error::{invalid, Error, Result};
use crate::num;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub raw: Vec<u8>,
    pub id: String,
    pub signature: Option<Vec<u8>>,
    pub vsize: Option<u64>,
}

impl Signed {
    pub(crate) fn new(raw: Vec<u8>, id: String) -> Self {
        Signed { raw, id, signature: None, vsize: None }
    }
}

pub(crate) struct Fields<'a>(&'a Map<String, Value>);

impl<'a> Fields<'a> {
    pub fn new(v: &'a Value, allowed: &[&str]) -> Result<Self> {
        let m = v.as_object().ok_or_else(|| invalid(format!("expected an object, got {v}")))?;
        match m.keys().find(|k| !allowed.contains(&k.as_str())) {
            Some(k) => Err(invalid(format!("unexpected field {k}"))),
            None => Ok(Fields(m)),
        }
    }

    pub fn get(&self, k: &str) -> Option<&'a Value> {
        self.0.get(k).filter(|v| !v.is_null())
    }

    pub fn req(&self, k: &str) -> Result<&'a Value> {
        self.get(k).ok_or_else(|| invalid(format!("missing {k}")))
    }

    pub fn str(&self, k: &str) -> Result<&'a str> {
        self.req(k)?.as_str().ok_or_else(|| invalid(format!("{k} must be a string")))
    }

    pub fn bool(&self, k: &str) -> Result<Option<bool>> {
        self.get(k).map(|v| v.as_bool().ok_or_else(|| invalid(format!("{k} must be a boolean")))).transpose()
    }

    pub fn u128(&self, k: &str) -> Result<u128> {
        num::u128(self.req(k)?).map_err(|e| context(k, e))
    }

    pub fn u64(&self, k: &str) -> Result<u64> {
        num::u64(self.req(k)?).map_err(|e| context(k, e))
    }

    pub fn u32(&self, k: &str) -> Result<u32> {
        u32::try_from(self.u64(k)?).map_err(|_| invalid(format!("{k} exceeds u32")))
    }

    pub fn opt<T>(&self, k: &str, read: impl FnOnce(&Self, &str) -> Result<T>) -> Result<Option<T>> {
        self.get(k).map(|_| read(self, k)).transpose()
    }
}

fn context(k: &str, e: Error) -> Error {
    match e {
        Error::Invalid(m) => invalid(format!("{k}: {m}")),
        e => e,
    }
}

pub(crate) fn positive<T: PartialOrd + Default + std::fmt::Display>(what: &str, n: T) -> Result<T> {
    match n > T::default() {
        true => Ok(n),
        false => Err(invalid(format!("{what} must be positive, got {n}"))),
    }
}

pub(crate) fn fixed<const N: usize>(what: &str, b: Vec<u8>) -> Result<[u8; N]> {
    let len = b.len();
    b.try_into().map_err(|_| invalid(format!("{what} must be {N} bytes, got {len}")))
}

pub(crate) fn base58<const N: usize>(what: &str, s: &str) -> Result<[u8; N]> {
    fixed(what, bs58::decode(s).into_vec().map_err(|_| invalid(format!("{what} is not base58: {s}")))?)
}

pub(crate) fn hex_fixed<const N: usize>(what: &str, s: &str) -> Result<[u8; N]> {
    fixed(what, hex::decode(s.strip_prefix("0x").unwrap_or(s)).map_err(|_| invalid(format!("{what} is not hex: {s}")))?)
}

pub(crate) fn uleb(mut n: u64) -> Vec<u8> {
    let mut out = vec![];
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        match n {
            0 => return [out, vec![byte]].concat(),
            _ => out.push(byte | 0x80),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub r: [u8; 32],
    pub s: [u8; 32],
    pub recovery_id: u8,
}

pub fn sign_prehash(key: &SecpKey, digest: &[u8; 32]) -> Signature {
    let (sig, recid) =
        key.signing_key().sign_prehash_recoverable(digest).expect("RFC 6979 signing of a 32-byte digest cannot fail");
    let (r, s) = sig.split_bytes();
    Signature { r: r.into(), s: s.into(), recovery_id: recid.to_byte() }
}

impl Signature {
    pub fn rsv(&self) -> [u8; 65] {
        let mut out = [0u8; 65];
        out[..32].copy_from_slice(&self.r);
        out[32..64].copy_from_slice(&self.s);
        out[64] = 27 + self.recovery_id;
        out
    }

    pub fn der(&self) -> Vec<u8> {
        let body = [der_integer(&self.r), der_integer(&self.s)].concat();
        [vec![0x30, body.len() as u8], body].concat()
    }
}

fn der_integer(x: &[u8; 32]) -> Vec<u8> {
    let trimmed = &x[x.iter().position(|b| *b != 0).unwrap_or(31)..];
    let pad = usize::from(trimmed[0] & 0x80 != 0);
    [&[0x02, (trimmed.len() + pad) as u8][..], &[0][..pad], trimmed].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(r0: u8, r31: u8, s31: u8) -> Signature {
        let (mut r, mut s) = ([0u8; 32], [0u8; 32]);
        (r[0], r[31], s[31]) = (r0, r31, s31);
        Signature { r, s, recovery_id: 0 }
    }

    #[test]
    fn der_minimal_integers() {
        assert_eq!(hex::encode(sig(0, 0x7f, 0).der()), "300602017f020100");
        assert_eq!(hex::encode(sig(0, 0x80, 1).der()), "300702020080020101");
        assert_eq!(&sig(0x80, 0, 1).der()[..5], &[0x30, 0x26, 0x02, 0x21, 0x00]);
    }

    #[test]
    fn signatures_are_low_s() {
        const HALF_N: [u8; 32] = [
            0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x5d, 0x57,
            0x6e, 0x73, 0x57, 0xa4, 0x50, 0x1d, 0xdf, 0xe9, 0x2f, 0x46, 0x68, 0x1b, 0x20, 0xa0,
        ];
        let key = SecpKey::from_bytes(&[0x46; 32]).unwrap();
        for i in 0..64u8 {
            assert!(sign_prehash(&key, &crate::hash::sha256(&[i])).s <= HALF_N);
        }
    }
}
