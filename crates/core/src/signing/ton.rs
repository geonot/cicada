use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde_json::Value;

use crate::address::{crc16_xmodem, ungroup};
use crate::derivation::EdKey;
use crate::error::{invalid, Error, Result};
use crate::hash::sha256;
use crate::signing::{hex_fixed, positive, Fields, Signed};

const WALLET_ID: u32 = 698_983_191;
const SEND_MODE: u128 = 3;
const MAX_COINS: u128 = (1 << 120) - 1;
const MAX_COMMENT: usize = 1024;
const JETTON_TRANSFER: u32 = 0x0f8a_7ea5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    bits: Vec<bool>,
    refs: Vec<Cell>,
    hash: [u8; 32],
    depth: u16,
}

impl Cell {
    fn new(bits: Vec<bool>, refs: Vec<Cell>) -> Result<Self> {
        if bits.len() > 1023 || refs.len() > 4 {
            return Err(Error::Crypto("TON cell overflow".into()));
        }
        let depth = refs.iter().map(|r| r.depth + 1).max().unwrap_or(0);
        let mut repr = vec![refs.len() as u8, (bits.len().div_ceil(8) + bits.len() / 8) as u8];
        repr.extend(padded(&bits));
        refs.iter().for_each(|r| repr.extend(r.depth.to_be_bytes()));
        refs.iter().for_each(|r| repr.extend(r.hash));
        Ok(Cell { hash: sha256(&repr), bits, refs, depth })
    }

    pub fn hash(&self) -> [u8; 32] {
        self.hash
    }

    pub fn depth(&self) -> u16 {
        self.depth
    }
}

#[derive(Default)]
struct Builder {
    bits: Vec<bool>,
    refs: Vec<Cell>,
}

impl Builder {
    fn uint(mut self, v: u128, n: usize) -> Self {
        self.bits.extend((0..n).rev().map(|i| i < 128 && v >> i & 1 == 1));
        self
    }

    fn bytes(self, b: &[u8]) -> Self {
        b.iter().fold(self, |s, x| s.uint((*x).into(), 8))
    }

    fn coins(self, v: u128) -> Self {
        let len = (128 - v.leading_zeros() as usize).div_ceil(8);
        self.uint(len as u128, 4).uint(v, len * 8)
    }

    fn address(self, (workchain, hash): Address) -> Self {
        self.uint(0b100, 3).uint(u128::from(workchain as u8), 8).bytes(&hash)
    }

    fn reference(mut self, c: Cell) -> Self {
        self.refs.push(c);
        self
    }

    fn append(mut self, bits: &[bool], refs: &[Cell]) -> Self {
        self.bits.extend(bits);
        self.refs.extend_from_slice(refs);
        self
    }

    fn available(&self) -> usize {
        1023 - self.bits.len()
    }

    fn body(self, body: Cell) -> Self {
        match self.available() > body.bits.len() && self.refs.len() + body.refs.len() <= 4 {
            true => self.uint(0, 1).append(&body.bits, &body.refs),
            false => self.uint(1, 1).reference(body),
        }
    }

    fn cell(self) -> Result<Cell> {
        Cell::new(self.bits, self.refs)
    }
}

fn padded(bits: &[bool]) -> Vec<u8> {
    let mut b = bits.to_vec();
    if !b.len().is_multiple_of(8) {
        b.push(true);
        b.resize(b.len().div_ceil(8) * 8, false);
    }
    b.chunks(8).map(|c| c.iter().fold(0u8, |a, bit| a << 1 | *bit as u8)).collect()
}

fn wallet_code() -> &'static Cell {
    static CODE: OnceLock<Cell> = OnceLock::new();
    CODE.get_or_init(|| deserialize(include_bytes!("ton_v4r2.boc")).expect("embedded wallet v4r2 code is valid"))
}

fn state_init(public: &[u8; 32]) -> Result<Builder> {
    let data = Builder::default().uint(0, 32).uint(WALLET_ID.into(), 32).bytes(public).uint(0, 1).cell()?;
    Ok(Builder::default().uint(0b00110, 5).reference(wallet_code().clone()).reference(data))
}

pub fn account_id(public: &[u8; 32]) -> [u8; 32] {
    state_init(public).and_then(Builder::cell).expect("wallet state init fits in a cell").hash
}

type Address = (i8, [u8; 32]);

fn coins(f: &Fields, k: &str) -> Result<u128> {
    match f.u128(k)? {
        n if n > MAX_COINS => Err(invalid(format!("{k} exceeds the TON coin encoding"))),
        n => Ok(n),
    }
}

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let jetton = tx.get("jettonWallet").is_some();
    let allowed: &[&str] = match jetton {
        true => &[
            "jettonWallet",
            "to",
            "amount",
            "tonAmount",
            "forwardTonAmount",
            "queryId",
            "seqno",
            "validUntil",
            "comment",
        ],
        false => &["to", "amount", "seqno", "validUntil", "comment", "bounce"],
    };
    let f = Fields::new(tx, allowed)?;
    let public = key.public();
    let own = (0, account_id(&public));
    let seqno = f.u32("seqno")?;
    let valid_until = positive("validUntil", f.u32("validUntil")?)?;
    let comment = match f.opt("comment", Fields::str)? {
        Some(c) if c.len() > MAX_COMMENT => return Err(invalid(format!("comment exceeds {MAX_COMMENT} bytes"))),
        Some(c) => Some(string_tail(Builder::default().uint(0, 32), c.as_bytes())?.cell()?),
        None => None,
    };
    let (dest, value, bounce, body) = match jetton {
        true => jetton_transfer(&f, own, comment)?,
        false => {
            let (dest, bounceable) = parse_address(f.str("to")?)?;
            let body = comment.map_or_else(|| Builder::default().cell(), Ok)?;
            (dest, positive("amount", coins(&f, "amount")?)?, f.bool("bounce")?.unwrap_or(bounceable), body)
        }
    };
    let message = Builder::default()
        .uint(0, 1)
        .uint(1, 1)
        .uint(bounce.into(), 1)
        .uint(0, 1)
        .uint(0, 2)
        .address(dest)
        .coins(value)
        .uint(0, 1)
        .coins(0)
        .coins(0)
        .uint(0, 64)
        .uint(0, 32)
        .uint(0, 1)
        .body(body)
        .cell()?;
    let signing = Builder::default()
        .uint(WALLET_ID.into(), 32)
        .uint(valid_until.into(), 32)
        .uint(seqno.into(), 32)
        .uint(0, 8)
        .uint(SEND_MODE, 8)
        .reference(message);
    let signature = key.sign(&Cell::new(signing.bits.clone(), signing.refs.clone())?.hash);
    let body = Builder::default().bytes(&signature).append(&signing.bits, &signing.refs).cell()?;

    let mut ext = Builder::default().uint(0b10, 2).uint(0, 2).address(own).coins(0);
    ext = match seqno {
        0 => {
            let init = state_init(&public)?;
            ext = ext.uint(1, 1);
            match ext.available() - 2 < init.bits.len() + body.bits.len() {
                true => ext.uint(1, 1).reference(init.cell()?),
                false => ext.uint(0, 1).append(&init.bits, &init.refs),
            }
        }
        _ => ext.uint(0, 1),
    };
    let ext = ext.body(body).cell()?;
    Ok(Signed::new(serialize(&ext), hex::encode(ext.hash)))
}

fn jetton_transfer(f: &Fields, own: Address, comment: Option<Cell>) -> Result<(Address, u128, bool, Cell)> {
    let (wallet, _) = parse_address(f.str("jettonWallet")?)?;
    let (to, _) = parse_address(f.str("to")?)?;
    if wallet == own || to == own || to == wallet {
        return Err(invalid("jettonWallet, to and the sending wallet must all differ"));
    }
    let amount = positive("amount", coins(f, "amount")?)?;
    let ton = positive("tonAmount", coins(f, "tonAmount")?)?;
    let forward = f.opt("forwardTonAmount", coins)?.unwrap_or(0);
    if forward >= ton {
        return Err(invalid(format!("forwardTonAmount {forward} must be below tonAmount {ton}")));
    }
    if comment.is_some() && forward == 0 {
        return Err(invalid("a jetton comment is only delivered with forwardTonAmount > 0"));
    }
    let query_id = f.opt("queryId", Fields::u64)?.unwrap_or(0);
    let body = Builder::default()
        .uint(JETTON_TRANSFER.into(), 32)
        .uint(query_id.into(), 64)
        .coins(amount)
        .address(to)
        .address(own)
        .uint(0, 1)
        .coins(forward);
    let body = match comment {
        Some(c) => body.uint(1, 1).reference(c),
        None => body.uint(0, 1),
    };
    Ok((wallet, ton, true, body.cell()?))
}

fn string_tail(b: Builder, s: &[u8]) -> Result<Builder> {
    let fits = b.available() / 8;
    match s.len() > fits {
        true => {
            let rest = string_tail(Builder::default(), &s[fits..])?.cell()?;
            Ok(b.bytes(&s[..fits]).reference(rest))
        }
        false => Ok(b.bytes(s)),
    }
}

pub(crate) fn parse_address(s: &str) -> Result<(Address, bool)> {
    let bad = |why: &str| invalid(format!("{why}: {s}"));
    if let Some((wc, h)) = s.split_once(':') {
        let wc: i8 = wc.parse().map_err(|_| bad("bad workchain"))?;
        return match wc {
            0 | -1 if h.len() == 64 => Ok(((wc, hex_fixed("TON address", h)?), false)),
            _ => Err(bad("not a raw TON address")),
        };
    }
    let values = s
        .bytes()
        .map(|c| match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        })
        .collect::<Option<Vec<u8>>>()
        .filter(|v| v.len() == 48)
        .ok_or_else(|| bad("not a TON address"))?;
    let raw = ungroup(&values, 6).ok_or_else(|| bad("bad base64"))?;
    if crc16_xmodem(&raw[..34]).to_be_bytes() != raw[34..] {
        return Err(bad("bad checksum"));
    }
    let bounceable = match raw[0] {
        0x11 => true,
        0x51 => false,
        t if t & 0x80 != 0 => return Err(bad("testnet address")),
        _ => return Err(bad("unknown address flags")),
    };
    match raw[1] as i8 {
        wc @ (0 | -1) => Ok(((wc, raw[2..34].try_into().unwrap()), bounceable)),
        _ => Err(bad("unknown workchain")),
    }
}

pub fn serialize(root: &Cell) -> Vec<u8> {
    let mut cells: HashMap<[u8; 32], &Cell> = HashMap::new();
    let mut pending_order = vec![];
    let mut pending = vec![root];
    while !pending.is_empty() {
        let mut next = vec![];
        for c in pending {
            if cells.insert(c.hash, c).is_none() {
                pending_order.push(c.hash);
                next.extend(c.refs.iter());
            }
        }
        pending = next;
    }
    let mut open: HashSet<[u8; 32]> = pending_order.iter().copied().collect();
    let mut sorted = vec![];
    fn visit(h: [u8; 32], cells: &HashMap<[u8; 32], &Cell>, open: &mut HashSet<[u8; 32]>, sorted: &mut Vec<[u8; 32]>) {
        if open.remove(&h) {
            cells[&h].refs.iter().rev().for_each(|r| visit(r.hash, cells, open, sorted));
            sorted.push(h);
        }
    }
    for h in &pending_order {
        visit(*h, &cells, &mut open, &mut sorted);
    }
    sorted.reverse();
    let index: HashMap<[u8; 32], usize> = sorted.iter().enumerate().map(|(i, h)| (*h, i)).collect();

    let width = |n: usize| (usize::BITS - n.max(1).leading_zeros()).div_ceil(8) as usize;
    let size = width(sorted.len());
    let be = |n: usize, w: usize| (n as u64).to_be_bytes()[8 - w..].to_vec();
    let body: Vec<u8> = sorted
        .iter()
        .flat_map(|h| {
            let c = cells[h];
            let head = [c.refs.len() as u8, (c.bits.len().div_ceil(8) + c.bits.len() / 8) as u8];
            [head.to_vec(), padded(&c.bits), c.refs.iter().flat_map(|r| be(index[&r.hash], size)).collect()].concat()
        })
        .collect();
    let offset = width(body.len());
    let mut out = [0xb5, 0xee, 0x9c, 0x72, 0x40 | size as u8, offset as u8].to_vec();
    [sorted.len(), 1, 0].iter().for_each(|n| out.extend(be(*n, size)));
    out.extend(be(body.len(), offset));
    out.extend(be(0, size));
    out.extend(body);
    let crc = crc32c(&out);
    out.extend(crc.to_le_bytes());
    out
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(malformed)?;
        let s = self.buf.get(self.pos..end).ok_or_else(malformed)?;
        self.pos += n;
        Ok(s)
    }

    fn num(&mut self, n: usize) -> Result<usize> {
        let v = self.take(n)?.iter().fold(0u64, |a, x| a << 8 | u64::from(*x));
        usize::try_from(v).map_err(|_| malformed())
    }
}

fn malformed() -> Error {
    Error::Crypto("malformed BOC".into())
}

pub fn deserialize(boc: &[u8]) -> Result<Cell> {
    let mut r = Cursor { buf: boc, pos: 0 };
    if r.take(4)? != [0xb5, 0xee, 0x9c, 0x72] {
        return Err(malformed());
    }
    let flags = r.take(1)?[0];
    let (size, offset) = ((flags & 7) as usize, r.take(1)?[0] as usize);
    if !(1..=4).contains(&size) || !(1..=8).contains(&offset) {
        return Err(malformed());
    }
    let count = r.num(size)?;
    if r.num(size)? != 1 || r.num(size)? != 0 || count > boc.len() {
        return Err(malformed());
    }
    r.num(offset)?;
    let root = r.num(size)?;
    if flags & 0x80 != 0 {
        r.take(count.checked_mul(offset).ok_or_else(malformed)?)?;
    }
    let mut raw = vec![];
    for _ in 0..count {
        let (d1, d2) = (r.take(1)?[0], r.take(1)?[0] as usize);
        if d1 & 0xf8 != 0 {
            return Err(malformed());
        }
        let data = r.take(d2.div_ceil(2))?;
        let mut bits: Vec<bool> = data.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1)).collect();
        if d2 % 2 == 1 {
            let end = bits.iter().rposition(|b| *b).ok_or_else(malformed)?;
            bits.truncate(end);
        }
        let refs: Vec<usize> = (0..d1 & 7).map(|_| r.num(size)).collect::<Result<_>>()?;
        raw.push((bits, refs));
    }
    if flags & 0x40 != 0 {
        let body = &boc[..r.pos];
        if r.take(4)? != crc32c(body).to_le_bytes() {
            return Err(malformed());
        }
    }
    if r.pos != boc.len() {
        return Err(malformed());
    }
    let mut built: Vec<Option<Cell>> = vec![None; count];
    for i in (0..count).rev() {
        let (bits, refs) = std::mem::take(&mut raw[i]);
        let refs = refs
            .iter()
            .map(|r| built.get(*r).filter(|_| *r > i).cloned().flatten().ok_or_else(malformed))
            .collect::<Result<_>>()?;
        built[i] = Some(Cell::new(bits, refs)?);
    }
    built.get_mut(root).and_then(Option::take).ok_or_else(malformed)
}

fn crc32c(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| if c & 1 == 1 { c >> 1 ^ 0x82f6_3b78 } else { c >> 1 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_code_is_wallet_v4r2() {
        let code = wallet_code();
        assert_eq!(hex::encode(code.hash), "feb5ff6820e2ff0d9483e7e0d62c817d846789fb4ae580c878866d959dabd5c0");
        assert_eq!(code.depth, 7);
        assert_eq!(deserialize(&serialize(code)).unwrap(), *code);
    }

    #[test]
    fn crc32c_check_value() {
        assert_eq!(crc32c(b"123456789"), 0xe306_9283);
    }

    #[test]
    fn boc_rejects_corruption() {
        let boc = serialize(wallet_code());
        for i in [0, 4, 7, boc.len() / 2, boc.len() - 1] {
            let mut b = boc.clone();
            b[i] ^= 1;
            assert!(deserialize(&b).is_err(), "byte {i}");
        }
        assert!(deserialize(&boc[..boc.len() - 1]).is_err());
    }

    #[test]
    fn address_forms() {
        let raw = "0:6e55f7885c3f91f1a62c9bc3fd3d3e6cf8211d3bcdcecbdd0fa5c730de694943";
        let ((_, h), b) = parse_address("EQBuVfeIXD-R8aYsm8P9PT5s-CEdO83Oy90Ppccw3mlJQ3TB").unwrap();
        assert_eq!((format!("0:{}", hex::encode(h)), b), (raw.to_owned(), true));
        assert!(!parse_address("UQBuVfeIXD+R8aYsm8P9PT5s+CEdO83Oy90Ppccw3mlJQykE").unwrap().1);
        assert_eq!(parse_address(raw).unwrap().0 .1, h);
        for bad in [
            "EQBuVfeIXD-R8aYsm8P9PT5s-CEdO83Oy90Ppccw3mlJQ3TC",
            "kQAzWZa6nM5mJev91wGc7VCSfBoIsYRqKJpV78N8Add9-fTX",
            "1:6e55f7885c3f91f1a62c9bc3fd3d3e6cf8211d3bcdcecbdd0fa5c730de694943",
            "0:6e55",
        ] {
            assert!(parse_address(bad).is_err(), "{bad}");
        }
    }
}
