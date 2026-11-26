use hmac::{Hmac, Mac};
use k256::elliptic_curve::sec1::ToEncodedPoint;
use k256::elliptic_curve::PrimeField;
use k256::{ProjectivePoint, PublicKey, Scalar};
use sha2::Sha512;
use zeroize::Zeroizing;

use crate::address::{self, crc16_xmodem, decode_base58check, ungroup};
use crate::derivation::{EdKey, Key, SecpKey};
use crate::error::{invalid, Error, Result};
use crate::validate::validate;
use crate::{Chain, Curve};

const HARDENED: u32 = 0x8000_0000;
const PRIVATE_VERSIONS: [u32; 6] = [0x0488_ade4, 0x049d_7878, 0x04b2_430c, 0x02fa_c398, 0x019d_9cfe, 0x01b2_6792];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptKind {
    Legacy,
    NestedSegwit,
    Segwit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xpub {
    pub chain: Chain,
    pub kind: ScriptKind,
    pub text: String,
    key: [u8; 33],
    chain_code: [u8; 32],
}

pub(crate) enum Extra {
    Imported(Zeroizing<[u8; 32]>),
    WatchAddress(String),
    WatchXpub(Xpub),
}

pub(crate) struct Entry {
    pub id: u32,
    pub chain: Chain,
    pub label: String,
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountInfo {
    pub id: u32,
    pub chain: Chain,
    pub kind: &'static str,
    pub label: String,
    pub address: String,
    pub can_sign: bool,
}

impl Entry {
    pub fn kind(&self) -> &'static str {
        match self.extra {
            Extra::Imported(_) => "imported",
            Extra::WatchAddress(_) => "watch-address",
            Extra::WatchXpub(_) => "watch-xpub",
        }
    }

    pub fn address(&self, change: bool, index: u32) -> Result<String> {
        match (&self.extra, change, index) {
            (Extra::WatchXpub(x), _, _) => x.address(change, index),
            (_, true, _) | (_, _, 1..) => Err(invalid("single-address accounts have no change or index branches")),
            (Extra::Imported(secret), _, _) => address::encode(self.chain, &key(self.chain, secret)?),
            (Extra::WatchAddress(a), _, _) => Ok(a.clone()),
        }
    }

    pub fn info(&self) -> Result<AccountInfo> {
        Ok(AccountInfo {
            id: self.id,
            chain: self.chain,
            kind: self.kind(),
            label: self.label.clone(),
            address: self.address(false, 0)?,
            can_sign: matches!(self.extra, Extra::Imported(_)),
        })
    }
}

pub fn label(s: &str) -> Result<String> {
    match s.chars().count() <= 64 && !s.chars().any(char::is_control) {
        true => Ok(s.to_string()),
        false => Err(invalid("labels are at most 64 characters with no control characters")),
    }
}

pub fn key(chain: Chain, raw: &[u8; 32]) -> Result<Key> {
    match chain.curve() {
        Curve::Secp256k1 => SecpKey::from_bytes(raw).map(Key::Secp),
        Curve::Ed25519 => Ok(Key::Ed(EdKey { secret: *raw, chain_code: [0; 32] })),
    }
}

fn hex32(s: &str) -> Option<Zeroizing<[u8; 32]>> {
    let h = s.strip_prefix("0x").unwrap_or(s);
    let mut out = Zeroizing::new([0u8; 32]);
    (h.len() == 64 && hex::decode_to_slice(h, out.as_mut()).is_ok()).then_some(out)
}

fn keypair64(bytes: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    let bad = || invalid("not a 64-byte ed25519 keypair");
    if bytes.len() != 64 {
        return Err(bad());
    }
    let seed = Zeroizing::new(<[u8; 32]>::try_from(&bytes[..32]).unwrap());
    let public = EdKey { secret: *seed, chain_code: [0; 32] }.public();
    match public[..] == bytes[32..] {
        true => Ok(seed),
        false => Err(invalid("keypair public half does not match its secret")),
    }
}

pub fn parse_private_key(chain: Chain, input: &str) -> Result<Zeroizing<[u8; 32]>> {
    let s = input.trim();
    let raw = match (chain.curve(), hex32(s)) {
        (_, Some(raw)) => raw,
        (Curve::Secp256k1, None) => wif(chain, s)?,
        (Curve::Ed25519, None) => match chain {
            Chain::Solana => {
                keypair64(&Zeroizing::new(bs58::decode(s).into_vec().map_err(|_| invalid("not a Solana secret key"))?))?
            }
            Chain::Near => {
                let b58 = s.strip_prefix("ed25519:").ok_or_else(|| invalid("NEAR keys look like ed25519:..."))?;
                keypair64(&Zeroizing::new(bs58::decode(b58).into_vec().map_err(|_| invalid("not a NEAR key"))?))?
            }
            Chain::Stellar => stellar_secret(s)?,
            Chain::Sui => sui_secret(s)?,
            Chain::Aptos => s
                .strip_prefix("ed25519-priv-")
                .and_then(hex32)
                .ok_or_else(|| invalid("Aptos keys are 64 hex or ed25519-priv-0x..."))?,
            _ => return Err(invalid(format!("{} keys must be 64 hex characters", chain.id()))),
        },
    };
    key(chain, &raw)?;
    Ok(raw)
}

fn wif(chain: Chain, s: &str) -> Result<Zeroizing<[u8; 32]>> {
    let version = match chain {
        Chain::Bitcoin | Chain::BitcoinCash => 0x80,
        Chain::Litecoin => 0xb0,
        Chain::Dogecoin => 0x9e,
        _ => return Err(invalid(format!("{} keys must be 64 hex characters", chain.id()))),
    };
    let payload = Zeroizing::new(decode_base58check(s).map_err(|_| invalid("not a WIF or hex private key"))?);
    match (payload.len(), payload[0] == version, payload.last()) {
        (34, true, Some(1)) => Ok(Zeroizing::new(payload[1..33].try_into().unwrap())),
        (33, true, _) => Err(invalid("uncompressed WIF keys are not supported: their addresses differ")),
        (33 | 34, false, _) => Err(invalid("this WIF key belongs to another network")),
        _ => Err(invalid("not a WIF or hex private key")),
    }
}

fn stellar_secret(s: &str) -> Result<Zeroizing<[u8; 32]>> {
    let bad = || invalid("not a Stellar secret seed");
    let values = Zeroizing::new(
        s.bytes()
            .map(|c| b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".iter().position(|x| *x == c).map(|v| v as u8))
            .collect::<Option<Vec<u8>>>()
            .filter(|v| v.len() == 56)
            .ok_or_else(bad)?,
    );
    let raw = Zeroizing::new(ungroup(&values, 5).ok_or_else(bad)?);
    match (raw[0], crc16_xmodem(&raw[..33]).to_le_bytes() == raw[33..]) {
        (0x90, true) => Ok(Zeroizing::new(raw[1..33].try_into().unwrap())),
        _ => Err(bad()),
    }
}

fn sui_secret(s: &str) -> Result<Zeroizing<[u8; 32]>> {
    let (hrp, data) = bech32::decode(s).map_err(|_| invalid("not a Sui private key"))?;
    let data = Zeroizing::new(data);
    match (hrp.as_str(), data.len(), data.first()) {
        ("suiprivkey", 33, Some(0)) => Ok(Zeroizing::new(data[1..].try_into().unwrap())),
        ("suiprivkey", 33, Some(_)) => Err(invalid("only ed25519 Sui keys are supported")),
        _ => Err(invalid("not a Sui private key")),
    }
}

impl Xpub {
    pub fn parse(chain: Chain, s: &str) -> Result<Self> {
        let raw = decode_base58check(s.trim()).map_err(|_| invalid("not an extended public key"))?;
        if raw.len() != 78 {
            return Err(invalid("not an extended public key"));
        }
        let version = u32::from_be_bytes(raw[..4].try_into().unwrap());
        if PRIVATE_VERSIONS.contains(&version) {
            return Err(invalid("this is a private extended key; watch-only accounts take the public form"));
        }
        let kind = match (chain, version) {
            (Chain::Bitcoin | Chain::Litecoin | Chain::BitcoinCash | Chain::Dogecoin, 0x0488_b21e) => {
                ScriptKind::Legacy
            }
            (Chain::Ethereum | Chain::Tron | Chain::Xrp, 0x0488_b21e) => ScriptKind::Legacy,
            (Chain::Litecoin, 0x019d_a462) | (Chain::Dogecoin, 0x02fa_cafd) => ScriptKind::Legacy,
            (Chain::Bitcoin, 0x049d_7cb2) | (Chain::Litecoin, 0x01b2_6ef6) => ScriptKind::NestedSegwit,
            (Chain::Bitcoin | Chain::Litecoin, 0x04b2_4746) => ScriptKind::Segwit,
            _ => return Err(invalid(format!("extended key version {version:08x} does not fit {}", chain.id()))),
        };
        if raw[4] != 3 {
            return Err(invalid(format!("watch-only needs an account-level key (depth 3), got depth {}", raw[4])));
        }
        let key: [u8; 33] = raw[45..].try_into().unwrap();
        PublicKey::from_sec1_bytes(&key).map_err(|_| invalid("extended key holds an invalid public key"))?;
        Ok(Xpub { chain, kind, text: s.trim().to_string(), key, chain_code: raw[13..45].try_into().unwrap() })
    }

    pub fn address(&self, change: bool, index: u32) -> Result<String> {
        if index >= HARDENED {
            return Err(invalid("watch-only indices must be non-hardened"));
        }
        let (branch, code) = ckd_pub(&self.key, &self.chain_code, change as u32)?;
        let (child, _) = ckd_pub(&branch, &code, index)?;
        encode(self.chain, self.kind, &child)
    }
}

fn ckd_pub(parent: &[u8; 33], chain_code: &[u8; 32], index: u32) -> Result<([u8; 33], [u8; 32])> {
    let mut mac = Hmac::<Sha512>::new_from_slice(chain_code).expect("hmac accepts any key length");
    mac.update(parent);
    mac.update(&index.to_be_bytes());
    let out = mac.finalize().into_bytes();
    let il: [u8; 32] = out[..32].try_into().unwrap();
    let tweak = Option::<Scalar>::from(Scalar::from_repr(il.into()))
        .ok_or_else(|| Error::Crypto("child tweak exceeds the group order".into()))?;
    let point = PublicKey::from_sec1_bytes(parent).map_err(|_| invalid("invalid parent public key"))?;
    let child = PublicKey::from_affine((ProjectivePoint::GENERATOR * tweak + point.to_projective()).to_affine())
        .map_err(|_| Error::Crypto("child key is the point at infinity".into()))?;
    Ok((child.to_encoded_point(true).as_bytes().try_into().unwrap(), out[32..].try_into().unwrap()))
}

fn uncompressed(pubkey: &[u8; 33]) -> Result<[u8; 65]> {
    let p = PublicKey::from_sec1_bytes(pubkey).map_err(|_| invalid("invalid public key"))?;
    Ok(p.to_encoded_point(false).as_bytes().try_into().unwrap())
}

fn encode(chain: Chain, kind: ScriptKind, pubkey: &[u8; 33]) -> Result<String> {
    Ok(match (chain, kind) {
        (Chain::Bitcoin, ScriptKind::Segwit) => address::segwit_v0("bc", pubkey)?,
        (Chain::Litecoin, ScriptKind::Segwit) => address::segwit_v0("ltc", pubkey)?,
        (Chain::Bitcoin, ScriptKind::NestedSegwit) => address::p2sh_p2wpkh(0x05, pubkey),
        (Chain::Litecoin, ScriptKind::NestedSegwit) => address::p2sh_p2wpkh(0x32, pubkey),
        (Chain::Bitcoin, _) => address::p2pkh(0x00, pubkey),
        (Chain::Litecoin, _) => address::p2pkh(0x30, pubkey),
        (Chain::Dogecoin, _) => address::p2pkh(0x1e, pubkey),
        (Chain::BitcoinCash, _) => address::bitcoin_cash(pubkey),
        (Chain::Ethereum, _) => address::ethereum(&uncompressed(pubkey)?),
        (Chain::Tron, _) => address::tron(&uncompressed(pubkey)?),
        (Chain::Xrp, _) => address::xrp(pubkey),
        _ => return Err(invalid(format!("{} has no extended public keys", chain.id()))),
    })
}

pub(crate) fn serialize(entries: &[Entry]) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::from("["));
    for (n, e) in entries.iter().enumerate() {
        let (kind, data) = match &e.extra {
            Extra::Imported(k) => ("imported", Zeroizing::new(hex::encode(k.as_ref()))),
            Extra::WatchAddress(a) => ("watch-address", Zeroizing::new(a.clone())),
            Extra::WatchXpub(x) => ("watch-xpub", Zeroizing::new(x.text.clone())),
        };
        let label = serde_json::Value::String(e.label.clone()).to_string();
        if n > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":{},\"chain\":\"{}\",\"kind\":\"{kind}\",\"label\":{label},\"data\":\"",
            e.id,
            e.chain.id()
        ));
        out.push_str(&data);
        out.push_str("\"}");
    }
    out.push(']');
    out
}

fn scrub(v: &mut serde_json::Value) {
    use zeroize::Zeroize;
    match v {
        serde_json::Value::String(s) => s.zeroize(),
        serde_json::Value::Array(a) => a.iter_mut().for_each(scrub),
        serde_json::Value::Object(m) => m.values_mut().for_each(scrub),
        _ => {}
    }
}

pub(crate) fn deserialize(text: &str) -> Result<Vec<Entry>> {
    let mut v: serde_json::Value = serde_json::from_str(text).map_err(|_| Error::VaultCorrupt)?;
    let parsed = (|| {
        let mut out: Vec<Entry> = vec![];
        for e in v.as_array().ok_or(Error::VaultCorrupt)? {
            let s = |k: &str| e.get(k).and_then(serde_json::Value::as_str).ok_or(Error::VaultCorrupt);
            let id = e.get("id").and_then(serde_json::Value::as_u64).and_then(|n| u32::try_from(n).ok());
            let id = id.ok_or(Error::VaultCorrupt)?;
            let chain = Chain::from_id(s("chain")?).ok_or(Error::VaultCorrupt)?;
            let extra = match s("kind")? {
                "imported" => Extra::Imported(hex32(s("data")?).ok_or(Error::VaultCorrupt)?),
                "watch-address" => Extra::WatchAddress(s("data")?.to_string()),
                "watch-xpub" => Extra::WatchXpub(Xpub::parse(chain, s("data")?)?),
                _ => return Err(Error::VaultCorrupt),
            };
            if out.iter().any(|x| x.id == id) {
                return Err(Error::VaultCorrupt);
            }
            out.push(Entry { id, chain, label: s("label")?.to_string(), extra });
        }
        Ok(out)
    })();
    scrub(&mut v);
    parsed
}

pub(crate) fn watch(chain: Chain, s: &str) -> Result<Extra> {
    match chain.curve() == Curve::Secp256k1 && s.len() == 111 && !s.contains(':') {
        true => Xpub::parse(chain, s).map(Extra::WatchXpub),
        false => Ok(Extra::WatchAddress(validate(chain, s)?.normalized)),
    }
}
