use std::collections::HashSet;

use serde_json::Value;

use crate::address;
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::{dsha256, hash160, sha256, tagged};
use crate::num;
use crate::signing::{sign_prehash, taproot, Fields, Signed};
use crate::Chain;

const COIN: u64 = 100_000_000;
const SIGHASH_ALL: u32 = 0x01;
const SIGHASH_FORKID: u32 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Segwit,
    ForkId,
    Legacy,
}

struct Params {
    kind: Kind,
    version: u32,
    rbf: bool,
    p2pkh: u8,
    p2sh: u8,
    hrp: &'static str,
    max_money: u64,
    max_fee_rate: u64,
}

fn params(chain: Chain) -> Result<Params> {
    let p = |kind, version, rbf, p2pkh, p2sh, hrp, coins: u64, max_fee_rate| Params {
        kind,
        version,
        rbf,
        p2pkh,
        p2sh,
        hrp,
        max_money: coins * COIN,
        max_fee_rate,
    };
    Ok(match chain {
        Chain::Bitcoin => p(Kind::Segwit, 2, true, 0x00, 0x05, "bc", 21_000_000, 10_000),
        Chain::Litecoin => p(Kind::Segwit, 2, true, 0x30, 0x32, "ltc", 84_000_000, 10_000),
        Chain::BitcoinCash => p(Kind::ForkId, 2, false, 0, 0, "bitcoincash", 21_000_000, 10_000),
        Chain::Dogecoin => p(Kind::Legacy, 1, false, 0x1e, 0x16, "", 10_000_000_000, 1_000_000),
        _ => return Err(invalid(format!("{chain:?} is not a UTXO chain"))),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub txid: [u8; 32],
    pub vout: u32,
    pub sequence: u32,
    pub value: u64,
    pub change: bool,
    pub index: u32,
    pub taproot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub value: u64,
    pub script: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub chain: Chain,
    pub version: u32,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub locktime: u32,
    pub fee: u64,
}

pub type KeyFn<'a> = dyn Fn(bool, bool, u32) -> Result<SecpKey> + 'a;

impl Transaction {
    pub fn from_json(chain: Chain, tx: &Value, key: &KeyFn) -> Result<Self> {
        let p = params(chain)?;
        let tx = Fields::new(tx, &["inputs", "outputs", "fee", "locktime"])?;
        let list = |k: &str| {
            tx.get(k)
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty())
                .ok_or_else(|| invalid(format!("{k} must be a non-empty array")))
        };
        let amount = |v: Option<&Value>, what: &str| {
            let n = num::u64(v.ok_or_else(|| invalid(format!("missing {what}")))?)?;
            match n {
                1.. if n <= p.max_money => Ok(n),
                _ => Err(invalid(format!("{what} {n} outside 1..={}", p.max_money))),
            }
        };
        let locktime = tx.get("locktime").map(num::u64).transpose()?.unwrap_or(0);
        let locktime = u32::try_from(locktime).map_err(|_| invalid("locktime exceeds u32"))?;
        let sequence = match (p.rbf, locktime) {
            (true, _) => 0xffff_fffd,
            (false, 0) => 0xffff_ffff,
            (false, _) => 0xffff_fffe,
        };

        let mut seen = HashSet::new();
        let inputs = list("inputs")?
            .iter()
            .map(|i| {
                let i = Fields::new(i, &["txid", "vout", "value", "change", "index", "prevTx", "taproot"])?;
                let mut txid: [u8; 32] = i
                    .get("txid")
                    .and_then(Value::as_str)
                    .and_then(|s| hex::decode(s).ok())
                    .and_then(|b| b.try_into().ok())
                    .ok_or_else(|| invalid("input txid must be 64 hex characters"))?;
                txid.reverse();
                let vout = u32_field(i.get("vout"), "vout")?;
                if !seen.insert((txid, vout)) {
                    return Err(invalid("duplicate input"));
                }
                let input = Input {
                    txid,
                    vout,
                    sequence,
                    value: amount(i.get("value"), "input value")?,
                    change: i
                        .get("change")
                        .map(|c| c.as_bool().ok_or_else(|| invalid("change must be bool")))
                        .transpose()?
                        .unwrap_or(false),
                    index: i.get("index").map(|v| u32_field(Some(v), "index")).transpose()?.unwrap_or(0),
                    taproot: taproot_flag(chain, i.bool("taproot")?)?,
                };
                if input.index >= 0x8000_0000 {
                    return Err(invalid("input index must be non-hardened"));
                }
                match (p.kind, i.get("prevTx")) {
                    (Kind::Legacy, None) => {
                        Err(invalid("legacy inputs need prevTx: the signature does not commit to the amount"))
                    }
                    (_, Some(raw)) => {
                        let raw = raw
                            .as_str()
                            .and_then(|s| hex::decode(s).ok())
                            .ok_or_else(|| invalid("prevTx must be hex"))?;
                        let prev = decode(&raw)?;
                        let out = prev.outputs.get(vout as usize).ok_or_else(|| invalid("vout not in prevTx"))?;
                        let own = spend_script(p.kind, input.taproot, &key(input.taproot, input.change, input.index)?)?;
                        match (prev.txid == txid, out.value == input.value, out.script == own) {
                            (false, _, _) => Err(invalid("prevTx does not hash to txid")),
                            (_, false, _) => Err(invalid("input value disagrees with prevTx")),
                            (_, _, false) => Err(invalid("prevTx output does not pay this key")),
                            _ => Ok(input),
                        }
                    }
                    _ => Ok(input),
                }
            })
            .collect::<Result<Vec<_>>>()?;

        let outputs = list("outputs")?
            .iter()
            .map(|o| {
                let o = Fields::new(o, &["address", "change", "value", "taproot"])?;
                let tr = taproot_flag(chain, o.bool("taproot")?)?;
                let script = match (o.get("address"), o.get("change")) {
                    (Some(_), _) if tr => return Err(invalid("taproot applies to change outputs only")),
                    (Some(a), None) => destination(&p, a.as_str().ok_or_else(|| invalid("address must be a string"))?)?,
                    (None, Some(c)) => spend_script(p.kind, tr, &key(tr, true, u32_field(Some(c), "change")?)?)?,
                    _ => return Err(invalid("output needs exactly one of address or change")),
                };
                let value = amount(o.get("value"), "output value")?;
                if value < dust(&p, &script) {
                    return Err(invalid(format!("output of {value} is below the dust limit {}", dust(&p, &script))));
                }
                Ok(Output { value, script })
            })
            .collect::<Result<Vec<_>>>()?;

        let total = |vals: Vec<u64>| {
            vals.into_iter()
                .try_fold(0u64, u64::checked_add)
                .filter(|t| *t <= p.max_money)
                .ok_or_else(|| invalid("total exceeds supply"))
        };
        let total_in = total(inputs.iter().map(|i| i.value).collect())?;
        let total_out = total(outputs.iter().map(|o| o.value).collect())?;
        let fee = amount(tx.get("fee"), "fee")?;
        if total_out.checked_add(fee) != Some(total_in) {
            return Err(invalid(format!("inputs {total_in} != outputs {total_out} + fee {fee}")));
        }
        if fee >= total_out {
            return Err(invalid(format!("fee {fee} is not less than the amount sent {total_out}")));
        }
        Ok(Transaction { chain, version: p.version, inputs, outputs, locktime, fee })
    }

    pub fn sign(&self, key: &KeyFn) -> Result<Signed> {
        let p = params(self.chain)?;
        let kind = p.kind;
        let sighash = match kind {
            Kind::ForkId => SIGHASH_ALL | SIGHASH_FORKID,
            _ => SIGHASH_ALL,
        };
        let keys = self.inputs.iter().map(|i| key(i.taproot, i.change, i.index)).collect::<Result<Vec<_>>>()?;
        let prev_scripts =
            self.inputs.iter().zip(&keys).map(|(i, k)| spend_script(kind, i.taproot, k)).collect::<Result<Vec<_>>>()?;
        let mut script_sigs = vec![vec![]; self.inputs.len()];
        let mut witnesses = vec![];
        for (n, (input, k)) in self.inputs.iter().zip(&keys).enumerate() {
            if input.taproot {
                witnesses.push(vec![taproot::sign(k, &self.taproot_sighash(n, &prev_scripts))?.to_vec()]);
                continue;
            }
            let pubkey = k.public_compressed();
            let code = p2pkh_script(&hash160(&pubkey));
            let digest = match kind {
                Kind::Legacy => self.legacy_sighash(n, &code),
                _ => dsha256(&self.bip143_preimage(n, &code, sighash)?),
            };
            let mut sig = sign_prehash(k, &digest).der();
            sig.push(sighash as u8);
            match kind {
                Kind::Segwit => witnesses.push(vec![sig, pubkey.to_vec()]),
                _ => script_sigs[n] = [push(&sig), push(&pubkey)].concat(),
            }
        }
        let stripped = self.serialize(&script_sigs, &[]);
        let raw = self.serialize(&script_sigs, &witnesses);
        let vsize = vsize(stripped.len(), raw.len());
        let rate = self.fee.div_ceil(vsize);
        if self.fee < vsize {
            return Err(invalid(format!("fee {} is below the 1 per vbyte relay minimum for {vsize} vbytes", self.fee)));
        }
        if rate > p.max_fee_rate {
            return Err(invalid(format!("fee rate {rate} per vbyte exceeds the cap {}", p.max_fee_rate)));
        }
        let mut id = dsha256(&stripped);
        id.reverse();
        Ok(Signed { vsize: Some(vsize), ..Signed::new(raw, hex::encode(id)) })
    }

    pub fn bip143_preimage(&self, n: usize, script_code: &[u8], sighash: u32) -> Result<Vec<u8>> {
        let input = self.inputs.get(n).ok_or_else(|| invalid(format!("input {n} out of range")))?;
        let prevouts: Vec<u8> =
            self.inputs.iter().flat_map(|i| [&i.txid[..], &i.vout.to_le_bytes()].concat()).collect();
        let sequences: Vec<u8> = self.inputs.iter().flat_map(|i| i.sequence.to_le_bytes()).collect();
        let outputs: Vec<u8> = self.outputs.iter().flat_map(output).collect();
        Ok([
            &self.version.to_le_bytes()[..],
            &dsha256(&prevouts),
            &dsha256(&sequences),
            &input.txid,
            &input.vout.to_le_bytes(),
            &script(script_code),
            &input.value.to_le_bytes(),
            &input.sequence.to_le_bytes(),
            &dsha256(&outputs),
            &self.locktime.to_le_bytes(),
            &sighash.to_le_bytes(),
        ]
        .concat())
    }

    pub fn taproot_sighash(&self, n: usize, prev_scripts: &[Vec<u8>]) -> [u8; 32] {
        let sha = |b: Vec<u8>| sha256(&b);
        let prevouts = sha(self.inputs.iter().flat_map(|i| [&i.txid[..], &i.vout.to_le_bytes()].concat()).collect());
        let amounts = sha(self.inputs.iter().flat_map(|i| i.value.to_le_bytes()).collect());
        let scripts = sha(prev_scripts.iter().flat_map(|s| script(s)).collect());
        let sequences = sha(self.inputs.iter().flat_map(|i| i.sequence.to_le_bytes()).collect());
        let outputs = sha(self.outputs.iter().flat_map(output).collect());
        tagged(
            "TapSighash",
            &[
                &[0, 0],
                &self.version.to_le_bytes(),
                &self.locktime.to_le_bytes(),
                &prevouts,
                &amounts,
                &scripts,
                &sequences,
                &outputs,
                &[0],
                &(n as u32).to_le_bytes(),
            ],
        )
    }

    fn legacy_sighash(&self, n: usize, script_code: &[u8]) -> [u8; 32] {
        let script_sigs: Vec<Vec<u8>> =
            (0..self.inputs.len()).map(|i| if i == n { script_code.to_vec() } else { vec![] }).collect();
        dsha256(&[self.serialize(&script_sigs, &[]), SIGHASH_ALL.to_le_bytes().to_vec()].concat())
    }

    fn serialize(&self, script_sigs: &[Vec<u8>], witnesses: &[Vec<Vec<u8>>]) -> Vec<u8> {
        let mut out = self.version.to_le_bytes().to_vec();
        if !witnesses.is_empty() {
            out.extend([0x00, 0x01]);
        }
        out.extend(compact_size(self.inputs.len() as u64));
        for (i, s) in self.inputs.iter().zip(script_sigs) {
            out.extend([&i.txid[..], &i.vout.to_le_bytes(), &script(s), &i.sequence.to_le_bytes()].concat());
        }
        out.extend(compact_size(self.outputs.len() as u64));
        out.extend(self.outputs.iter().flat_map(output));
        for stack in witnesses {
            out.extend(compact_size(stack.len() as u64));
            out.extend(stack.iter().flat_map(|item| script(item)));
        }
        out.extend(self.locktime.to_le_bytes());
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub txid: [u8; 32],
    pub outputs: Vec<Output>,
}

pub fn decode(raw: &[u8]) -> Result<Decoded> {
    let tx = parse_tx(raw)?;
    Ok(Decoded { txid: tx.txid, outputs: tx.outputs })
}

pub(crate) struct RawInput {
    pub txid: [u8; 32],
    pub vout: u32,
    pub script_sig: Vec<u8>,
    pub sequence: u32,
}

pub(crate) struct RawTx {
    pub version: u32,
    pub inputs: Vec<RawInput>,
    pub outputs: Vec<Output>,
    pub has_witness: bool,
    pub locktime: u32,
    pub txid: [u8; 32],
}

pub(crate) fn parse_tx(raw: &[u8]) -> Result<RawTx> {
    let mut r = Reader::new(raw);
    let version = r.u32()?;
    let has_witness = raw.get(4..6) == Some(&[0, 1]);
    if has_witness {
        r.take(2)?;
    }
    let body = r.pos;
    let mut inputs = vec![];
    for _ in 0..r.compact()? {
        let txid = r.take(32)?.try_into().unwrap();
        let vout = r.u32()?;
        let len = r.compact()?;
        let script_sig = r.take(len)?.to_vec();
        inputs.push(RawInput { txid, vout, script_sig, sequence: r.u32()? });
    }
    let mut outputs = vec![];
    for _ in 0..r.compact()? {
        let value = r.u64()?;
        let len = r.compact()?;
        outputs.push(Output { value, script: r.take(len)?.to_vec() });
    }
    let body = body..r.pos;
    if has_witness {
        for _ in 0..inputs.len() {
            for _ in 0..r.compact()? {
                let len = r.compact()?;
                r.take(len)?;
            }
        }
    }
    let locktime = r.u32()?;
    if !r.done() {
        return Err(invalid("trailing bytes after transaction"));
    }
    let stripped = [&raw[..4], &raw[body], &raw[raw.len() - 4..]].concat();
    Ok(RawTx { version, inputs, outputs, has_witness, locktime, txid: dsha256(&stripped) })
}

pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pub pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    pub fn done(&self) -> bool {
        self.pos == self.buf.len()
    }

    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.buf[self.pos..];
        self.pos = self.buf.len();
        s
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

impl Reader<'_> {
    pub fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end =
            self.pos.checked_add(n).filter(|e| *e <= self.buf.len()).ok_or_else(|| invalid("truncated transaction"))?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    pub fn compact(&mut self) -> Result<usize> {
        let (n, min) = match self.take(1)?[0] {
            0xfd => (u64::from(u16::from_le_bytes(self.take(2)?.try_into().unwrap())), 0xfd),
            0xfe => (u64::from(u32::from_le_bytes(self.take(4)?.try_into().unwrap())), 0x1_0000),
            0xff => (u64::from_le_bytes(self.take(8)?.try_into().unwrap()), 0x1_0000_0000),
            b => (u64::from(b), 0),
        };
        if n < min {
            return Err(invalid("non-canonical compact size"));
        }
        usize::try_from(n).ok().filter(|n| *n <= self.buf.len()).ok_or_else(|| invalid("truncated transaction"))
    }
}

pub(crate) fn output_script(chain: Chain, addr: &str) -> Result<Vec<u8>> {
    destination(&params(chain)?, addr)
}

fn destination(p: &Params, addr: &str) -> Result<Vec<u8>> {
    if p.kind == Kind::ForkId {
        return match address::decode_cashaddr(addr, p.hrp)? {
            (0, h) if h.len() == 20 => Ok(p2pkh_script(&h)),
            (1, h) if h.len() == 20 => Ok([&[0xa9, 0x14][..], &h, &[0x87]].concat()),
            (1, h) if h.len() == 32 => Ok([&[0xaa, 0x20][..], &h, &[0x87]].concat()),
            _ => Err(invalid(format!("unsupported cashaddr type: {addr}"))),
        };
    }
    if !p.hrp.is_empty() && addr.to_ascii_lowercase().starts_with(&format!("{}1", p.hrp)) {
        let (hrp, version, program) = bech32::segwit::decode(addr).map_err(|e| invalid(format!("{addr}: {e}")))?;
        return match (hrp.to_lowercase() == p.hrp, version.to_u8(), program.len()) {
            (false, _, _) => Err(invalid(format!("{addr} is for another network"))),
            (_, 0, n) => Ok([&[0x00, n as u8][..], &program].concat()),
            (_, 1, 32) => Ok([&[0x51, 0x20][..], &program].concat()),
            _ => Err(invalid(format!("refusing unknown witness program: {addr}"))),
        };
    }
    let payload = address::decode_base58check(addr)?;
    match (payload.split_first(), payload.len()) {
        (Some((v, h)), 21) if *v == p.p2pkh => Ok(p2pkh_script(h)),
        (Some((v, h)), 21) if *v == p.p2sh => Ok([&[0xa9, 0x14][..], h, &[0x87]].concat()),
        _ => Err(invalid(format!("{addr} is not an address on this network"))),
    }
}

fn dust(p: &Params, script: &[u8]) -> u64 {
    if p.kind == Kind::Legacy {
        return COIN / 100;
    }
    let witness = script.len() >= 4
        && (script[0] == 0 || (0x51..=0x60).contains(&script[0]))
        && script[1] as usize == script.len() - 2;
    (8 + 1 + script.len() as u64 + if witness { 67 } else { 148 }) * 3
}

fn taproot_flag(chain: Chain, flag: Option<bool>) -> Result<bool> {
    match (chain, flag.unwrap_or(false)) {
        (Chain::Bitcoin, t) => Ok(t),
        (_, false) => Ok(false),
        _ => Err(invalid(format!("taproot is only supported on bitcoin, not {chain:?}"))),
    }
}

fn spend_script(kind: Kind, taproot: bool, key: &SecpKey) -> Result<Vec<u8>> {
    match taproot {
        true => taproot::script(key),
        false => Ok(own_script(kind, &key.public_compressed())),
    }
}

fn own_script(kind: Kind, pubkey: &[u8; 33]) -> Vec<u8> {
    match kind {
        Kind::Segwit => [&[0x00, 0x14][..], &hash160(pubkey)].concat(),
        _ => p2pkh_script(&hash160(pubkey)),
    }
}

fn u32_field(v: Option<&Value>, what: &str) -> Result<u32> {
    u32::try_from(num::u64(v.ok_or_else(|| invalid(format!("missing {what}")))?)?)
        .map_err(|_| invalid(format!("{what} exceeds u32")))
}

pub(crate) fn vsize(stripped: usize, total: usize) -> u64 {
    ((stripped * 3 + total) as u64).div_ceil(4)
}

pub fn p2pkh_script(hash: &[u8]) -> Vec<u8> {
    [&[0x76, 0xa9, 0x14][..], hash, &[0x88, 0xac]].concat()
}

pub fn compact_size(n: u64) -> Vec<u8> {
    match n {
        0..=0xfc => vec![n as u8],
        0xfd..=0xffff => [&[0xfd][..], &(n as u16).to_le_bytes()].concat(),
        0x1_0000..=0xffff_ffff => [&[0xfe][..], &(n as u32).to_le_bytes()].concat(),
        _ => [&[0xff][..], &n.to_le_bytes()].concat(),
    }
}

pub(crate) fn script(s: &[u8]) -> Vec<u8> {
    [compact_size(s.len() as u64), s.to_vec()].concat()
}

fn push(data: &[u8]) -> Vec<u8> {
    [&[data.len() as u8][..], data].concat()
}

pub(crate) fn output(o: &Output) -> Vec<u8> {
    [&o.value.to_le_bytes()[..], &script(&o.script)].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(char::is_whitespace, "")).unwrap()
    }

    #[test]
    fn bip143_p2wpkh_vector() {
        let input = |txid: &str, vout, sequence, value| Input {
            txid: h(txid).try_into().unwrap(),
            vout,
            sequence,
            value,
            change: false,
            index: 0,
            taproot: false,
        };
        let output = |value, s: &str| Output { value, script: h(s) };
        let mut tx = Transaction {
            chain: Chain::Bitcoin,
            version: 1,
            inputs: vec![
                input("fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f", 0, 0xffffffee, 625_000_000),
                input("ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a", 1, 0xffffffff, 600_000_000),
            ],
            outputs: vec![
                output(112340000, "76a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac"),
                output(223450000, "76a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac"),
            ],
            locktime: 0x11,
            fee: 0,
        };
        let key = SecpKey::from_bytes(&h("619c335025c7f4012e556c2a58b2506e30b8511b53ade95ea316fd8c3286feb9")).unwrap();
        let code = p2pkh_script(&hash160(&key.public_compressed()));
        let pre = tx.bip143_preimage(1, &code, SIGHASH_ALL).unwrap();
        assert_eq!(
            pre,
            h("0100000096b827c8483d4e9b96712b6713a7b68d6e8003a781feba36c31143470b4efd37
               52b0a642eea2fb7ae638c36f6252b6750293dbe574a806984b8e4d8548339a3b
               ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a01000000
               1976a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac 0046c32300000000 ffffffff
               863ef3e1a92afbfdb97f31ad0fc7683ee943e9abcf2501590ff8f6551f47e5e5 11000000 01000000")
        );
        let digest = dsha256(&pre);
        assert_eq!(hex::encode(digest), "c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670");
        let mut sig = sign_prehash(&key, &digest).der();
        sig.push(1);
        assert_eq!(
            sig,
            h("304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366d7f01cc44a
               0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee01")
        );
        tx.inputs[1].value += 1;
        assert_ne!(dsha256(&tx.bip143_preimage(1, &code, SIGHASH_ALL).unwrap()), digest);
        assert!(tx.bip143_preimage(2, &code, SIGHASH_ALL).is_err());
    }

    #[test]
    fn compact_size_roundtrip_and_canonicality() {
        for (n, want) in [(0xfc, "fc"), (0xfd, "fdfd00"), (0xffff, "fdffff"), (0x10000, "fe00000100")] {
            assert_eq!(hex::encode(compact_size(n)), want);
        }
        let mut r = Reader { buf: &[0xfd, 0x10, 0x00], pos: 0 };
        assert!(r.compact().is_err());
    }

    #[test]
    fn decode_rejects_malformed() {
        assert!(decode(&[]).is_err());
        let input = format!("01 {} 00000000 00 ffffffff", "11".repeat(32));
        assert!(decode(&h(&format!("01000000 {input} 01 ffffffffffffffff 00 00000000"))).is_ok());
        assert!(decode(&h(&format!("01000000 {input} 01 ffffffffffffffff 05 00 00000000"))).is_err());
        assert!(decode(&h(&format!("01000000 {input} 01 ffffffffffffffff 00 00000000 00"))).is_err());
        assert!(decode(&h("01000000 00 00 00000000 00")).is_err());
    }

    #[test]
    fn dust_matches_bitcoin_core() {
        let p = params(Chain::Bitcoin).unwrap();
        let s = |hex: &str| h(hex);
        assert_eq!(dust(&p, &p2pkh_script(&[0; 20])), 546);
        assert_eq!(dust(&p, &s(&format!("a914{}87", "00".repeat(20)))), 540);
        assert_eq!(dust(&p, &s(&format!("0014{}", "00".repeat(20)))), 294);
        assert_eq!(dust(&p, &s(&format!("0020{}", "00".repeat(32)))), 330);
        assert_eq!(dust(&p, &s(&format!("5120{}", "00".repeat(32)))), 330);
    }
}
