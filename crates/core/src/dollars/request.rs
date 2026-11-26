use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
use serde_json::{json, Map, Value};

use super::plan::{rails, Rail};
use super::{find, Usd};
use crate::address::{alphabet, eip55, ethereum, ungroup};
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::signing::evm::personal_message_hash;
use crate::signing::sign_prehash;

const B64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const PREFIX: &str = "cicada:pay?r=";
const MAX_URI: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayRequest {
    pub signer: [u8; 20],
    pub name: Option<String>,
    pub rails: Vec<Rail>,
    pub amount: Option<Usd>,
    pub memo: Option<String>,
    pub id: Option<String>,
    pub expires: Option<u64>,
}

fn text(what: &str, s: &str, max: usize) -> Result<String> {
    match s.chars().count() <= max && !s.chars().any(char::is_control) {
        true => Ok(s.to_string()),
        false => Err(invalid(format!("{what} must be at most {max} characters with no control characters"))),
    }
}

impl PayRequest {
    fn payload(&self) -> Value {
        let mut m = Map::new();
        m.insert("v".into(), 1.into());
        m.insert("signer".into(), eip55(&self.signer).into());
        let rails: Vec<Value> = self
            .rails
            .iter()
            .map(|r| {
                let mut o = json!({ "network": r.network, "address": r.address });
                if let Some(t) = &r.tokens {
                    o["tokens"] = t.clone().into();
                }
                o
            })
            .collect();
        m.insert("rails".into(), rails.into());
        if let Some(a) = self.amount {
            m.insert("amount".into(), a.exact().into());
        }
        for (k, v) in [("name", &self.name), ("memo", &self.memo), ("id", &self.id)] {
            if let Some(v) = v {
                m.insert(k.into(), v.clone().into());
            }
        }
        if let Some(e) = self.expires {
            m.insert("expires".into(), e.into());
        }
        Value::Object(m)
    }

    pub fn to_json(&self) -> Value {
        self.payload()
    }

    pub fn create(key: &SecpKey, spec: &Value) -> Result<String> {
        let obj = spec.as_object().ok_or_else(|| invalid("pay request must be an object"))?;
        if let Some(k) =
            obj.keys().find(|k| !matches!(k.as_str(), "rails" | "amount" | "name" | "memo" | "id" | "expires"))
        {
            return Err(invalid(format!("unexpected pay request field {k}")));
        }
        let signer: [u8; 20] = crate::address::parse_ethereum(&ethereum(&key.public_uncompressed()))?;
        let req = Self::from_fields(signer, spec)?;
        let bytes = req.payload().to_string().into_bytes();
        let sig = sign_prehash(key, &personal_message_hash(&bytes)).rsv();
        let uri = format!("{PREFIX}{}&s={}", alphabet(&bytes, 6, B64URL), alphabet(&sig, 6, B64URL));
        match uri.len() <= MAX_URI {
            true => Ok(uri),
            false => Err(invalid("pay request is too large for a QR code")),
        }
    }

    fn from_fields(signer: [u8; 20], v: &Value) -> Result<Self> {
        let s = |k: &str| {
            v.get(k)
                .filter(|x| !x.is_null())
                .map(|x| x.as_str().ok_or_else(|| invalid(format!("{k} must be a string"))))
                .transpose()
        };
        let rails = rails(v.get("rails").ok_or_else(|| invalid("pay request needs rails"))?)?;
        if rails.is_empty() {
            return Err(invalid("pay request needs at least one rail"));
        }
        let amount = s("amount")?.map(Usd::parse).transpose()?;
        if amount == Some(Usd::ZERO) {
            return Err(invalid("requested amount must be positive"));
        }
        let id = s("id")?.map(|i| text("id", i, 64)).transpose()?;
        if id
            .as_ref()
            .is_some_and(|i| i.is_empty() || !i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        {
            return Err(invalid("id is 1-64 characters of A-Z a-z 0-9 - _"));
        }
        let expires = match v.get("expires").filter(|x| !x.is_null()) {
            None => None,
            Some(e) => Some(e.as_u64().ok_or_else(|| invalid("expires must be unix seconds"))?),
        };
        Ok(PayRequest {
            signer,
            name: s("name")?.map(|n| text("name", n, 64)).transpose()?,
            rails,
            amount,
            memo: s("memo")?.map(|m| text("memo", m, 140)).transpose()?,
            id,
            expires,
        })
    }

    pub fn parse(uri: &str, now: u64) -> Result<Self> {
        let bad = |why: &str| invalid(format!("not a valid pay request: {why}"));
        if uri.len() > MAX_URI {
            return Err(bad("too long"));
        }
        let rest = uri.strip_prefix(PREFIX).ok_or_else(|| bad("wrong scheme"))?;
        let (body, sig) = rest.split_once("&s=").ok_or_else(|| bad("missing signature"))?;
        let decode = |s: &str| {
            let values: Vec<u8> = s
                .bytes()
                .map(|c| B64URL.iter().position(|x| *x == c).map(|p| p as u8))
                .collect::<Option<_>>()
                .ok_or_else(|| bad("bad encoding"))?;
            let bytes = ungroup(&values, 6).ok_or_else(|| bad("bad encoding"))?;
            match alphabet(&bytes, 6, B64URL) == s {
                true => Ok(bytes),
                false => Err(bad("non-canonical encoding")),
            }
        };
        let (bytes, sig) = (decode(body)?, decode(sig)?);
        let payload: Value = serde_json::from_slice(&bytes).map_err(|_| bad("payload is not JSON"))?;
        if payload.to_string().as_bytes() != bytes {
            return Err(bad("payload is not in canonical form"));
        }
        if payload["v"] != 1 {
            return Err(bad("unsupported version"));
        }
        let claimed = crate::address::parse_ethereum(payload["signer"].as_str().ok_or_else(|| bad("missing signer"))?)?;
        if recover(&personal_message_hash(&bytes), &sig)? != claimed {
            return Err(bad("signature does not match the signer; the request was altered"));
        }
        let mut fields = payload.clone();
        let obj = fields.as_object_mut().expect("checked object");
        obj.remove("v");
        obj.remove("signer");
        let req = Self::from_fields(claimed, &fields)?;
        if req.payload() != payload {
            return Err(bad("payload carries fields in a non-normalised form"));
        }
        if req.expires.is_some_and(|e| e <= now) {
            return Err(bad("expired"));
        }
        Ok(req)
    }

    pub fn eip681(&self, token: &str) -> Result<String> {
        let coin = find(token)?;
        let rail = self.rail_for(token)?;
        let mut uri = format!(
            "ethereum:{}@{}/transfer?address={}",
            coin.contract,
            coin.chain_id.ok_or_else(|| invalid("EIP-681 is EVM-only"))?,
            rail.address
        );
        if let Some(a) = self.amount {
            uri.push_str(&format!("&uint256={}", coin.to_units(a)?));
        }
        Ok(uri)
    }

    pub fn solana_pay(&self, token: &str) -> Result<String> {
        let coin = find(token)?;
        if coin.network != "solana" {
            return Err(invalid("Solana Pay is for Solana tokens"));
        }
        let rail = self.rail_for(token)?;
        let mut q = vec![];
        if let Some(a) = self.amount {
            let e = a.exact();
            q.push(("amount", e.trim_end_matches('0').trim_end_matches('.').to_string()));
        }
        q.push(("spl-token", coin.contract.clone()));
        if let Some(n) = &self.name {
            q.push(("label", n.clone()));
        }
        if let Some(m) = &self.memo {
            q.push(("message", m.clone()));
        }
        if let Some(i) = &self.id {
            q.push(("memo", i.clone()));
        }
        let query: Vec<String> = q.iter().map(|(k, v)| format!("{k}={}", form_encode(v))).collect();
        Ok(format!("solana:{}?{}", rail.address, query.join("&")))
    }

    fn rail_for(&self, token: &str) -> Result<&Rail> {
        let coin = find(token)?;
        let rail = self
            .rails
            .iter()
            .find(|r| r.network == coin.network)
            .ok_or_else(|| invalid(format!("this request has no {} rail", coin.network)))?;
        match rail.tokens.as_ref().is_some_and(|t| !t.contains(&coin.symbol.to_ascii_uppercase())) {
            true => Err(invalid(format!("the recipient does not accept {} on {}", coin.symbol, coin.network))),
            false => Ok(rail),
        }
    }
}

fn recover(digest: &[u8; 32], sig: &[u8]) -> Result<[u8; 20]> {
    let bad = || invalid("malformed signature");
    if sig.len() != 65 || !(27..=28).contains(&sig[64]) {
        return Err(bad());
    }
    let s = Signature::from_slice(&sig[..64]).map_err(|_| bad())?;
    if s.normalize_s().is_some() {
        return Err(invalid("non-canonical (high-s) signature"));
    }
    let id = RecoveryId::from_byte(sig[64] - 27).ok_or_else(bad)?;
    let key = VerifyingKey::recover_from_prehash(digest, &s, id).map_err(|_| bad())?;
    let point = key.to_encoded_point(false);
    crate::address::parse_ethereum(&ethereum(point.as_bytes().try_into().map_err(|_| bad())?))
}

fn form_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
