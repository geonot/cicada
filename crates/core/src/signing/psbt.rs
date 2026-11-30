use crate::address;
use crate::derivation::{derive_secp, SecpKey};
use crate::error::{invalid, Result};
use crate::hash::{dsha256, hash160};
use crate::seed::Seed;
use crate::signing::utxo::{self, compact_size, p2pkh_script, parse_tx, Input, Output, RawInput, RawTx, Reader};
use crate::signing::{sign_prehash, taproot, Signed};
use crate::Chain;

const MAGIC: &[u8; 5] = b"psbt\xff";
const MAX_MONEY: u64 = 21_000_000 * 100_000_000;
const MAX_FEE_RATE: u64 = 10_000;
const MAX_PATH: usize = 16;
const HARDENED: u32 = 0x8000_0000;
const KNOWN_INPUT_TYPES: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18];

pub type Map = Vec<(Vec<u8>, Vec<u8>)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Psbt {
    pub global: Map,
    pub inputs: Vec<Map>,
    pub outputs: Vec<Map>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewedOutput {
    pub address: Option<String>,
    pub script: Vec<u8>,
    pub value: u64,
    pub change: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPsbt {
    pub psbt: Vec<u8>,
    pub signed_inputs: Vec<u32>,
    pub fee: u64,
    pub outputs: Vec<ReviewedOutput>,
    pub tx: Option<Signed>,
}

fn get<'a>(map: &'a Map, key: &[u8]) -> Option<&'a [u8]> {
    map.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_slice())
}

fn typed(map: &Map, t: u8) -> impl Iterator<Item = (&[u8], &[u8])> {
    map.iter().filter(move |(k, _)| k[0] == t).map(|(k, v)| (&k[1..], v.as_slice()))
}

fn finalized(map: &Map) -> bool {
    get(map, &[7]).is_some() || get(map, &[8]).is_some()
}

impl Psbt {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let mut r = Reader::new(raw.strip_prefix(MAGIC).ok_or_else(|| invalid("not a PSBT"))?);
        let global = read_map(&mut r)?;
        let tx = parse_tx(get(&global, &[0]).ok_or_else(|| invalid("PSBT lacks the unsigned transaction"))?)?;
        if tx.has_witness || tx.inputs.iter().any(|i| !i.script_sig.is_empty()) {
            return Err(invalid("PSBT unsigned transaction carries signatures"));
        }
        if get(&global, &[0xfb]).is_some_and(|v| v != [0; 4]) {
            return Err(invalid("only PSBT version 0 is supported"));
        }
        let inputs = (0..tx.inputs.len()).map(|_| read_map(&mut r)).collect::<Result<Vec<_>>>()?;
        let outputs = (0..tx.outputs.len()).map(|_| read_map(&mut r)).collect::<Result<Vec<_>>>()?;
        if !r.done() {
            return Err(invalid("trailing bytes after PSBT"));
        }
        let single =
            |maps: &[Map], types: &[u8]| maps.iter().flatten().any(|(k, _)| types.contains(&k[0]) && k.len() != 1);
        if single(std::slice::from_ref(&global), &[0, 0xfb]) || single(&inputs, &[0, 1, 3, 7, 8]) {
            return Err(invalid("PSBT key of a single-value type carries key data"));
        }
        Ok(Psbt { global, inputs, outputs })
    }

    pub fn serialize(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        for map in std::iter::once(&self.global).chain(&self.inputs).chain(&self.outputs) {
            for (k, v) in map {
                out.extend(utxo::script(k));
                out.extend(utxo::script(v));
            }
            out.push(0);
        }
        out
    }

    fn unsigned(&self) -> RawTx {
        parse_tx(get(&self.global, &[0]).expect("checked by parse")).expect("checked by parse")
    }
}

fn read_map(r: &mut Reader) -> Result<Map> {
    let mut map: Map = vec![];
    loop {
        let len = r.compact()?;
        if len == 0 {
            map.sort();
            return match map.windows(2).any(|w| w[0].0 == w[1].0) {
                true => Err(invalid("duplicate PSBT key")),
                false => Ok(map),
            };
        }
        let key = r.take(len)?.to_vec();
        let len = r.compact()?;
        map.push((key, r.take(len)?.to_vec()));
    }
}

pub fn sign(seed: &Seed, raw: &[u8]) -> Result<SignedPsbt> {
    let mut psbt = Psbt::parse(raw)?;
    let tx = psbt.unsigned();
    let fp = fingerprint(seed)?;
    let prevouts = tx
        .inputs
        .iter()
        .zip(&psbt.inputs)
        .enumerate()
        .map(|(n, (i, m))| prevout(n, i, m))
        .collect::<Result<Vec<_>>>()?;
    let total = |vals: Vec<u64>| {
        vals.into_iter()
            .try_fold(0u64, u64::checked_add)
            .filter(|t| *t <= MAX_MONEY)
            .ok_or_else(|| invalid("total exceeds supply"))
    };
    let total_in = total(prevouts.iter().map(|p| p.value).collect())?;
    let total_out = total(tx.outputs.iter().map(|o| o.value).collect())?;
    let fee = total_in.checked_sub(total_out).ok_or_else(|| invalid("outputs exceed inputs"))?;

    let spend = utxo::Transaction {
        chain: Chain::Bitcoin,
        version: tx.version,
        inputs: tx
            .inputs
            .iter()
            .zip(&prevouts)
            .map(|(i, p)| Input {
                txid: i.txid,
                vout: i.vout,
                sequence: i.sequence,
                value: p.value,
                change: false,
                index: 0,
                taproot: false,
            })
            .collect(),
        outputs: tx.outputs.clone(),
        locktime: tx.locktime,
        fee,
    };
    let scripts: Vec<Vec<u8>> = prevouts.into_iter().map(|p| p.script).collect();

    let mut signed = vec![];
    for (n, map) in psbt.inputs.iter_mut().enumerate() {
        if finalized(map) {
            continue;
        }
        let Some(owned) = ownership(seed, fp, map, &scripts[n])? else { continue };
        let sighash = get(map, &[3])
            .map(|v| <[u8; 4]>::try_from(v).map(u32::from_le_bytes))
            .transpose()
            .map_err(|_| invalid("PSBT sighash type must be 4 bytes"))?;
        let witness = match owned {
            Owned::Wpkh(k) => {
                if get(map, &[0]).is_none() {
                    return Err(invalid(format!(
                        "input {n} is segwit v0: its previous transaction is required to prove the amount"
                    )));
                }
                if !matches!(sighash, None | Some(1)) {
                    return Err(invalid(format!("input {n} requests a sighash type other than ALL")));
                }
                let pubkey = k.public_compressed();
                let digest = dsha256(&spend.bip143_preimage(n, &p2pkh_script(&hash160(&pubkey)), 1)?);
                let mut sig = sign_prehash(&k, &digest).der();
                sig.push(1);
                vec![sig, pubkey.to_vec()]
            }
            Owned::Taproot(k) => {
                if !matches!(sighash, None | Some(0)) {
                    return Err(invalid(format!("input {n} requests a sighash type other than DEFAULT")));
                }
                vec![taproot::sign(&k, &spend.taproot_sighash(n, &scripts))?.to_vec()]
            }
        };
        let stack =
            [compact_size(witness.len() as u64), witness.iter().flat_map(|w| utxo::script(w)).collect()].concat();
        map.retain(|(k, _)| matches!(k[0], 0 | 1) || !KNOWN_INPUT_TYPES.contains(&k[0]));
        map.push((vec![8], stack));
        map.sort();
        signed.push(n as u32);
    }
    if signed.is_empty() {
        return Err(invalid("no input of this PSBT belongs to this wallet"));
    }

    let outputs = tx
        .outputs
        .iter()
        .zip(&psbt.outputs)
        .map(|(o, m)| {
            Ok(ReviewedOutput {
                address: address::bitcoin_script(&o.script),
                script: o.script.clone(),
                value: o.value,
                change: is_change(seed, fp, m, &o.script)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let extracted = match psbt.inputs.iter().all(finalized) {
        true => Some(extract(&tx, &psbt)?),
        false => None,
    };
    let vsize = match &extracted {
        Some(s) => s.vsize.expect("extract sets vsize"),
        None => (get(&psbt.global, &[0]).map_or(0, <[u8]>::len) + 110 * tx.inputs.len()) as u64,
    };
    if fee.div_ceil(vsize) > MAX_FEE_RATE {
        return Err(invalid(format!("fee {fee} for {vsize} vbytes exceeds {MAX_FEE_RATE} per vbyte")));
    }
    Ok(SignedPsbt { psbt: psbt.serialize(), signed_inputs: signed, fee, outputs, tx: extracted })
}

fn prevout(n: usize, input: &RawInput, map: &Map) -> Result<Output> {
    let witness = get(map, &[1])
        .map(|v| {
            let mut r = Reader::new(v);
            let value = r.u64()?;
            let len = r.compact()?;
            let script = r.take(len)?.to_vec();
            match r.done() {
                true => Ok(Output { value, script }),
                false => Err(invalid(format!("input {n} witness UTXO has trailing bytes"))),
            }
        })
        .transpose()?;
    let full = get(map, &[0])
        .map(|v| {
            let prev = parse_tx(v)?;
            if prev.txid != input.txid {
                return Err(invalid(format!("input {n} previous transaction does not hash to its txid")));
            }
            prev.outputs.get(input.vout as usize).cloned().ok_or_else(|| invalid(format!("input {n} vout not in prev")))
        })
        .transpose()?;
    let out = match (witness, full) {
        (Some(w), Some(f)) if w != f => return Err(invalid(format!("input {n} witness and full UTXO disagree"))),
        (_, Some(o)) | (Some(o), None) => o,
        (None, None) => return Err(invalid(format!("input {n} has no UTXO: the fee cannot be verified"))),
    };
    match out.value <= MAX_MONEY {
        true => Ok(out),
        false => Err(invalid(format!("input {n} value exceeds supply"))),
    }
}

enum Owned {
    Wpkh(SecpKey),
    Taproot(SecpKey),
}

fn fingerprint(seed: &Seed) -> Result<[u8; 4]> {
    Ok(hash160(&derive_secp(seed, "m")?.public_compressed())[..4].try_into().unwrap())
}

fn wpkh_script(pubkey: &[u8]) -> Vec<u8> {
    [&[0x00, 0x14][..], &hash160(pubkey)].concat()
}

fn our_key(seed: &Seed, fp: [u8; 4], origin: &[u8]) -> Result<Option<SecpKey>> {
    if origin.len() < 4 || !origin.len().is_multiple_of(4) || origin.len() > 4 * (MAX_PATH + 1) {
        return Err(invalid("malformed PSBT key origin"));
    }
    if origin[..4] != fp {
        return Ok(None);
    }
    let path = origin[4..].chunks(4).fold("m".to_string(), |s, c| {
        let i = u32::from_le_bytes(c.try_into().unwrap());
        format!("{s}/{}{}", i & !HARDENED, if i & HARDENED != 0 { "'" } else { "" })
    });
    derive_secp(seed, &path).map(Some)
}

fn tap_origin(value: &[u8]) -> Result<Option<&[u8]>> {
    let mut r = Reader::new(value);
    let leaves = r.compact()?;
    r.take(leaves.checked_mul(32).ok_or_else(|| invalid("malformed taproot derivation"))?)?;
    Ok((leaves == 0).then(|| r.rest()))
}

fn ownership(seed: &Seed, fp: [u8; 4], map: &Map, script: &[u8]) -> Result<Option<Owned>> {
    for (key, origin) in typed(map, 0x06) {
        if key.len() != 33 {
            return Err(invalid("malformed PSBT BIP32 derivation key"));
        }
        if let Some(k) = our_key(seed, fp, origin)? {
            if k.public_compressed()[..] == *key && wpkh_script(key) == script {
                return Ok(Some(Owned::Wpkh(k)));
            }
        }
    }
    for (key, value) in typed(map, 0x16) {
        if key.len() != 32 {
            return Err(invalid("malformed PSBT taproot derivation key"));
        }
        if let Some(k) = tap_origin(value)?.map(|o| our_key(seed, fp, o)).transpose()?.flatten() {
            if k.public_compressed()[1..] == *key && taproot::script(&k)? == script {
                return Ok(Some(Owned::Taproot(k)));
            }
        }
    }
    Ok(None)
}

fn is_change(seed: &Seed, fp: [u8; 4], map: &Map, script: &[u8]) -> Result<bool> {
    for (key, origin) in typed(map, 0x02) {
        if key.len() == 33 && wpkh_script(key) == script {
            if let Some(k) = our_key(seed, fp, origin)? {
                if k.public_compressed()[..] == *key {
                    return Ok(true);
                }
            }
        }
    }
    for (key, value) in typed(map, 0x07) {
        if let Some(k) = tap_origin(value)?.map(|o| our_key(seed, fp, o)).transpose()?.flatten() {
            if k.public_compressed()[1..] == *key && taproot::script(&k)? == script {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn extract(tx: &RawTx, psbt: &Psbt) -> Result<Signed> {
    let body = |with_sigs: bool| {
        let mut out = compact_size(tx.inputs.len() as u64);
        for (i, m) in tx.inputs.iter().zip(&psbt.inputs) {
            let sig = if with_sigs { get(m, &[7]).unwrap_or_default() } else { &[] };
            out.extend([&i.txid[..], &i.vout.to_le_bytes(), &utxo::script(sig), &i.sequence.to_le_bytes()].concat());
        }
        out.extend(compact_size(tx.outputs.len() as u64));
        out.extend(tx.outputs.iter().flat_map(utxo::output));
        out
    };
    let (version, locktime) = (tx.version.to_le_bytes(), tx.locktime.to_le_bytes());
    let stripped = [&version[..], &body(true), &locktime].concat();
    let witnesses: Vec<&[u8]> = psbt.inputs.iter().map(|m| get(m, &[8]).unwrap_or(&[0])).collect();
    let raw = match witnesses.iter().any(|w| *w != [0]) {
        true => [&version[..], &[0, 1], &body(true), &witnesses.concat(), &locktime].concat(),
        false => stripped.clone(),
    };
    let check = parse_tx(&raw)?;
    let mut id = check.txid;
    id.reverse();
    Ok(Signed { vsize: Some(utxo::vsize(stripped.len(), raw.len())), ..Signed::new(raw, hex::encode(id)) })
}
