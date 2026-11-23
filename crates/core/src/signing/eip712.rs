//! EIP-712 typed structured data hashing and signing.
//!
//! Typed data is the highest-risk thing a wallet signs: a dapp can present a
//! readable "message" while the hash commits to something else entirely. The
//! only real defence is to compute the hash exactly as the spec says and show
//! the *typed* structure to the user, so this module implements the spec
//! faithfully rather than approximating it.
//!
//! Pipeline:
//!   typeHash   = keccak256(encodeType(primaryType))
//!   structHash = keccak256(typeHash || encodeData(primaryType, value))
//!   signHash   = keccak256("\x19\x01" || domainSeparator || structHash)
//!
//! `encodeType` lists the primary type first, then every dependency in
//! alphabetical order — the ordering is part of the standard, not a nicety.

use std::collections::BTreeMap;

use sha3::{Digest, Keccak256};

use crate::derivation::SecpKey;
use crate::error::{Error, Result};
use crate::signing::evm::sign_hash;
use crate::signing::EcdsaSignature;

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut h = Keccak256::new();
    h.update(data);
    h.finalize().into()
}

/// A field declaration inside a struct type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    /// EIP-712 type string, e.g. "string", "address", "uint256", "Person", "Person[]".
    pub ty: String,
}

/// All struct types by name.
pub type Types = BTreeMap<String, Vec<Field>>;

/// A value to hash. Shapes must match the declared type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Bytes(Vec<u8>),
    Addr([u8; 20]),
    Bool(bool),
    /// Left-aligned `bytesN` value, already validated to be <= 32 bytes.
    FixedBytes(Vec<u8>),
    /// 32-byte big-endian unsigned integer.
    Uint([u8; 32]),
    /// 32-byte two's-complement signed integer.
    Int([u8; 32]),
    Struct(Vec<Value>),
    Array(Vec<Value>),
}

/// Strip array suffixes to find the underlying struct type, if any.
fn base_type(ty: &str) -> &str {
    let mut t = ty;
    while let Some(stripped) = t.strip_suffix("[]") {
        t = stripped;
    }
    t
}

fn is_array(ty: &str) -> bool {
    ty.ends_with("[]")
}

fn is_dynamic(ty: &str) -> bool {
    ty == "string" || ty == "bytes"
}

/// Collect the transitive dependency set of a type, excluding primitives.
fn dependencies(ty: &str, types: &Types, found: &mut Vec<String>) {
    let base = base_type(ty);
    if is_dynamic(base) || base.starts_with("uint") || base.starts_with("int")
        || base == "address" || base == "bool" || base.starts_with("bytes")
    {
        return;
    }
    if found.iter().any(|f| f == base) {
        return;
    }
    if let Some(fields) = types.get(base) {
        found.push(base.to_string());
        for f in fields {
            dependencies(&f.ty, types, found);
        }
    }
}

/// `encodeType`: primary type first, then dependencies sorted alphabetically.
pub fn encode_type(types: &Types, primary: &str) -> Result<String> {
    let fields = types
        .get(primary)
        .ok_or_else(|| Error::Crypto(format!("unknown primary type {primary}")))?;

    let mut deps = Vec::new();
    for f in fields {
        dependencies(&f.ty, types, &mut deps);
    }
    deps.retain(|d| d != primary);
    deps.sort();

    let mut out = String::new();
    out.push_str(&render(primary, fields));
    for d in deps {
        if let Some(df) = types.get(&d) {
            out.push_str(&render(&d, df));
        }
    }
    Ok(out)
}

fn render(name: &str, fields: &[Field]) -> String {
    let inner = fields
        .iter()
        .map(|f| format!("{} {}", f.ty, f.name))
        .collect::<Vec<_>>()
        .join(",");
    format!("{name}({inner})")
}

pub fn type_hash(types: &Types, primary: &str) -> Result<[u8; 32]> {
    Ok(keccak256(encode_type(types, primary)?.as_bytes()))
}

/// EIP-712 encodes fixed-width values into 32 bytes, but the alignment
/// depends on the type, and getting it backwards silently produces a
/// different hash:
///   * `address` (20 bytes) is **right-aligned** — left-padded with 12 zeros.
///   * `bytesN` is **left-aligned** — right-padded with zeros.
fn pad_left(v: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let n = v.len().min(32);
    out[32 - n..].copy_from_slice(&v[v.len() - n..]);
    out
}

fn pad_right(v: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let n = v.len().min(32);
    out[..n].copy_from_slice(&v[..n]);
    out
}

/// Encode a single value's 32-byte contribution.
fn encode_value(types: &Types, ty: &str, value: &Value) -> Result<[u8; 32]> {
    if is_array(ty) {
        let inner_ty = ty.strip_suffix("[]").unwrap();
        let items = match value {
            Value::Array(items) => items,
            _ => return Err(Error::Crypto(format!("expected array for {ty}"))),
        };
        // Array encoding is keccak256 of the concatenated element encodings.
        let mut buf = Vec::with_capacity(items.len() * 32);
        for item in items {
            buf.extend_from_slice(&encode_value(types, inner_ty, item)?);
        }
        return Ok(keccak256(&buf));
    }

    match ty {
        "string" => match value {
            Value::Str(s) => Ok(keccak256(s.as_bytes())),
            _ => Err(Error::Crypto("expected string".into())),
        },
        "bytes" => match value {
            Value::Bytes(b) => Ok(keccak256(b)),
            _ => Err(Error::Crypto("expected bytes".into())),
        },
        "bool" => match value {
            Value::Bool(b) => {
                let mut out = [0u8; 32];
                out[31] = *b as u8;
                Ok(out)
            }
            _ => Err(Error::Crypto("expected bool".into())),
        },
        "address" => match value {
            Value::Addr(a) => Ok(pad_left(a)),
            _ => Err(Error::Crypto("expected address".into())),
        },
        t if t.starts_with("bytes") => match value {
            Value::FixedBytes(b) => Ok(pad_right(b)),
            _ => Err(Error::Crypto(format!("expected {t}"))),
        },
        t if t.starts_with("uint") => match value {
            Value::Uint(v) => Ok(*v),
            _ => Err(Error::Crypto(format!("expected {t}"))),
        },
        t if t.starts_with("int") => match value {
            Value::Int(v) => Ok(*v),
            _ => Err(Error::Crypto(format!("expected {t}"))),
        },
        // Nested struct -> its own struct hash.
        _ => hash_struct(types, ty, value),
    }
}

/// `hashStruct`: keccak256(typeHash || encodeData(...)).
pub fn hash_struct(types: &Types, primary: &str, value: &Value) -> Result<[u8; 32]> {
    let fields = types
        .get(primary)
        .ok_or_else(|| Error::Crypto(format!("unknown type {primary}")))?;
    let values = match value {
        Value::Struct(v) => v,
        _ => return Err(Error::Crypto(format!("expected struct for {primary}"))),
    };
    if values.len() != fields.len() {
        return Err(Error::Crypto(format!(
            "{primary}: expected {} fields, got {}",
            fields.len(),
            values.len()
        )));
    }

    let mut buf = Vec::with_capacity(32 + fields.len() * 32);
    buf.extend_from_slice(&type_hash(types, primary)?);
    for (f, v) in fields.iter().zip(values) {
        buf.extend_from_slice(&encode_value(types, &f.ty, v)?);
    }
    Ok(keccak256(&buf))
}

/// Domain separator for an EIP712Domain struct.
pub fn domain_separator(types: &Types, domain: &Value) -> Result<[u8; 32]> {
    hash_struct(types, "EIP712Domain", domain)
}

/// The final digest that gets signed.
pub fn sign_hash_712(domain_sep: &[u8; 32], message_hash: &[u8; 32]) -> [u8; 32] {
    let mut buf = Vec::with_capacity(66);
    buf.extend_from_slice(&[0x19, 0x01]);
    buf.extend_from_slice(domain_sep);
    buf.extend_from_slice(message_hash);
    keccak256(&buf)
}

/// Sign typed data end to end.
pub fn sign_typed_data(
    types: &Types,
    primary: &str,
    domain: &Value,
    message: &Value,
    key: &SecpKey,
) -> Result<EcdsaSignature> {
    let ds = domain_separator(types, domain)?;
    let mh = hash_struct(types, primary, message)?;
    let digest = sign_hash_712(&ds, &mh);
    sign_hash(&digest, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical example from the EIP-712 specification's Example.js,
    /// with every intermediate hash pinned.
    fn mail_types() -> Types {
        let mut t = Types::new();
        t.insert(
            "EIP712Domain".into(),
            vec![
                Field { name: "name".into(), ty: "string".into() },
                Field { name: "version".into(), ty: "string".into() },
                Field { name: "chainId".into(), ty: "uint256".into() },
                Field { name: "verifyingContract".into(), ty: "address".into() },
            ],
        );
        t.insert(
            "Person".into(),
            vec![
                Field { name: "name".into(), ty: "string".into() },
                Field { name: "wallet".into(), ty: "address".into() },
            ],
        );
        t.insert(
            "Mail".into(),
            vec![
                Field { name: "from".into(), ty: "Person".into() },
                Field { name: "to".into(), ty: "Person".into() },
                Field { name: "contents".into(), ty: "string".into() },
            ],
        );
        t
    }

    fn addr(hexs: &str) -> Value {
        let b = hex::decode(hexs.trim_start_matches("0x")).unwrap();
        let mut a = [0u8; 20];
        a.copy_from_slice(&b);
        Value::Addr(a)
    }

    #[test]
    fn spec_encode_type() {
        let t = mail_types();
        assert_eq!(
            encode_type(&t, "Mail").unwrap(),
            "Mail(Person from,Person to,string contents)Person(string name,address wallet)"
        );
    }

    #[test]
    fn spec_type_hash() {
        let t = mail_types();
        assert_eq!(
            hex::encode(type_hash(&t, "Mail").unwrap()),
            "a0cedeb2dc280ba39b857546d74f5549c3a1d7bdc2dd96bf881f76108e23dac2"
        );
    }

    #[test]
    fn spec_struct_hash_mail() {
        let t = mail_types();
        let mail = Value::Struct(vec![
            Value::Struct(vec![
                Value::Str("Cow".into()),
                addr("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"),
            ]),
            Value::Struct(vec![
                Value::Str("Bob".into()),
                addr("0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"),
            ]),
            Value::Str("Hello, Bob!".into()),
        ]);
        assert_eq!(
            hex::encode(hash_struct(&t, "Mail", &mail).unwrap()),
            "c52c0ee5d84264471806290a3f2c4cecfc5490626bf912d01f240d7a274b371e"
        );
    }

    #[test]
    fn spec_domain_separator() {
        let t = mail_types();
        let mut chain = [0u8; 32];
        chain[31] = 1;
        let domain = Value::Struct(vec![
            Value::Str("Ether Mail".into()),
            Value::Str("1".into()),
            Value::Uint(chain),
            addr("0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"),
        ]);
        assert_eq!(
            hex::encode(domain_separator(&t, &domain).unwrap()),
            "f2cee375fa42b42143804025fc449deafd50cc031ca257e0b194a650a912090f"
        );
    }

    #[test]
    fn spec_full_sign_hash_and_signature() {
        let t = mail_types();
        let mut chain = [0u8; 32];
        chain[31] = 1;
        let domain = Value::Struct(vec![
            Value::Str("Ether Mail".into()),
            Value::Str("1".into()),
            Value::Uint(chain),
            addr("0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"),
        ]);
        let mail = Value::Struct(vec![
            Value::Struct(vec![
                Value::Str("Cow".into()),
                addr("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"),
            ]),
            Value::Struct(vec![
                Value::Str("Bob".into()),
                addr("0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"),
            ]),
            Value::Str("Hello, Bob!".into()),
        ]);

        let ds = domain_separator(&t, &domain).unwrap();
        let mh = hash_struct(&t, "Mail", &mail).unwrap();
        let digest = sign_hash_712(&ds, &mh);
        assert_eq!(
            hex::encode(digest),
            "be609aee343fb3c4b28e1df9e632fca64fcfaede20f02e86244efddf30957bd2"
        );

        // the example's key is keccak256("cow")
        let priv_bytes = keccak256(b"cow");
        let key = SecpKey {
            secret: k256::SecretKey::from_slice(&priv_bytes).unwrap(),
            chain_code: [0u8; 32],
        };
        let sig = sign_hash(&digest, &key).unwrap();
        assert_eq!(sig.recovery_id, 1, "spec expects v = 28");
        assert_eq!(
            hex::encode(sig.r),
            "4355c47d63924e8a72e509b65029052eb6c299d53a04e167c5775fd466751c9d"
        );
        assert_eq!(
            hex::encode(sig.s),
            "07299936d304c153f6443dfa05f40ff007d72911b6f72307f996231605b91562"
        );
    }

    #[test]
    fn rejects_unknown_primary_type() {
        let t = mail_types();
        assert!(encode_type(&t, "Nope").is_err());
    }

    #[test]
    fn rejects_field_count_mismatch() {
        let t = mail_types();
        let bad = Value::Struct(vec![Value::Str("only one".into())]);
        assert!(hash_struct(&t, "Mail", &bad).is_err());
    }
}
