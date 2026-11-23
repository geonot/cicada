//! Transaction and message signing.
//!
//! Every function here takes a derived key and returns bytes to broadcast; none
//! touches the vault or the network. That separation is deliberate: the signing
//! path is the one place a bug is unrecoverable, so it stays small, pure and
//! testable against published vectors.

pub mod bitcoin;
pub mod eip712;
pub mod evm;

use crate::error::{Error, Result};

/// A low-S normalised ECDSA signature over secp256k1.
///
/// Low-S is mandatory on Bitcoin (BIP-62) and expected by Ethereum tooling;
/// producing a high-S signature yields a valid but non-standard tx that some
/// nodes reject. `k256` normalises by default, and this type records that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcdsaSignature {
    /// 32-byte big-endian r.
    pub r: [u8; 32],
    /// 32-byte big-endian s (low form).
    pub s: [u8; 32],
    /// Recovery parity: 0 or 1 (the y-parity bit).
    pub recovery_id: u8,
}

/// DER-encode a signature for Bitcoin scriptSigs.
///
/// DER is not the raw concatenation: it wraps r and s in ASN.1 INTEGERs with
/// their own length prefixes, strips leading zeros, and re-adds a 0x00 when the
/// high bit is set (to keep the value positive).
pub fn der_encode(r: &[u8; 32], s: &[u8; 32]) -> Vec<u8> {
    let r_der = der_integer(r);
    let s_der = der_integer(s);
    let mut body = Vec::with_capacity(r_der.len() + s_der.len() + 2);
    body.push(0x02);
    body.push(r_der.len() as u8);
    body.extend_from_slice(&r_der);
    body.push(0x02);
    body.push(s_der.len() as u8);
    body.extend_from_slice(&s_der);

    let mut out = Vec::with_capacity(body.len() + 2);
    out.push(0x30);
    out.push(body.len() as u8);
    out.extend_from_slice(&body);
    out
}

/// Minimal ASN.1 INTEGER content for a 32-byte big-endian scalar.
fn der_integer(be: &[u8; 32]) -> Vec<u8> {
    let first = be.iter().position(|b| *b != 0).unwrap_or(31);
    let trimmed = &be[first..];
    // If the high bit is set, prepend 0x00 so DER reads it as positive.
    if trimmed[0] & 0x80 != 0 {
        let mut v = Vec::with_capacity(trimmed.len() + 1);
        v.push(0x00);
        v.extend_from_slice(trimmed);
        v
    } else {
        trimmed.to_vec()
    }
}

/// Guard used by every signer: refuse to sign a digest that is not 32 bytes.
pub(crate) fn expect_hash(hash: &[u8]) -> Result<()> {
    if hash.len() != 32 {
        return Err(Error::Crypto(format!(
            "expected a 32-byte digest, got {}",
            hash.len()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_roundtrip_shape() {
        let mut r = [0u8; 32];
        let mut s = [0u8; 32];
        r[31] = 0x01;
        s[31] = 0x02;
        let der = der_encode(&r, &s);
        assert_eq!(der[0], 0x30);
        assert_eq!(der[2], 0x02); // INTEGER tag for r
    }

    #[test]
    fn der_pads_high_bit() {
        // r with the top bit set must gain a 0x00 prefix
        let mut r = [0u8; 32];
        r[0] = 0x80;
        let der = der_encode(&r, &[0u8; 32]);
        // 0x30 len 0x02 len 0x00 0x80 ... 
        assert_eq!(der[4], 0x00, "high-bit integer must be zero-padded");
        assert_eq!(der[5], 0x80);
    }

    #[test]
    fn der_strips_leading_zeros() {
        let mut r = [0u8; 32];
        r[31] = 0x7f;
        let der = der_encode(&r, &[0u8; 32]);
        // r INTEGER body is a single byte 0x7f
        assert_eq!(der[3], 1, "r body should be trimmed to one byte");
    }
}
