use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::address::parse_ethereum;
use crate::error::{invalid, Result};
use crate::hash::keccak256;
use crate::num;

type Types = BTreeMap<String, Vec<(String, String)>>;

const DOMAIN_FIELDS: [(&str, &str); 5] = [
    ("name", "string"),
    ("version", "string"),
    ("chainId", "uint256"),
    ("verifyingContract", "address"),
    ("salt", "bytes32"),
];

pub fn digest(typed: &Value) -> Result<[u8; 32]> {
    let get = |k: &str| typed.get(k).ok_or_else(|| invalid(format!("typed data is missing {k}")));
    let (domain, primary) =
        (get("domain")?, get("primaryType")?.as_str().ok_or_else(|| invalid("primaryType must be a string"))?);
    let mut types = parse_types(get("types")?)?;
    types.entry("EIP712Domain".into()).or_insert_with(|| {
        DOMAIN_FIELDS
            .iter()
            .filter(|(n, _)| domain.get(n).is_some())
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect()
    });
    let enc = Encoder(&types);
    let mut pre = [&[0x19, 0x01][..], &enc.hash_struct("EIP712Domain", domain)?].concat();
    if primary != "EIP712Domain" {
        pre.extend(enc.hash_struct(primary, get("message")?)?);
    }
    Ok(keccak256(&pre))
}

pub fn encode_type(typed: &Value, primary: &str) -> Result<String> {
    Encoder(&parse_types(typed.get("types").unwrap_or(&Value::Null))?).encode_type(primary)
}

fn parse_types(v: &Value) -> Result<Types> {
    let bad = || invalid("types must map names to [{name, type}]");
    v.as_object()
        .ok_or_else(bad)?
        .iter()
        .map(|(name, fields)| {
            let fields = fields.as_array().ok_or_else(bad)?.iter().map(|f| {
                let s = |k| f.get(k).and_then(Value::as_str).map(str::to_owned).ok_or_else(bad);
                Ok((s("name")?, s("type")?))
            });
            Ok((name.clone(), fields.collect::<Result<_>>()?))
        })
        .collect()
}

struct Encoder<'a>(&'a Types);

impl Encoder<'_> {
    fn encode_type(&self, primary: &str) -> Result<String> {
        if !self.0.contains_key(primary) {
            return Err(invalid(format!("unknown type {primary}")));
        }
        let mut deps = BTreeSet::new();
        self.dependencies(primary, &mut deps);
        deps.remove(primary);
        Ok(std::iter::once(primary)
            .chain(deps.iter().map(String::as_str))
            .map(|t| {
                let fields: Vec<_> = self.0[t].iter().map(|(n, ty)| format!("{ty} {n}")).collect();
                format!("{t}({})", fields.join(","))
            })
            .collect())
    }

    fn dependencies(&self, ty: &str, out: &mut BTreeSet<String>) {
        let base = ty.split('[').next().unwrap_or(ty);
        if let Some(fields) = self.0.get(base) {
            if out.insert(base.to_owned()) {
                fields.iter().for_each(|(_, t)| self.dependencies(t, out));
            }
        }
    }

    fn hash_struct(&self, ty: &str, v: &Value) -> Result<[u8; 32]> {
        let mut buf = keccak256(self.encode_type(ty)?.as_bytes()).to_vec();
        for (name, field_ty) in &self.0[ty] {
            let value = v.get(name).ok_or_else(|| invalid(format!("{ty} is missing {name}")))?;
            buf.extend(self.encode(field_ty, value)?);
        }
        Ok(keccak256(&buf))
    }

    fn encode(&self, ty: &str, v: &Value) -> Result<[u8; 32]> {
        let bad = || invalid(format!("{v} is not a valid {ty}"));
        if let Some(open) = ty.strip_suffix(']') {
            let (inner, len) = open.rsplit_once('[').ok_or_else(bad)?;
            let items = v.as_array().ok_or_else(bad)?;
            if !len.is_empty() && len.parse() != Ok(items.len()) {
                return Err(bad());
            }
            let encoded = items.iter().map(|i| self.encode(inner, i)).collect::<Result<Vec<_>>>()?;
            return Ok(keccak256(&encoded.concat()));
        }
        if self.0.contains_key(ty) {
            return self.hash_struct(ty, v);
        }
        let text = || v.as_str().ok_or_else(bad);
        let width =
            |prefix| ty.strip_prefix(prefix).and_then(|n: &str| n.parse::<usize>().ok().filter(|w| n == w.to_string()));
        let int_width = |p| width(p).filter(|w| w % 8 == 0 && (8..=256).contains(w));
        Ok(match ty {
            "string" => keccak256(text()?.as_bytes()),
            "bytes" => keccak256(&num::hex_bytes(text()?)?),
            "bool" => right_align(&[v.as_bool().ok_or_else(bad)? as u8]),
            "address" => right_align(&parse_ethereum(text()?)?),
            _ => match (width("bytes").filter(|w| (1..=32).contains(w)), int_width("uint"), int_width("int")) {
                (Some(n), _, _) => {
                    let b = num::hex_bytes(text()?)?;
                    if b.len() != n {
                        return Err(bad());
                    }
                    let mut w = [0u8; 32];
                    w[..n].copy_from_slice(&b);
                    w
                }
                (_, Some(n), _) => num::uint(v, n)?,
                (_, _, Some(n)) => num::int(v, n)?,
                _ => return Err(invalid(format!("unknown type {ty}"))),
            },
        })
    }
}

fn right_align(b: &[u8]) -> [u8; 32] {
    let mut w = [0u8; 32];
    w[32 - b.len()..].copy_from_slice(b);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mail() -> Value {
        json!({
            "types": {
                "EIP712Domain": [{"name":"name","type":"string"},{"name":"version","type":"string"},{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],
                "Person": [{"name":"name","type":"string"},{"name":"wallet","type":"address"}],
                "Mail": [{"name":"from","type":"Person"},{"name":"to","type":"Person"},{"name":"contents","type":"string"}]
            },
            "primaryType": "Mail",
            "domain": {"name":"Ether Mail","version":"1","chainId":1,"verifyingContract":"0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"},
            "message": {"from":{"name":"Cow","wallet":"0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"},"to":{"name":"Bob","wallet":"0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"},"contents":"Hello, Bob!"}
        })
    }

    #[test]
    fn spec_example() {
        let m = mail();
        assert_eq!(
            encode_type(&m, "Mail").unwrap(),
            "Mail(Person from,Person to,string contents)Person(string name,address wallet)"
        );
        assert_eq!(
            hex::encode(digest(&m).unwrap()),
            "be609aee343fb3c4b28e1df9e632fca64fcfaede20f02e86244efddf30957bd2"
        );
    }

    #[test]
    fn domain_type_is_inferred_when_absent() {
        let mut m = mail();
        m["types"].as_object_mut().unwrap().remove("EIP712Domain");
        assert_eq!(digest(&m).unwrap(), digest(&mail()).unwrap());
    }

    #[test]
    fn rejects_malformed_values() {
        let mut cases = vec![];
        for (path, v) in [
            ("/message/contents", json!(5)),
            ("/message/from/wallet", json!("0x1234")),
            ("/domain/chainId", json!("-1")),
            ("/message/to", json!("Bob")),
        ] {
            let mut m = mail();
            *m.pointer_mut(path).unwrap() = v;
            cases.push(m);
        }
        let mut missing = mail();
        missing["message"].as_object_mut().unwrap().remove("contents");
        cases.push(missing);
        let mut unknown = mail();
        unknown["primaryType"] = json!("Nope");
        cases.push(unknown);
        let mut bad_type = mail();
        bad_type["types"]["Mail"][2]["type"] = json!("uint7");
        cases.push(bad_type);
        for c in cases {
            assert!(digest(&c).is_err(), "{c}");
        }
    }
}
