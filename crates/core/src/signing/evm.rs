use serde_json::Value;

use crate::address::parse_ethereum;
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::keccak256;
use crate::num::{self, U256};
use crate::rlp;
use crate::signing::{sign_prehash, Signed};

pub type AccessList = Vec<([u8; 20], Vec<[u8; 32]>)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fee {
    Legacy { gas_price: u128 },
    Eip1559 { max_priority_fee_per_gas: u128, max_fee_per_gas: u128, access_list: AccessList },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub chain_id: u64,
    pub nonce: u64,
    pub gas_limit: u64,
    pub fee: Fee,
    pub to: Option<[u8; 20]>,
    pub value: U256,
    pub data: Vec<u8>,
}

pub fn selector(signature: &str) -> [u8; 4] {
    keccak256(signature.as_bytes())[..4].try_into().unwrap()
}

fn word_address(a: &[u8; 20]) -> [u8; 32] {
    let mut w = [0u8; 32];
    w[12..].copy_from_slice(a);
    w
}

fn word_usize(n: usize) -> [u8; 32] {
    let mut w = [0u8; 32];
    w[24..].copy_from_slice(&(n as u64).to_be_bytes());
    w
}

pub fn token_call(token: &Value, sender: &[u8; 20]) -> Result<([u8; 20], Vec<u8>)> {
    let get = |k: &str| token.get(k).filter(|v| !v.is_null());
    let req = |k: &str| get(k).ok_or_else(|| invalid(format!("token transfer is missing {k}")));
    let standard = req("standard")?.as_str().ok_or_else(|| invalid("token standard must be a string"))?;
    let allowed: &[&str] = match standard {
        "erc20" => &["standard", "contract", "to", "amount"],
        "erc721" => &["standard", "contract", "to", "tokenId"],
        "erc1155" => &["standard", "contract", "to", "tokenId", "amount", "data"],
        _ => return Err(invalid(format!("unsupported token standard {standard}"))),
    };
    let obj = token.as_object().ok_or_else(|| invalid("token must be an object"))?;
    if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(format!("unexpected token field {k}")));
    }
    let contract = parse_ethereum(text(req("contract")?)?)?;
    let to = parse_ethereum(text(req("to")?)?)?;
    if to == [0; 20] {
        return Err(invalid("refusing a token transfer to the zero address (burn)"));
    }
    if to == contract {
        return Err(invalid("refusing a token transfer to the token contract itself"));
    }
    if contract == [0; 20] || contract == *sender {
        return Err(invalid("token contract is not a contract address"));
    }
    let positive = |k: &str| {
        let n = num::uint(req(k)?, 256)?;
        match n == [0; 32] {
            true => Err(invalid(format!("{k} must be positive"))),
            false => Ok(n),
        }
    };
    let data = match standard {
        "erc20" => [&selector("transfer(address,uint256)")[..], &word_address(&to), &positive("amount")?].concat(),
        "erc721" => [
            &selector("safeTransferFrom(address,address,uint256)")[..],
            &word_address(sender),
            &word_address(&to),
            &num::uint(req("tokenId")?, 256)?,
        ]
        .concat(),
        _ => {
            let extra = get("data").map(|v| num::hex_bytes(text(v)?)).transpose()?.unwrap_or_default();
            let padded = [extra.clone(), vec![0; (32 - extra.len() % 32) % 32]].concat();
            [
                &selector("safeTransferFrom(address,address,uint256,uint256,bytes)")[..],
                &word_address(sender),
                &word_address(&to),
                &num::uint(req("tokenId")?, 256)?,
                &positive("amount")?,
                &word_usize(0xa0),
                &word_usize(extra.len()),
                &padded,
            ]
            .concat()
        }
    };
    Ok((contract, data))
}

impl Transaction {
    pub fn from_request(tx: &Value, sender: &[u8; 20]) -> Result<Self> {
        let Some(token) = tx.get("token").filter(|v| !v.is_null()) else { return Self::from_json(tx) };
        let obj = tx.as_object().ok_or_else(|| invalid("transaction must be an object"))?;
        for k in ["to", "data", "input"] {
            if obj.get(k).is_some_and(|v| !v.is_null()) {
                return Err(invalid(format!("a token transfer sets {k} itself")));
            }
        }
        if obj
            .get("value")
            .filter(|v| !v.is_null())
            .map(|v| num::uint(v, 256))
            .transpose()?
            .is_some_and(|v| v != [0; 32])
        {
            return Err(invalid("a token transfer must not also send native value"));
        }
        let (contract, data) = token_call(token, sender)?;
        let mut plain = obj.clone();
        plain.remove("token");
        plain.insert("to".into(), Value::String(format!("0x{}", hex::encode(contract))));
        plain.insert("data".into(), Value::String(format!("0x{}", hex::encode(data))));
        Self::from_json(&Value::Object(plain))
    }

    pub fn from_json(tx: &Value) -> Result<Self> {
        let field = |k: &str| tx.get(k).filter(|v| !v.is_null());
        let required = |k: &str| field(k).ok_or_else(|| invalid(format!("transaction is missing {k}")));
        let either = |a: &str, b: &str| match (field(a), field(b)) {
            (Some(x), Some(y)) if x != y => Err(invalid(format!("conflicting {a} and {b}"))),
            (x, y) => Ok(x.or(y)),
        };
        let fee = match (field("type").map(num::u64).transpose()?, field("gasPrice"), field("maxFeePerGas")) {
            (None | Some(0), Some(price), None) => {
                if field("maxPriorityFeePerGas").or(field("accessList")).is_some() {
                    return Err(invalid("legacy transaction with EIP-1559 fields"));
                }
                Fee::Legacy { gas_price: num::u128(price)? }
            }
            (None | Some(2), None, Some(max)) => {
                let (max_fee_per_gas, max_priority_fee_per_gas) =
                    (num::u128(max)?, num::u128(required("maxPriorityFeePerGas")?)?);
                if max_priority_fee_per_gas > max_fee_per_gas {
                    return Err(invalid("maxPriorityFeePerGas exceeds maxFeePerGas"));
                }
                let access_list = field("accessList").map(access_list).transpose()?.unwrap_or_default();
                Fee::Eip1559 { max_priority_fee_per_gas, max_fee_per_gas, access_list }
            }
            _ => return Err(invalid("expected a type 0 transaction with gasPrice or type 2 with maxFeePerGas")),
        };
        Ok(Transaction {
            chain_id: num::u64(required("chainId")?)?,
            nonce: num::u64(required("nonce")?)?,
            gas_limit: num::u64(either("gas", "gasLimit")?.ok_or_else(|| invalid("transaction is missing gas"))?)?,
            fee,
            to: field("to").map(|v| parse_ethereum(text(v)?)).transpose()?,
            value: field("value").map(|v| num::uint(v, 256)).transpose()?.unwrap_or_default(),
            data: either("data", "input")?.map(|v| num::hex_bytes(text(v)?)).transpose()?.unwrap_or_default(),
        })
    }

    pub fn signing_hash(&self) -> [u8; 32] {
        let mut fields = self.fields();
        match self.fee {
            Fee::Legacy { .. } => {
                fields.extend([rlp::uint(self.chain_id.into()), rlp::uint(0), rlp::uint(0)]);
                keccak256(&rlp::list(&fields))
            }
            Fee::Eip1559 { .. } => keccak256(&[&[2][..], &rlp::list(&fields)].concat()),
        }
    }

    pub fn sign(&self, key: &SecpKey) -> Signed {
        let sig = sign_prehash(key, &self.signing_hash());
        let (kind, v) = match self.fee {
            Fee::Legacy { .. } => (None, u128::from(sig.recovery_id) + 35 + 2 * u128::from(self.chain_id)),
            Fee::Eip1559 { .. } => (Some(2), sig.recovery_id.into()),
        };
        let mut fields = self.fields();
        fields.extend([rlp::uint(v), rlp::uint_be(&sig.r), rlp::uint_be(&sig.s)]);
        let raw: Vec<u8> = kind.into_iter().chain(rlp::list(&fields)).collect();
        let id = format!("0x{}", hex::encode(keccak256(&raw)));
        Signed::new(raw, id)
    }

    fn fields(&self) -> Vec<Vec<u8>> {
        let (nonce, gas) = (rlp::uint(self.nonce.into()), rlp::uint(self.gas_limit.into()));
        let tail =
            [rlp::bytes(self.to.as_ref().map_or(&[][..], |a| a)), rlp::uint_be(&self.value), rlp::bytes(&self.data)];
        match &self.fee {
            Fee::Legacy { gas_price } => [nonce, rlp::uint(*gas_price), gas].into_iter().chain(tail).collect(),
            Fee::Eip1559 { max_priority_fee_per_gas, max_fee_per_gas, access_list } => {
                let access = access_list
                    .iter()
                    .map(|(a, keys)| {
                        rlp::list(&[rlp::bytes(a), rlp::list(&keys.iter().map(|k| rlp::bytes(k)).collect::<Vec<_>>())])
                    })
                    .collect::<Vec<_>>();
                [
                    rlp::uint(self.chain_id.into()),
                    nonce,
                    rlp::uint(*max_priority_fee_per_gas),
                    rlp::uint(*max_fee_per_gas),
                    gas,
                ]
                .into_iter()
                .chain(tail)
                .chain([rlp::list(&access)])
                .collect()
            }
        }
    }
}

pub fn personal_message_hash(message: &[u8]) -> [u8; 32] {
    keccak256(&[format!("\x19Ethereum Signed Message:\n{}", message.len()).as_bytes(), message].concat())
}

fn text(v: &Value) -> Result<&str> {
    v.as_str().ok_or_else(|| invalid(format!("expected a string, got {v}")))
}

fn access_list(v: &Value) -> Result<AccessList> {
    let entries = v.as_array().ok_or_else(|| invalid("accessList must be an array"))?;
    entries
        .iter()
        .map(|e| {
            let keys = e
                .get("storageKeys")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("accessList entry needs storageKeys"))?;
            let keys = keys
                .iter()
                .map(|k| num::hex_bytes(text(k)?)?.try_into().map_err(|_| invalid("storage key must be 32 bytes")))
                .collect::<Result<_>>()?;
            Ok((parse_ethereum(text(e.get("address").unwrap_or(&Value::Null))?)?, keys))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn eip155_spec() -> Value {
        json!({ "chainId": 1, "nonce": 9, "gasPrice": "20000000000", "gas": 21000,
                "to": "0x3535353535353535353535353535353535353535", "value": "1000000000000000000" })
    }

    #[test]
    fn eip155_official_vector() {
        let tx = Transaction::from_json(&eip155_spec()).unwrap();
        assert_eq!(hex::encode(tx.signing_hash()), "daf5a779ae972f972197303d7b574746c7ef83eadac0f2791ad23db92e4c8e53");
        let key = SecpKey::from_bytes(&[0x46; 32]).unwrap();
        assert_eq!(
            hex::encode(tx.sign(&key).raw),
            "f86c098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a76400008025a028ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276a067cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83"
        );
    }

    #[test]
    fn rejects_ambiguous_or_unsafe_requests() {
        let with = |k: &str, v: Value| {
            let mut tx = eip155_spec();
            tx[k] = v;
            Transaction::from_json(&tx)
        };
        assert!(with("maxFeePerGas", json!(1)).is_err());
        assert!(with("type", json!("0x1")).is_err());
        assert!(with("type", json!(2)).is_err());
        assert!(with("accessList", json!([])).is_err());
        assert!(with("gasLimit", json!(21001)).is_err());
        assert!(with("gasLimit", json!(21000)).is_ok());
        assert!(with("to", json!("0x3535")).is_err());
        assert!(with("value", json!("-1")).is_err());
        assert!(with("data", json!("abcd")).is_err());
        assert!(with("nonce", Value::Null).is_err());
        let fees = json!({ "chainId": 1, "nonce": 0, "gas": 1, "maxFeePerGas": 1, "maxPriorityFeePerGas": 2 });
        assert!(Transaction::from_json(&fees).is_err());
    }

    #[test]
    fn contract_creation_has_empty_to() {
        let tx =
            Transaction::from_json(&json!({ "chainId": 1, "nonce": 0, "gasPrice": 1, "gas": 1, "data": "0x6000" }))
                .unwrap();
        assert_eq!(tx.to, None);
        assert_eq!(tx.fields()[3], vec![0x80]);
    }
}
