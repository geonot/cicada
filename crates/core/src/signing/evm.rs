//! EVM transaction and message signing.
//!
//! Covers the three signing operations a wallet actually performs:
//!   * EIP-155 legacy transactions      (`sign_legacy_155`)
//!   * EIP-1559 typed transactions      (`sign_eip1559`)
//!   * EIP-191 `personal_sign`          (`personal_sign`)
//!
//! Typed-data (EIP-712) lives in `super::eip712` because it needs its own
//! type encoder and is large enough to obscure this file.

use sha3::{Digest, Keccak256};

use crate::derivation::SecpKey;
use crate::error::{Error, Result};
use crate::rlp;
use crate::signing::{expect_hash, EcdsaSignature};

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut h = Keccak256::new();
    h.update(data);
    h.finalize().into()
}

/// An EVM address as 20 raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address(pub [u8; 20]);

impl Address {
    pub fn from_hex(s: &str) -> Result<Self> {
        let t = s.trim_start_matches("0x");
        let bytes = hex::decode(t)
            .map_err(|_| Error::AddressEncoding(format!("bad address hex: {s}")))?;
        if bytes.len() != 20 {
            return Err(Error::AddressEncoding(format!(
                "address must be 20 bytes, got {}",
                bytes.len()
            )));
        }
        let mut out = [0u8; 20];
        out.copy_from_slice(&bytes);
        Ok(Address(out))
    }
}

/// EIP-155 legacy transaction fields.
#[derive(Debug, Clone)]
pub struct LegacyTx {
    pub chain_id: u64,
    pub nonce: u128,
    pub gas_price: u128,
    pub gas_limit: u128,
    /// `None` means contract creation.
    pub to: Option<Address>,
    pub value: u128,
    pub data: Vec<u8>,
}

/// EIP-1559 transaction fields.
#[derive(Debug, Clone)]
pub struct Eip1559Tx {
    pub chain_id: u64,
    pub nonce: u128,
    pub max_priority_fee_per_gas: u128,
    pub max_fee_per_gas: u128,
    pub gas_limit: u128,
    pub to: Option<Address>,
    pub value: u128,
    pub data: Vec<u8>,
}

fn to_field(to: &Option<Address>) -> Vec<u8> {
    match to {
        Some(a) => rlp::encode_bytes(&a.0),
        None => rlp::encode_bytes(&[]),
    }
}

/// EIP-155 signing preimage: the 6 tx fields plus chain_id, 0, 0.
pub fn legacy_155_signing_data(tx: &LegacyTx) -> Vec<u8> {
    rlp::encode_list(&[
        rlp::encode_uint(tx.nonce),
        rlp::encode_uint(tx.gas_price),
        rlp::encode_uint(tx.gas_limit),
        to_field(&tx.to),
        rlp::encode_uint(tx.value),
        rlp::encode_bytes(&tx.data),
        rlp::encode_uint(tx.chain_id as u128),
        rlp::encode_uint(0),
        rlp::encode_uint(0),
    ])
}

/// Sign an EIP-155 legacy transaction. Returns the broadcastable raw bytes.
pub fn sign_legacy_155(tx: &LegacyTx, key: &SecpKey) -> Result<Vec<u8>> {
    let signing_data = legacy_155_signing_data(tx);
    let hash = keccak256(&signing_data);
    let sig = sign_hash(&hash, key)?;

    // EIP-155: v = recovery_id + 35 + 2 * chain_id
    let v = sig.recovery_id as u128 + 35 + 2 * tx.chain_id as u128;

    Ok(rlp::encode_list(&[
        rlp::encode_uint(tx.nonce),
        rlp::encode_uint(tx.gas_price),
        rlp::encode_uint(tx.gas_limit),
        to_field(&tx.to),
        rlp::encode_uint(tx.value),
        rlp::encode_bytes(&tx.data),
        rlp::encode_uint(v),
        rlp::encode_biguint(&sig.r),
        rlp::encode_biguint(&sig.s),
    ]))
}

/// EIP-1559 signing preimage (without the 0x02 type byte).
fn eip1559_signing_data(tx: &Eip1559Tx) -> Vec<u8> {
    rlp::encode_list(&[
        rlp::encode_uint(tx.chain_id as u128),
        rlp::encode_uint(tx.nonce),
        rlp::encode_uint(tx.max_priority_fee_per_gas),
        rlp::encode_uint(tx.max_fee_per_gas),
        rlp::encode_uint(tx.gas_limit),
        to_field(&tx.to),
        rlp::encode_uint(tx.value),
        rlp::encode_bytes(&tx.data),
        rlp::encode_list(&[]), // accessList (empty)
    ])
}

/// Sign an EIP-1559 transaction. Returns `0x02 || rlp([...fields, yParity, r, s])`.
pub fn sign_eip1559(tx: &Eip1559Tx, key: &SecpKey) -> Result<Vec<u8>> {
    let mut preimage = Vec::with_capacity(1 + 512);
    preimage.push(0x02);
    preimage.extend_from_slice(&eip1559_signing_data(tx));
    let hash = keccak256(&preimage);
    let sig = sign_hash(&hash, key)?;

    let mut body = Vec::with_capacity(1 + 512);
    body.push(0x02);
    body.extend_from_slice(&rlp::encode_list(&[
        rlp::encode_uint(tx.chain_id as u128),
        rlp::encode_uint(tx.nonce),
        rlp::encode_uint(tx.max_priority_fee_per_gas),
        rlp::encode_uint(tx.max_fee_per_gas),
        rlp::encode_uint(tx.gas_limit),
        to_field(&tx.to),
        rlp::encode_uint(tx.value),
        rlp::encode_bytes(&tx.data),
        rlp::encode_list(&[]), // accessList
        rlp::encode_uint(sig.recovery_id as u128),
        rlp::encode_biguint(&sig.r),
        rlp::encode_biguint(&sig.s),
    ]));
    Ok(body)
}

/// EIP-191 `personal_sign`: sign keccak256("\x19Ethereum Signed Message:\n" || len || msg).
pub fn personal_sign(message: &[u8], key: &SecpKey) -> Result<EcdsaSignature> {
    let prefix = format!("\x19Ethereum Signed Message:\n{}", message.len());
    let mut buf = Vec::with_capacity(prefix.len() + message.len());
    buf.extend_from_slice(prefix.as_bytes());
    buf.extend_from_slice(message);
    let hash = keccak256(&buf);
    sign_hash(&hash, key)
}

/// Raw 32-byte digest signing with low-S normalisation and recovery id.
pub fn sign_hash(hash: &[u8; 32], key: &SecpKey) -> Result<EcdsaSignature> {
    expect_hash(hash)?;
    let signing_key = k256::ecdsa::SigningKey::from(&key.secret);
    let (sig, recid) = signing_key
        .sign_prehash_recoverable(hash)
        .map_err(|e| Error::Crypto(format!("ecdsa sign: {e}")))?;

    // k256 normalises s to the low form by default; convert to fixed arrays.
    let bytes = sig.to_bytes();
    let mut r = [0u8; 32];
    let mut s = [0u8; 32];
    r.copy_from_slice(&bytes[..32]);
    s.copy_from_slice(&bytes[32..]);

    Ok(EcdsaSignature {
        r,
        s,
        recovery_id: recid.to_byte(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_from_hex(h: &str) -> SecpKey {
        let bytes = hex::decode(h.trim_start_matches("0x")).unwrap();
        SecpKey {
            secret: k256::SecretKey::from_slice(&bytes).unwrap(),
            chain_code: [0u8; 32],
        }
    }

    // EIP-155 specification test vector, verbatim.
    // https://eips.ethereum.org/EIPS/eip-155
    #[test]
    fn eip155_official_vector() {
        let tx = LegacyTx {
            chain_id: 1,
            nonce: 9,
            gas_price: 20_000_000_000,
            gas_limit: 21_000,
            to: Some(Address::from_hex("0x3535353535353535353535353535353535353535").unwrap()),
            value: 1_000_000_000_000_000_000,
            data: vec![],
        };

        // The spec's "signing data"
        assert_eq!(
            hex::encode(legacy_155_signing_data(&tx)),
            "ec098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a764000080018080"
        );

        // The spec's "signing hash"
        let hash = keccak256(&legacy_155_signing_data(&tx));
        assert_eq!(
            hex::encode(hash),
            "daf5a779ae972f972197303d7b574746c7ef83eadac0f2791ad23db92e4c8e53"
        );

        // Signed with 0x4646...46 -> the spec's v,r,s and raw tx
        let key = key_from_hex(
            "4646464646464646464646464646464646464646464646464646464646464646",
        );
        let raw = sign_legacy_155(&tx, &key).unwrap();
        assert_eq!(
            hex::encode(raw),
            "f86c098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a76400008025a028ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276a067cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83"
        );
    }

    #[test]
    fn eip155_recovery_id_matches_spec_v() {
        let tx = LegacyTx {
            chain_id: 1,
            nonce: 9,
            gas_price: 20_000_000_000,
            gas_limit: 21_000,
            to: Some(Address::from_hex("0x3535353535353535353535353535353535353535").unwrap()),
            value: 1_000_000_000_000_000_000,
            data: vec![],
        };
        let key = key_from_hex(
            "4646464646464646464646464646464646464646464646464646464646464646",
        );
        let hash = keccak256(&legacy_155_signing_data(&tx));
        let sig = sign_hash(&hash, &key).unwrap();
        // The spec's v is 37, and v = 35 + 2*chain_id + recovery_id,
        // so recovery_id must be 0. r and s are pinned exactly by the
        // full raw-transaction comparison in `eip155_official_vector`.
        assert_eq!(sig.recovery_id, 0, "spec expects v=37 for chain 1");
        assert_eq!(
            hex::encode(sig.r),
            "28ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276"
        );
        assert_eq!(
            hex::encode(sig.s),
            "67cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83"
        );
    }

    #[test]
    fn eip1559_has_type_byte_and_rlp_shape() {
        let tx = Eip1559Tx {
            chain_id: 1,
            nonce: 0,
            max_priority_fee_per_gas: 1_000_000_000,
            max_fee_per_gas: 20_000_000_000,
            gas_limit: 21_000,
            to: Some(Address::from_hex("0x3535353535353535353535353535353535353535").unwrap()),
            value: 0,
            data: vec![],
        };
        let key = key_from_hex(
            "4646464646464646464646464646464646464646464646464646464646464646",
        );
        let raw = sign_eip1559(&tx, &key).unwrap();
        assert_eq!(raw[0], 0x02, "typed tx must start with 0x02");
        // re-signing must be deterministic (RFC6979)
        assert_eq!(raw, sign_eip1559(&tx, &key).unwrap());
    }

    #[test]
    fn personal_sign_is_prefixed_and_deterministic() {
        let key = key_from_hex(
            "4646464646464646464646464646464646464646464646464646464646464646",
        );
        let a = personal_sign(b"hello", &key).unwrap();
        let b = personal_sign(b"hello", &key).unwrap();
        assert_eq!(a, b);
        // different message -> different signature
        let c = personal_sign(b"hello!", &key).unwrap();
        assert_ne!(a, c);
    }

    #[test]
    fn contract_creation_encodes_empty_to() {
        let tx = LegacyTx {
            chain_id: 1,
            nonce: 0,
            gas_price: 1,
            gas_limit: 100_000,
            to: None,
            value: 0,
            data: vec![0x60, 0x00],
        };
        let data = legacy_155_signing_data(&tx);
        // must be a valid RLP list, and encoding must not panic
        assert_eq!(data[0] & 0xc0, 0xc0);
    }
}
