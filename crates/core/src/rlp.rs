//! Minimal Recursive Length Prefix (RLP) encoder.
//!
//! RLP is the canonical serialisation for Ethereum transactions and for the
//! EIP-712 typed-data encoder's inputs. Only *encoding* is needed here;
//! decoding is not part of a wallet's signing path and would be dead code.
//!
//! Rules (Yellow Paper, Appendix B):
//!   single byte < 0x80        -> itself
//!   string 0..55 bytes        -> 0x80+len || data
//!   string >55 bytes          -> 0xb7+len(len) || len || data
//!   list   0..55 bytes payload-> 0xc0+len || payload
//!   list   >55 bytes payload  -> 0xf7+len(len) || len || payload
//!
//! Integers are encoded big-endian with no leading zero bytes; zero is the
//! empty string. Getting that wrong changes the transaction hash, so it is
//! implemented once here and tested.

/// Encode a byte string.
pub fn encode_bytes(data: &[u8]) -> Vec<u8> {
    if data.len() == 1 && data[0] < 0x80 {
        return vec![data[0]];
    }
    encode_length(data.len(), 0x80) // then append payload below
        .into_iter()
        .chain(data.iter().copied())
        .collect()
}

/// Encode a list from already-encoded items.
pub fn encode_list(items: &[Vec<u8>]) -> Vec<u8> {
    let payload: Vec<u8> = items.iter().flat_map(|i| i.iter().copied()).collect();
    encode_length(payload.len(), 0xc0)
        .into_iter()
        .chain(payload)
        .collect()
}

/// Minimal big-endian integer encoding, then wrapped as an RLP string.
pub fn encode_uint(value: u128) -> Vec<u8> {
    if value == 0 {
        return encode_bytes(&[]);
    }
    let be = value.to_be_bytes();
    let first = be.iter().position(|b| *b != 0).unwrap();
    encode_bytes(&be[first..])
}

/// Encode a 256-bit integer given as big-endian bytes, stripping leading zeros.
/// Used for ECDSA `r` and `s`, which must be encoded as minimal integers.
pub fn encode_biguint(be: &[u8]) -> Vec<u8> {
    let first = be.iter().position(|b| *b != 0);
    match first {
        None => encode_bytes(&[]),
        Some(i) => encode_bytes(&be[i..]),
    }
}

/// Length prefix bytes. `offset` is 0x80 for strings, 0xc0 for lists.
fn encode_length(len: usize, offset: u8) -> Vec<u8> {
    if len <= 55 {
        vec![offset + len as u8]
    } else {
        let len_be = len.to_be_bytes();
        let first = len_be.iter().position(|b| *b != 0).unwrap();
        let len_bytes = &len_be[first..];
        let mut out = Vec::with_capacity(1 + len_bytes.len());
        out.push(offset + 55 + len_bytes.len() as u8);
        out.extend_from_slice(len_bytes);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Examples from the RLP specification (Ethereum wiki "RLP" page).
    #[test]
    fn spec_examples() {
        // "dog" -> 0x83 'd' 'o' 'g'
        assert_eq!(hex::encode(encode_bytes(b"dog")), "83646f67");
        // empty string -> 0x80
        assert_eq!(hex::encode(encode_bytes(b"")), "80");
        // 0x00 -> 0x00 (single byte < 0x80)
        assert_eq!(hex::encode(encode_bytes(&[0x00])), "00");
        // 0x0f (single byte) -> 0x0f
        assert_eq!(hex::encode(encode_bytes(&[0x0f])), "0f");
        // ["cat","dog"] -> 0xc8 0x83 cat 0x83 dog
        let list = encode_list(&[encode_bytes(b"cat"), encode_bytes(b"dog")]);
        assert_eq!(hex::encode(list), "c88363617483646f67");
        // empty list -> 0xc0
        assert_eq!(hex::encode(encode_list(&[])), "c0");
        // 1024 -> 0x82 0x04 0x00  (integer 1024 = 0x0400)
        assert_eq!(hex::encode(encode_uint(1024)), "820400");
        // 0 -> empty string 0x80
        assert_eq!(hex::encode(encode_uint(0)), "80");
        // 15 -> single byte 0x0f
        assert_eq!(hex::encode(encode_uint(15)), "0f");
        // 127 -> single byte 0x7f
        assert_eq!(hex::encode(encode_uint(127)), "7f");
        // 128 -> 0x81 0x80
        assert_eq!(hex::encode(encode_uint(128)), "8180");
    }

    #[test]
    fn long_string_uses_len_of_len() {
        let data = vec![0xaa; 56];
        let enc = encode_bytes(&data);
        // 56 bytes: 0xb8 (0xb7+1) then length 0x38
        assert_eq!(enc[0], 0xb8);
        assert_eq!(enc[1], 56);
        assert_eq!(enc.len(), 58);
    }

    #[test]
    fn biguint_strips_leading_zeros() {
        // 32-byte r with 30 leading zeros encodes as a short string
        let mut be = [0u8; 32];
        be[30] = 0x01;
        be[31] = 0x02;
        assert_eq!(hex::encode(encode_biguint(&be)), "820102");
        // all zero -> empty
        assert_eq!(hex::encode(encode_biguint(&[0u8; 32])), "80");
    }
}
