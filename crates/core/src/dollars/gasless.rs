use rand::RngCore;
use serde_json::{json, Value};

use super::{find, Usd};
use crate::address::{eip55, parse_ethereum};
use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::signing::{eip712, sign_prehash};

pub const MAX_WINDOW: u64 = 24 * 3600;

#[derive(Debug, Clone, PartialEq)]
pub struct Authorization {
    pub token: String,
    pub typed_data: Value,
    pub signature: [u8; 65],
}

impl Authorization {
    pub fn to_json(&self) -> Value {
        json!({
            "token": self.token,
            "typedData": self.typed_data,
            "signature": format!("0x{}", hex::encode(self.signature)),
            "v": self.signature[64],
            "r": format!("0x{}", hex::encode(&self.signature[..32])),
            "s": format!("0x{}", hex::encode(&self.signature[32..64])),
        })
    }
}

pub struct Request<'a> {
    pub token: &'a str,
    pub to: &'a str,
    pub amount: Usd,
    pub valid_after: u64,
    pub valid_before: u64,
    pub nonce: Option<[u8; 32]>,
    pub now: u64,
}

pub fn authorize(key: &SecpKey, from: &[u8; 20], req: &Request) -> Result<Authorization> {
    let coin = find(req.token)?;
    let domain = coin.eip3009.as_ref().ok_or_else(|| {
        invalid(format!("{} has no gasless transfers (EIP-3009); send it as a normal transfer", coin.id()))
    })?;
    let to = parse_ethereum(req.to)?;
    if to == [0; 20] || to == *from {
        return Err(invalid("recipient must be another, non-zero address"));
    }
    if to == parse_ethereum(&coin.contract)? {
        return Err(invalid("recipient is the token contract"));
    }
    if req.amount == Usd::ZERO {
        return Err(invalid("amount must be positive"));
    }
    let start = req.valid_after.max(req.now);
    if req.valid_before <= req.now {
        return Err(invalid("authorization would already be expired"));
    }
    if req.valid_before - start > MAX_WINDOW {
        return Err(invalid(format!("authorization window exceeds {MAX_WINDOW} seconds")));
    }
    if req.valid_after > req.now + MAX_WINDOW {
        return Err(invalid("authorization starts too far in the future"));
    }
    let nonce = req.nonce.unwrap_or_else(|| {
        let mut n = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut n);
        n
    });
    let typed_data = json!({
        "types": {
            "EIP712Domain": [
                { "name": "name", "type": "string" },
                { "name": "version", "type": "string" },
                { "name": "chainId", "type": "uint256" },
                { "name": "verifyingContract", "type": "address" }
            ],
            "TransferWithAuthorization": [
                { "name": "from", "type": "address" },
                { "name": "to", "type": "address" },
                { "name": "value", "type": "uint256" },
                { "name": "validAfter", "type": "uint256" },
                { "name": "validBefore", "type": "uint256" },
                { "name": "nonce", "type": "bytes32" }
            ]
        },
        "primaryType": "TransferWithAuthorization",
        "domain": {
            "name": domain.name,
            "version": domain.version,
            "chainId": coin.chain_id.expect("EIP-3009 tokens are EVM"),
            "verifyingContract": coin.contract,
        },
        "message": {
            "from": eip55(from),
            "to": eip55(&to),
            "value": coin.to_units(req.amount)?.to_string(),
            "validAfter": req.valid_after.to_string(),
            "validBefore": req.valid_before.to_string(),
            "nonce": format!("0x{}", hex::encode(nonce)),
        }
    });
    let signature = sign_prehash(key, &eip712::digest(&typed_data)?).rsv();
    Ok(Authorization { token: coin.id(), typed_data, signature })
}
