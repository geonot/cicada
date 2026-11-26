use serde_json::Value;

use crate::address::{eip55, parse_ethereum};
use crate::dollars::{find, Usd};
use crate::error::{invalid, Result};
use crate::hash::keccak256;
use crate::num;
use crate::rlp;

const MAX_PROOF_NODES: usize = 64;
const MAX_NODE_BYTES: usize = 1024;
const MAX_DEPTH: usize = 8;
const BALANCE_MASK: [u8; 32] = {
    let mut m = [0xff; 32];
    m[0] = 0x7f;
    m
};
pub const IMPLEMENTATION_SLOT: [u8; 32] = [
    0x70, 0x50, 0xc9, 0xe0, 0xf4, 0xca, 0x76, 0x9c, 0x69, 0xbd, 0x3a, 0x8e, 0xf7, 0x40, 0xbc, 0x37, 0x93, 0x4f, 0x8e,
    0x2c, 0x03, 0x6e, 0x5a, 0x72, 0x3f, 0xd8, 0xee, 0x04, 0x8e, 0xd3, 0xf8, 0xc3,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rlp<'a> {
    Bytes(&'a [u8]),
    List(Vec<Rlp<'a>>),
}

impl<'a> Rlp<'a> {
    pub fn bytes(&self) -> Result<&'a [u8]> {
        match self {
            Rlp::Bytes(b) => Ok(b),
            Rlp::List(_) => Err(invalid("expected RLP bytes, got a list")),
        }
    }

    pub fn list(&self) -> Result<&[Rlp<'a>]> {
        match self {
            Rlp::List(l) => Ok(l),
            Rlp::Bytes(_) => Err(invalid("expected an RLP list, got bytes")),
        }
    }
}

pub fn decode(data: &[u8]) -> Result<Rlp<'_>> {
    let (item, used) = decode_item(data, 0)?;
    match used == data.len() {
        true => Ok(item),
        false => Err(invalid("trailing bytes after RLP item")),
    }
}

fn decode_item(data: &[u8], depth: usize) -> Result<(Rlp<'_>, usize)> {
    let bad = |why: &str| invalid(format!("malformed RLP: {why}"));
    if depth > MAX_DEPTH {
        return Err(bad("nested too deeply"));
    }
    let &p = data.first().ok_or_else(|| bad("empty input"))?;
    let long = |len_of_len: usize| -> Result<(usize, usize)> {
        let raw = data.get(1..1 + len_of_len).ok_or_else(|| bad("truncated length"))?;
        if raw[0] == 0 {
            return Err(bad("length has leading zeros"));
        }
        let n = raw
            .iter()
            .try_fold(0usize, |a, b| a.checked_mul(256).map(|a| a + usize::from(*b)))
            .ok_or_else(|| bad("length overflows"))?;
        match n > 55 {
            true => Ok((1 + len_of_len, n)),
            false => Err(bad("long form used for a short length")),
        }
    };
    let (header, len, list) = match p {
        0x00..=0x7f => return Ok((Rlp::Bytes(&data[..1]), 1)),
        0x80..=0xb7 => (1, usize::from(p - 0x80), false),
        0xb8..=0xbf => {
            let (h, n) = long(usize::from(p - 0xb7))?;
            (h, n, false)
        }
        0xc0..=0xf7 => (1, usize::from(p - 0xc0), true),
        0xf8..=0xff => {
            let (h, n) = long(usize::from(p - 0xf7))?;
            (h, n, true)
        }
    };
    let end = header.checked_add(len).filter(|e| *e <= data.len()).ok_or_else(|| bad("truncated payload"))?;
    let body = &data[header..end];
    if !list {
        if len == 1 && body[0] < 0x80 {
            return Err(bad("single byte below 0x80 must encode itself"));
        }
        return Ok((Rlp::Bytes(body), end));
    }
    let (mut items, mut at) = (vec![], 0);
    while at < body.len() {
        let (item, used) = decode_item(&body[at..], depth + 1)?;
        items.push(item);
        at += used;
    }
    Ok((Rlp::List(items), end))
}

fn nibbles(b: &[u8]) -> Vec<u8> {
    b.iter().flat_map(|x| [x >> 4, x & 15]).collect()
}

fn compact_path(encoded: &[u8]) -> Result<(Vec<u8>, bool)> {
    let n = nibbles(encoded);
    let flag = *n.first().ok_or_else(|| invalid("empty trie path"))?;
    let (leaf, odd) = match flag {
        0 => (false, false),
        1 => (false, true),
        2 => (true, false),
        3 => (true, true),
        _ => return Err(invalid("bad trie path flag")),
    };
    if !odd && n.get(1) != Some(&0) {
        return Err(invalid("even trie path must pad with a zero nibble"));
    }
    Ok((n[if odd { 1 } else { 2 }..].to_vec(), leaf))
}

enum Child<'a> {
    Hash([u8; 32]),
    Inline(Rlp<'a>),
    Empty,
}

fn child<'a>(r: &Rlp<'a>) -> Result<Child<'a>> {
    match r {
        Rlp::Bytes([]) => Ok(Child::Empty),
        Rlp::Bytes(b) if b.len() == 32 => Ok(Child::Hash((*b).try_into().unwrap())),
        Rlp::List(_) => Ok(Child::Inline(r.clone())),
        Rlp::Bytes(_) => Err(invalid("trie child reference is neither a hash nor an inline node")),
    }
}

pub fn verify(root: &[u8; 32], key: &[u8], proof: &[Vec<u8>]) -> Result<Option<Vec<u8>>> {
    if proof.len() > MAX_PROOF_NODES || proof.iter().any(|n| n.len() > MAX_NODE_BYTES) {
        return Err(invalid("proof exceeds size limits"));
    }
    let path = nibbles(&keccak256(key));
    let mut at = 0usize;
    let mut expect = Child::Hash(*root);
    let mut nodes = proof.iter();
    loop {
        let decoded;
        let node = match expect {
            Child::Empty => return Ok(None),
            Child::Hash(h) => {
                let raw = nodes.next().ok_or_else(|| invalid("proof ended before reaching the key"))?;
                if keccak256(raw) != h {
                    return Err(invalid("proof node does not hash to its parent reference"));
                }
                decoded = decode(raw)?;
                decoded
            }
            Child::Inline(n) => n,
        };
        let items = node.list()?;
        match items.len() {
            17 => {
                if at == path.len() {
                    return Err(invalid("branch value at a full 64-nibble key"));
                }
                expect = child(&items[usize::from(path[at])])?;
                at += 1;
            }
            2 => {
                let (segment, leaf) = compact_path(items[0].bytes()?)?;
                let rest = &path[at..];
                if !rest.starts_with(&segment) {
                    return match nodes.next() {
                        None => Ok(None),
                        Some(_) => Err(invalid("extra nodes after an exclusion proof")),
                    };
                }
                at += segment.len();
                if leaf {
                    if at != path.len() {
                        return Err(invalid("leaf ends before the key does"));
                    }
                    if nodes.next().is_some() {
                        return Err(invalid("extra nodes after the leaf"));
                    }
                    return Ok(Some(items[1].bytes()?.to_vec()));
                }
                expect = child(&items[1])?;
            }
            _ => return Err(invalid("trie node is neither a branch nor a leaf/extension")),
        }
        if let Child::Empty = expect {
            return match nodes.next() {
                None => Ok(None),
                Some(_) => Err(invalid("extra nodes after an exclusion proof")),
            };
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub nonce: u64,
    pub balance: [u8; 32],
    pub storage_root: [u8; 32],
    pub code_hash: [u8; 32],
}

const EMPTY_TRIE: [u8; 32] = [
    0x56, 0xe8, 0x1f, 0x17, 0x1b, 0xcc, 0x55, 0xa6, 0xff, 0x83, 0x45, 0xe6, 0x92, 0xc0, 0xf8, 0x6e, 0x5b, 0x48, 0xe0,
    0x1b, 0x99, 0x6c, 0xad, 0xc0, 0x01, 0x62, 0x2f, 0xb5, 0xe3, 0x63, 0xb4, 0x21,
];

fn uint_be<const N: usize>(b: &[u8]) -> Result<[u8; N]> {
    if b.len() > N || b.first() == Some(&0) {
        return Err(invalid("non-canonical integer in proof"));
    }
    let mut out = [0u8; N];
    out[N - b.len()..].copy_from_slice(b);
    Ok(out)
}

fn hash32(b: &[u8]) -> Result<[u8; 32]> {
    b.try_into().map_err(|_| invalid("expected a 32-byte hash"))
}

pub fn account(state_root: &[u8; 32], address: &[u8; 20], proof: &[Vec<u8>]) -> Result<Option<Account>> {
    let Some(raw) = verify(state_root, address, proof)? else { return Ok(None) };
    let decoded = decode(&raw)?;
    let f = decoded.list()?;
    if f.len() != 4 {
        return Err(invalid("account must have 4 fields"));
    }
    Ok(Some(Account {
        nonce: u64::from_be_bytes(uint_be(f[0].bytes()?)?),
        balance: uint_be(f[1].bytes()?)?,
        storage_root: hash32(f[2].bytes()?)?,
        code_hash: hash32(f[3].bytes()?)?,
    }))
}

pub fn storage(storage_root: &[u8; 32], slot: &[u8; 32], proof: &[Vec<u8>]) -> Result<[u8; 32]> {
    if *storage_root == EMPTY_TRIE {
        return match proof.is_empty() {
            true => Ok([0; 32]),
            false => Err(invalid("empty storage takes an empty proof")),
        };
    }
    match verify(storage_root, slot, proof)? {
        None => Ok([0; 32]),
        Some(raw) => {
            let value = decode(&raw)?.bytes()?;
            if value.is_empty() {
                return Err(invalid("zero storage values are deleted, never stored"));
            }
            uint_be(value)
        }
    }
}

const HEADER_FIELDS: [(&str, bool); 15] = [
    ("parentHash", false),
    ("sha3Uncles", false),
    ("miner", false),
    ("stateRoot", false),
    ("transactionsRoot", false),
    ("receiptsRoot", false),
    ("logsBloom", false),
    ("difficulty", true),
    ("number", true),
    ("gasLimit", true),
    ("gasUsed", true),
    ("timestamp", true),
    ("extraData", false),
    ("mixHash", false),
    ("nonce", false),
];
const HEADER_FORKS: [(&str, bool); 6] = [
    ("baseFeePerGas", true),
    ("withdrawalsRoot", false),
    ("blobGasUsed", true),
    ("excessBlobGas", true),
    ("parentBeaconBlockRoot", false),
    ("requestsHash", false),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub hash: [u8; 32],
    pub number: u64,
    pub timestamp: u64,
    pub state_root: [u8; 32],
}

pub fn header(v: &Value) -> Result<Header> {
    let field = |k: &str| v.get(k).and_then(Value::as_str).ok_or_else(|| invalid(format!("header is missing {k}")));
    let encode = |k: &str, int: bool| -> Result<Vec<u8>> {
        match int {
            true => Ok(rlp::uint_be(&num::uint(&Value::String(field(k)?.into()), 256)?)),
            false => Ok(rlp::bytes(&num::hex_bytes(field(k)?)?)),
        }
    };
    let mut items = HEADER_FIELDS.iter().map(|(k, int)| encode(k, *int)).collect::<Result<Vec<_>>>()?;
    let present: Vec<bool> = HEADER_FORKS.iter().map(|(k, _)| v.get(k).is_some_and(|x| !x.is_null())).collect();
    let count = present.iter().take_while(|p| **p).count();
    if present[count..].iter().any(|p| *p) {
        return Err(invalid("header fork fields are not contiguous"));
    }
    for (k, int) in &HEADER_FORKS[..count] {
        items.push(encode(k, *int)?);
    }
    let hash = keccak256(&rlp::list(&items));
    let claimed = hash32(&num::hex_bytes(field("hash")?)?)?;
    if hash != claimed {
        return Err(invalid("header fields do not hash to the claimed block hash"));
    }
    let small = |k: &str| num::u64(&Value::String(field(k)?.into()));
    Ok(Header {
        hash,
        number: small("number")?,
        timestamp: small("timestamp")?,
        state_root: hash32(&num::hex_bytes(field("stateRoot")?)?)?,
    })
}

fn hex_list(v: &Value, what: &str) -> Result<Vec<Vec<u8>>> {
    v.as_array()
        .ok_or_else(|| invalid(format!("{what} must be a list of hex nodes")))?
        .iter()
        .map(|n| num::hex_bytes(n.as_str().ok_or_else(|| invalid(format!("{what} nodes must be hex strings")))?))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenBalance {
    pub token: String,
    pub holder: String,
    pub block: u64,
    pub block_hash: [u8; 32],
    pub units: u128,
    pub usd: Usd,
    pub blacklisted: bool,
    pub implementation: String,
}

fn slot_key(v: &Value) -> Option<[u8; 32]> {
    let raw = num::hex_bytes(v.as_str()?).ok()?;
    let trimmed = &raw[raw.iter().position(|b| *b != 0).unwrap_or(raw.len())..];
    (trimmed.len() <= 32).then(|| {
        let mut out = [0u8; 32];
        out[32 - trimmed.len()..].copy_from_slice(trimmed);
        out
    })
}

pub fn dollar_balance(token: &str, holder: &str, header_json: &Value, proof_json: &Value) -> Result<ProvenBalance> {
    dollar_balance_at(token, holder, &header(header_json)?, proof_json)
}

pub fn dollar_balance_trusted(
    token: &str,
    holder: &str,
    header_json: &Value,
    proof_json: &Value,
    trusted_hash: &[u8; 32],
) -> Result<ProvenBalance> {
    let h = header(header_json)?;
    if h.hash != *trusted_hash {
        return Err(invalid("header is not the block the light client trusts"));
    }
    dollar_balance_at(token, holder, &h, proof_json)
}

impl ProvenBalance {
    pub fn to_json(&self, trusted: bool) -> Value {
        serde_json::json!({
            "token": self.token,
            "holder": self.holder,
            "block": self.block,
            "blockHash": format!("0x{}", hex::encode(self.block_hash)),
            "units": self.units.to_string(),
            "usd": crate::dollars::api::usd_json(self.usd),
            "blacklisted": self.blacklisted,
            "implementation": self.implementation,
            "headerTrusted": trusted,
        })
    }
}

pub fn prove_json(
    token: &str,
    holder: &str,
    header_json: &Value,
    proof_json: &Value,
    trusted: Option<&str>,
) -> Result<Value> {
    match trusted {
        None => Ok(dollar_balance(token, holder, header_json, proof_json)?.to_json(false)),
        Some(t) => {
            let hash = hash32(&num::hex_bytes(t)?)?;
            Ok(dollar_balance_trusted(token, holder, header_json, proof_json, &hash)?.to_json(true))
        }
    }
}

pub fn dollar_balance_at(token: &str, holder: &str, h: &Header, proof_json: &Value) -> Result<ProvenBalance> {
    let coin = find(token)?;
    let layout = coin
        .proof
        .as_ref()
        .ok_or_else(|| invalid(format!("{} balances cannot be proven; use a quorum of sources", coin.id())))?;
    let contract = parse_ethereum(&coin.contract)?;
    let holder_addr = parse_ethereum(holder)?;
    if proof_json.get("address").and_then(Value::as_str).map(parse_ethereum).transpose()? != Some(contract) {
        return Err(invalid("proof is for a different contract"));
    }
    let acct = account(&h.state_root, &contract, &hex_list(&proof_json["accountProof"], "accountProof")?)?
        .ok_or_else(|| invalid("token contract does not exist at this block"))?;
    let slots = proof_json["storageProof"].as_array().ok_or_else(|| invalid("storageProof must be a list"))?;
    let mut balance_word = [0u8; 32];
    let balance_key =
        keccak256(&[[0u8; 12].as_slice(), &holder_addr, &[0u8; 24], &layout.balance_slot.to_be_bytes()].concat());
    let read = |key: &[u8; 32]| -> Result<[u8; 32]> {
        let entry = slots
            .iter()
            .find(|s| slot_key(&s["key"]) == Some(*key))
            .ok_or_else(|| invalid(format!("proof lacks storage slot 0x{}", hex::encode(key))))?;
        storage(&acct.storage_root, key, &hex_list(&entry["proof"], "storage proof")?)
    };
    balance_word.copy_from_slice(&read(&balance_key)?);
    let implementation_word = read(&IMPLEMENTATION_SLOT)?;
    if implementation_word[..12] != [0; 12] {
        return Err(invalid("implementation slot does not hold an address"));
    }
    let implementation: [u8; 20] = implementation_word[12..].try_into().unwrap();
    if implementation != parse_ethereum(&layout.implementation)? {
        return Err(invalid(format!(
            "{} implementation changed to {}; the storage layout is no longer known, fall back to quorum",
            coin.id(),
            eip55(&implementation)
        )));
    }
    let blacklisted = balance_word[0] & 0x80 != 0;
    let masked: Vec<u8> = balance_word.iter().zip(BALANCE_MASK).map(|(a, m)| a & m).collect();
    if masked[..16] != [0; 16] {
        return Err(invalid("proven balance exceeds any real supply"));
    }
    let units = u128::from_be_bytes(masked[16..].try_into().unwrap());
    Ok(ProvenBalance {
        token: coin.id(),
        holder: eip55(&holder_addr),
        block: h.number,
        block_hash: h.hash,
        units,
        usd: coin.to_usd(units)?,
        blacklisted,
        implementation: eip55(&implementation),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rlp_rejects_non_canonical() {
        assert_eq!(decode(&[0x83, b'd', b'o', b'g']).unwrap(), Rlp::Bytes(b"dog"));
        assert_eq!(decode(&[0xc0]).unwrap(), Rlp::List(vec![]));
        for bad in [
            &[0x81, 0x05][..],
            &[0xb8, 0x01, 0x00],
            &[0xb9, 0x00, 0x38],
            &[0x83, b'd', b'o'],
            &[0x83, b'd', b'o', b'g', 0x00],
            &[0xf8, 0x02, 0x01, 0x02],
            &[],
        ] {
            assert!(decode(bad).is_err(), "{bad:02x?}");
        }
        let deep = [vec![0xc1u8; 12], vec![0xc0]].concat();
        assert!(decode(&deep).is_err());
    }

    #[test]
    fn implementation_slot_is_eip1967() {
        let mut h = keccak256(b"org.zeppelinos.proxy.implementation");
        assert_eq!(h, IMPLEMENTATION_SLOT, "USDC uses the zeppelinos unstructured slot");
        h[31] ^= 1;
        assert_ne!(h, IMPLEMENTATION_SLOT);
    }
}
