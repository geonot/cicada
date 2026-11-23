//! Address derivation and encoding, one function per chain family.
//!
//! Each encoder is a pure function of a public key and chain parameters, so it
//! can be tested against published vectors without any network access.

use k256::elliptic_curve::sec1::ToEncodedPoint;
use ripemd::Ripemd160;
use sha2::{Digest, Sha256};
use sha3::Keccak256;

use crate::derivation::{EdKey, SecpKey};
use crate::error::{Error, Result};

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

fn hash160(data: &[u8]) -> [u8; 20] {
    let s = sha256(data);
    let mut h = Ripemd160::new();
    h.update(s);
    h.finalize().into()
}

fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut h = Keccak256::new();
    h.update(data);
    h.finalize().into()
}

/// Uncompressed 65-byte public key (0x04 || X || Y) for EVM/Tron hashing.
fn uncompressed(secret: &k256::SecretKey) -> [u8; 65] {
    let point = secret.public_key().to_encoded_point(false);
    let mut out = [0u8; 65];
    out.copy_from_slice(point.as_bytes());
    out
}

/// Compressed 33-byte public key for Bitcoin-family addresses.
fn compressed(secret: &k256::SecretKey) -> [u8; 33] {
    let point = secret.public_key().to_encoded_point(true);
    let mut out = [0u8; 33];
    out.copy_from_slice(point.as_bytes());
    out
}

fn base58check(payload: &[u8]) -> String {
    let checksum = sha256(&sha256(payload));
    let mut data = payload.to_vec();
    data.extend_from_slice(&checksum[..4]);
    bs58::encode(data).into_string()
}

/// EIP-55 mixed-case checksum encoding.
fn eip55(addr_lower: &str) -> String {
    let hex = addr_lower.trim_start_matches("0x").to_ascii_lowercase();
    let hash = keccak256(hex.as_bytes());
    let mut out = String::with_capacity(42);
    out.push_str("0x");
    for (i, ch) in hex.chars().enumerate() {
        let nibble = (hash[i / 2] >> (if i % 2 == 0 { 4 } else { 0 })) & 0x0f;
        if ch.is_ascii_alphabetic() && nibble >= 8 {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Ethereum address: keccak256(uncompressed_pubkey[1..])[12..], EIP-55.
pub fn ethereum(key: &SecpKey) -> String {
    let pubkey = uncompressed(&key.secret);
    let hash = keccak256(&pubkey[1..]);
    let addr = hex::encode(&hash[12..]);
    eip55(&addr)
}

/// Tron address: 0x41 || keccak256(pubkey[1..])[12..], base58check.
pub fn tron(key: &SecpKey) -> String {
    let pubkey = uncompressed(&key.secret);
    let hash = keccak256(&pubkey[1..]);
    let mut payload = Vec::with_capacity(21);
    payload.push(0x41);
    payload.extend_from_slice(&hash[12..]);
    base58check(&payload)
}

/// Bitcoin P2PKH (legacy, 1...).
pub fn bitcoin_p2pkh(key: &SecpKey) -> String {
    let mut payload = Vec::with_capacity(21);
    payload.push(0x00);
    payload.extend_from_slice(&hash160(&compressed(&key.secret)));
    base58check(&payload)
}

/// Litecoin P2PKH (L...).
pub fn litecoin_p2pkh(key: &SecpKey) -> String {
    let mut payload = Vec::with_capacity(21);
    payload.push(0x30);
    payload.extend_from_slice(&hash160(&compressed(&key.secret)));
    base58check(&payload)
}

/// Dogecoin P2PKH (D...).
pub fn dogecoin_p2pkh(key: &SecpKey) -> String {
    let mut payload = Vec::with_capacity(21);
    payload.push(0x1e);
    payload.extend_from_slice(&hash160(&compressed(&key.secret)));
    base58check(&payload)
}

/// Native segwit (P2WPKH) bech32 address for Bitcoin (hrp "bc") or Litecoin ("ltc").
pub fn segwit_v0(key: &SecpKey, hrp: &str) -> Result<String> {
    let h160 = hash160(&compressed(&key.secret));
    let h = bech32::Hrp::parse(hrp).map_err(|e| Error::AddressEncoding(e.to_string()))?;
    bech32::segwit::encode_v0(h, &h160).map_err(|e| Error::AddressEncoding(e.to_string()))
}

/// XRP Ledger classic address (r...), using the XRPL base58 alphabet.
pub fn xrp(key: &SecpKey) -> Result<String> {
    const ALPHABET: &[u8; 58] = b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";
    let mut payload = Vec::with_capacity(25);
    payload.push(0x00); // account id version
    payload.extend_from_slice(&hash160(&compressed(&key.secret)));
    let checksum = sha256(&sha256(&payload));
    payload.extend_from_slice(&checksum[..4]);
    let alphabet = bs58::Alphabet::new(ALPHABET)
        .map_err(|_| Error::AddressEncoding("bad xrpl alphabet".into()))?;
    Ok(bs58::encode(payload).with_alphabet(&alphabet).into_string())
}

/// Bitcoin Cash cashaddr (bitcoincash:q...) for P2PKH.
pub fn bitcoin_cash(key: &SecpKey) -> Result<String> {
    let h160 = hash160(&compressed(&key.secret));
    cashaddr_encode("bitcoincash", 0, &h160)
}

const CASHADDR_CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// cashaddr hash-size code (bits 0..2 of the version byte).
fn cashaddr_size_code(len: usize) -> Option<u8> {
    match len {
        20 => Some(0),
        24 => Some(1),
        28 => Some(2),
        32 => Some(3),
        40 => Some(4),
        48 => Some(5),
        64 => Some(6),
        _ => None,
    }
}

/// cashaddr encoder. `addr_type`: 0 = P2PKH, 1 = P2SH.
fn cashaddr_encode(prefix: &str, addr_type: u8, hash: &[u8]) -> Result<String> {
    let size_code = cashaddr_size_code(hash.len()).ok_or_else(|| {
        Error::AddressEncoding(format!("invalid cashaddr hash length {}", hash.len()))
    })?;

    // version byte: bits 6..3 = type, bits 2..0 = hash size
    let version = ((addr_type & 0x0f) << 3) | (size_code & 0x07);
    let mut data = vec![version];
    data.extend_from_slice(hash);

    // 8-bit -> 5-bit regrouping
    let mut converted = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for byte in &data {
        acc = (acc << 8) | (*byte as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            converted.push(((acc >> bits) & 0x1f) as u8);
        }
    }
    if bits > 0 {
        converted.push(((acc << (5 - bits)) & 0x1f) as u8);
    }

    // checksum: polymod over prefix || 0 || data || 8 zero bytes, then ^1
    let mut values: Vec<u8> = prefix.bytes().map(|b| b & 0x1f).collect();
    values.push(0);
    values.extend_from_slice(&converted);
    values.extend_from_slice(&[0u8; 8]);
    let poly = cashaddr_polymod(&values) ^ 1;

    let mut checksum = [0u8; 8];
    for (i, item) in checksum.iter_mut().enumerate() {
        *item = ((poly >> (5 * (7 - i))) & 0x1f) as u8;
    }

    let mut out = String::with_capacity(prefix.len() + 1 + converted.len() + 8);
    out.push_str(prefix);
    out.push(':');
    for v in converted.iter().chain(checksum.iter()) {
        out.push(CASHADDR_CHARSET[*v as usize] as char);
    }
    Ok(out)
}

/// The BCH 40-bit checksum generator step. Returns the raw register; the
/// caller applies the trailing `^ 1` exactly once (applying it twice is a
/// classic cashaddr bug that yields valid-looking but wrong addresses).
fn cashaddr_polymod(values: &[u8]) -> u64 {
    const GEN: [u64; 5] = [
        0x98f2bc8e61,
        0x79b76d99e2,
        0xf33e5fb3c4,
        0xae2eabe2a8,
        0x1e4f43e470,
    ];
    // The register is 40 bits wide, so it must live in u64; a u32 accumulator
    // silently truncates and produces wrong addresses.
    let mut chk: u64 = 1;
    for v in values {
        let top = chk >> 35;
        chk = ((chk & 0x07_ffff_ffff) << 5) ^ (*v as u64);
        for (i, g) in GEN.iter().enumerate() {
            if (top >> i) & 1 == 1 {
                chk ^= g;
            }
        }
    }
    chk
}

/// Solana address: base58 of the 32-byte ed25519 public key.
pub fn solana(key: &EdKey) -> String {
    let sk = ed25519_dalek::SigningKey::from_bytes(&key.secret);
    bs58::encode(sk.verifying_key().to_bytes()).into_string()
}

/// Stellar address: strkey base32 with version byte and CRC16-XModem.
pub fn stellar(key: &EdKey) -> String {
    let sk = ed25519_dalek::SigningKey::from_bytes(&key.secret);
    let pubkey = sk.verifying_key().to_bytes();
    let mut payload = Vec::with_capacity(35);
    payload.push(6 << 3); // version byte for ed25519 public key (G...)
    payload.extend_from_slice(&pubkey);
    let crc = crc16_xmodem(&payload);
    payload.extend_from_slice(&crc.to_le_bytes());
    base32_encode(&payload)
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for byte in data {
        crc ^= (*byte as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn base32_encode(data: &[u8]) -> String {
    const A: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for byte in data {
        acc = (acc << 8) | (*byte as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(A[((acc >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(A[((acc << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

/// Sui address: blake2b256(0x00 || pubkey), hex with 0x.
pub fn sui(key: &EdKey) -> String {
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest as _};
    let sk = ed25519_dalek::SigningKey::from_bytes(&key.secret);
    let pubkey = sk.verifying_key().to_bytes();
    let mut h = Blake2b::<U32>::new();
    h.update([0x00u8]); // ed25519 flag
    h.update(pubkey);
    let digest = h.finalize();
    format!("0x{}", hex::encode(digest))
}

/// Aptos address: sha3-256(pubkey || 0x00), hex with 0x.
pub fn aptos(key: &EdKey) -> String {
    use sha3::Sha3_256;
    let sk = ed25519_dalek::SigningKey::from_bytes(&key.secret);
    let pubkey = sk.verifying_key().to_bytes();
    let mut h = Sha3_256::new();
    h.update(pubkey);
    h.update([0x00u8]); // ed25519 scheme
    let digest = h.finalize();
    format!("0x{}", hex::encode(digest))
}

/// NEAR implicit account: hex of the 32-byte ed25519 public key.
pub fn near(key: &EdKey) -> String {
    let sk = ed25519_dalek::SigningKey::from_bytes(&key.secret);
    hex::encode(sk.verifying_key().to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vectors copied verbatim from the BCH cashaddr specification's "Larger
    // Test Vectors" table. They cover every payload size the spec lists
    // (20..40 bytes) across multiple address types and prefixes, which is what
    // exercises the 5-bit regrouping and the 40-bit polymod register.
    //
    // Only rows actually read from the spec are included. Inventing a vector
    // from memory would make this test assert a bug instead of catching one.
    #[test]
    fn cashaddr_spec_vectors() {
        let vectors: &[(&str, u8, &str, &str)] = &[
            // 20-byte payload, type 0, bitcoincash
            (
                "F5BF48B397DAE70BE82B3CCA4793F8EB2B6CDAC9",
                0,
                "bitcoincash",
                "bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2",
            ),
            // 20-byte payload, type 1, bchtest
            (
                "F5BF48B397DAE70BE82B3CCA4793F8EB2B6CDAC9",
                1,
                "bchtest",
                "bchtest:pr6m7j9njldwwzlg9v7v53unlr4jkmx6eyvwc0uz5t",
            ),
            // 20-byte payload, type 1, arbitrary prefix
            (
                "F5BF48B397DAE70BE82B3CCA4793F8EB2B6CDAC9",
                1,
                "pref",
                "pref:pr6m7j9njldwwzlg9v7v53unlr4jkmx6ey65nvtks5",
            ),
            // 20-byte payload, type 15
            (
                "F5BF48B397DAE70BE82B3CCA4793F8EB2B6CDAC9",
                15,
                "prefix",
                "prefix:0r6m7j9njldwwzlg9v7v53unlr4jkmx6ey3qnjwsrf",
            ),
            // 24-byte payload
            (
                "7ADBF6C17084BC86C1706827B41A56F5CA32865925E946EA",
                0,
                "bitcoincash",
                "bitcoincash:q9adhakpwzztepkpwp5z0dq62m6u5v5xtyj7j3h2ws4mr9g0",
            ),
            (
                "7ADBF6C17084BC86C1706827B41A56F5CA32865925E946EA",
                15,
                "prefix",
                "prefix:09adhakpwzztepkpwp5z0dq62m6u5v5xtyj7j3h2p29kc2lp",
            ),
            // 28-byte payload
            (
                "3A84F9CF51AAE98A3BB3A78BF16A6183790B18719126325BFC0C075B",
                0,
                "bitcoincash",
                "bitcoincash:qgagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkcw59jxxuz",
            ),
            (
                "3A84F9CF51AAE98A3BB3A78BF16A6183790B18719126325BFC0C075B",
                1,
                "pref",
                "pref:pgagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkcrsr6gzkn",
            ),
            (
                "3A84F9CF51AAE98A3BB3A78BF16A6183790B18719126325BFC0C075B",
                15,
                "prefix",
                "prefix:0gagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkc5djw8s9g",
            ),
            // 32-byte payload
            (
                "3173EF6623C6B48FFD1A3DCC0CC6489B0A07BB47A37F47CFEF4FE69DE825C060",
                0,
                "bitcoincash",
                "bitcoincash:qvch8mmxy0rtfrlarg7ucrxxfzds5pamg73h7370aa87d80gyhqxq5nlegake",
            ),
            (
                "3173EF6623C6B48FFD1A3DCC0CC6489B0A07BB47A37F47CFEF4FE69DE825C060",
                15,
                "prefix",
                "prefix:0vch8mmxy0rtfrlarg7ucrxxfzds5pamg73h7370aa87d80gyhqxqsh6jgp6w",
            ),
            // 40-byte payload
            (
                "C07138323E00FA4FC122D3B85B9628EA810B3F381706385E289B0B25631197D194B5C238BEB136FB",
                0,
                "bitcoincash",
                "bitcoincash:qnq8zwpj8cq05n7pytfmskuk9r4gzzel8qtsvwz79zdskftrzxtar994cgutavfklv39gr3uvz",
            ),
            (
                "C07138323E00FA4FC122D3B85B9628EA810B3F381706385E289B0B25631197D194B5C238BEB136FB",
                1,
                "bchtest",
                "bchtest:pnq8zwpj8cq05n7pytfmskuk9r4gzzel8qtsvwz79zdskftrzxtar994cgutavfklvmgm6ynej",
            ),
        ];

        for (payload_hex, addr_type, prefix, expected) in vectors {
            let payload = hex::decode(payload_hex).unwrap();
            let got = cashaddr_encode(prefix, *addr_type, &payload).unwrap();
            assert_eq!(&got, expected, "cashaddr mismatch for {payload_hex}");
        }
    }

    #[test]
    fn cashaddr_rejects_bad_hash_length() {
        // 21 bytes is not a valid cashaddr hash size
        assert!(cashaddr_encode("bitcoincash", 0, &[0u8; 21]).is_err());
    }
}
