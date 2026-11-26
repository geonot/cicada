use serde_json::{Map, Value};

use crate::address::eip55;
use crate::error::{invalid, Result};
use crate::num::{self, U256};
use crate::signing::eip712;
use crate::signing::evm::{selector, Fee, Transaction};

const MONTH: u64 = 30 * 24 * 3600;

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub action: &'static str,
    pub details: Map<String, Value>,
    pub flags: Vec<&'static str>,
}

impl Review {
    fn new(action: &'static str) -> Self {
        Review { action, details: Map::new(), flags: vec![] }
    }

    fn set(&mut self, k: &str, v: impl Into<Value>) {
        self.details.insert(k.into(), v.into());
    }

    fn flag(&mut self, f: &'static str) {
        if !self.flags.contains(&f) {
            self.flags.push(f);
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({ "action": self.action, "details": self.details, "flags": self.flags })
    }
}

pub fn decimal(v: &U256) -> String {
    let mut n = *v;
    let mut digits = vec![];
    while n != [0; 32] {
        let mut rem = 0u32;
        for b in n.iter_mut() {
            let cur = rem << 8 | u32::from(*b);
            *b = (cur / 10) as u8;
            rem = cur % 10;
        }
        digits.push(b'0' + rem as u8);
    }
    match digits.is_empty() {
        true => "0".into(),
        false => digits.iter().rev().map(|d| *d as char).collect(),
    }
}

fn widen(n: u128) -> U256 {
    let mut out = [0u8; 32];
    out[16..].copy_from_slice(&n.to_be_bytes());
    out
}

fn mul(a: u64, b: u128) -> U256 {
    let (lo, hi) = (b as u64 as u128 * a as u128, (b >> 64) * a as u128);
    let mut out = widen(lo);
    let mut carry = 0u16;
    let hi = widen(hi);
    for i in (0..24).rev() {
        let s = u16::from(out[i]) + u16::from(hi[i + 8]) + carry;
        out[i] = s as u8;
        carry = s >> 8;
    }
    out
}

fn huge(v: &U256) -> bool {
    v[..16] != [0; 16]
}

fn hex_addr(a: &[u8; 20]) -> String {
    eip55(a)
}

struct Args<'a>(&'a [u8]);

impl Args<'_> {
    fn word(&self, i: usize) -> Option<U256> {
        self.0.get(i * 32..i * 32 + 32).map(|w| w.try_into().unwrap())
    }

    fn address(&self, i: usize) -> Option<[u8; 20]> {
        self.word(i).filter(|w| w[..12] == [0; 12]).map(|w| w[12..].try_into().unwrap())
    }

    fn boolean(&self, i: usize) -> Option<bool> {
        self.word(i).and_then(|w| match (w[..31] == [0; 31], w[31]) {
            (true, 0) => Some(false),
            (true, 1) => Some(true),
            _ => None,
        })
    }
}

pub fn transaction(tx: &Value, sender: &[u8; 20]) -> Result<Review> {
    let t = Transaction::from_request(tx, sender)?;
    let mut r = match (&t.to, t.data.is_empty()) {
        (None, _) => {
            let mut r = Review::new("contract-deployment");
            r.flag("contract-deployment");
            r
        }
        (Some(_), true) => Review::new("native-transfer"),
        (Some(_), false) => calldata(&t.data, sender),
    };
    r.set("chainId", t.chain_id);
    r.set("nonce", t.nonce);
    if let Some(to) = t.to {
        r.set("to", hex_addr(&to));
        if to == [0; 20] {
            r.flag("zero-address-recipient");
        }
        if to == *sender && t.data.is_empty() {
            r.flag("self-transfer");
        }
    }
    r.set("value", decimal(&t.value));
    if t.value != [0; 32] && !t.data.is_empty() {
        r.flag("value-with-call");
    }
    let per_gas = match &t.fee {
        Fee::Legacy { gas_price } => *gas_price,
        Fee::Eip1559 { max_fee_per_gas, .. } => *max_fee_per_gas,
    };
    r.set("gasLimit", t.gas_limit);
    r.set("maxNetworkFee", decimal(&mul(t.gas_limit, per_gas)));
    Ok(r)
}

fn calldata(data: &[u8], sender: &[u8; 20]) -> Review {
    let blind = || {
        let mut r = Review::new("contract-call");
        r.flag("blind-signing");
        r
    };
    let Some((sel, rest)) = data.split_first_chunk::<4>() else { return blind() };
    let a = Args(rest);
    let is = |sig: &str| *sel == selector(sig);
    let mut r;
    if is("transfer(address,uint256)") {
        let (Some(to), Some(amount)) = (a.address(0), a.word(1)) else { return blind() };
        r = Review::new("erc20-transfer");
        r.set("recipient", hex_addr(&to));
        r.set("amount", decimal(&amount));
        if to == [0; 20] {
            r.flag("zero-address-recipient");
        }
    } else if is("approve(address,uint256)") || is("increaseAllowance(address,uint256)") {
        let (Some(spender), Some(amount)) = (a.address(0), a.word(1)) else { return blind() };
        r = Review::new("erc20-approve");
        r.set("spender", hex_addr(&spender));
        r.set("amount", decimal(&amount));
        match (amount == [0; 32], huge(&amount)) {
            (true, _) => r.action = "erc20-revoke",
            (_, true) => r.flag("unlimited-approval"),
            _ => r.flag("token-approval"),
        }
    } else if is("setApprovalForAll(address,bool)") {
        let (Some(operator), Some(approved)) = (a.address(0), a.boolean(1)) else { return blind() };
        r = Review::new(if approved { "nft-approve-all" } else { "nft-revoke-all" });
        r.set("operator", hex_addr(&operator));
        if approved {
            r.flag("approval-for-all");
        }
    } else if is("transferFrom(address,address,uint256)")
        || is("safeTransferFrom(address,address,uint256)")
        || is("safeTransferFrom(address,address,uint256,bytes)")
        || is("safeTransferFrom(address,address,uint256,uint256,bytes)")
    {
        let (Some(from), Some(to), Some(id)) = (a.address(0), a.address(1), a.word(2)) else { return blind() };
        let erc1155 = is("safeTransferFrom(address,address,uint256,uint256,bytes)");
        r = Review::new(if erc1155 { "erc1155-transfer" } else { "token-transfer-from" });
        r.set("from", hex_addr(&from));
        r.set("recipient", hex_addr(&to));
        r.set(
            if erc1155 || is("transferFrom(address,address,uint256)") { "idOrAmount" } else { "tokenId" },
            decimal(&id),
        );
        if erc1155 {
            let Some(amount) = a.word(3) else { return blind() };
            r.set("tokenId", decimal(&id));
            r.details.remove("idOrAmount");
            r.set("amount", decimal(&amount));
        }
        if from != *sender {
            r.flag("transfer-from-other");
        }
        if to == [0; 20] {
            r.flag("zero-address-recipient");
        }
    } else if is("safeBatchTransferFrom(address,address,uint256[],uint256[],bytes)") {
        r = Review::new("erc1155-batch-transfer");
        if let (Some(from), Some(to)) = (a.address(0), a.address(1)) {
            r.set("from", hex_addr(&from));
            r.set("recipient", hex_addr(&to));
            if from != *sender {
                r.flag("transfer-from-other");
            }
        }
    } else {
        r = blind();
        r.set("selector", format!("0x{}", hex::encode(sel)));
    }
    r
}

pub fn personal_message(message: &[u8]) -> Review {
    let mut r = Review::new("personal-sign");
    match std::str::from_utf8(message) {
        Ok(text) if !text.chars().any(|c| c.is_control() && !c.is_whitespace()) => r.set("text", text),
        _ => {
            r.set("hex", format!("0x{}", hex::encode(message)));
            r.flag("binary-message");
        }
    }
    if message.len() == 32 {
        r.flag("blind-signing");
    }
    r
}

pub fn typed_data(typed: &Value, expected_chain: Option<u64>, now: u64) -> Result<Review> {
    eip712::digest(typed)?;
    let primary = typed["primaryType"].as_str().unwrap_or_default();
    let (domain, msg) = (&typed["domain"], &typed["message"]);
    let uint = |v: &Value| num::uint(v, 256).ok();
    let addr = |v: &Value| v.as_str().map(str::to_owned);
    let mut r = Review::new("typed-data");
    let deadline = |r: &mut Review, k: &str, v: &Value, zero_means_never: bool| {
        let Some(d) = uint(v) else { return };
        r.set(k, decimal(&d));
        let secs = (d[..24] == [0; 24]).then(|| u64::from_be_bytes(d[24..].try_into().unwrap()));
        match secs {
            Some(0) if zero_means_never => r.flag("never-expires"),
            Some(s) if s < now => r.flag("expired"),
            Some(s) if s <= now.saturating_add(MONTH) => {}
            _ => r.flag("long-expiry"),
        }
    };
    let amount = |r: &mut Review, k: &str, v: &Value| {
        if let Some(a) = uint(v) {
            r.set(k, decimal(&a));
            if huge(&a) {
                r.flag("unlimited-approval");
            }
        }
    };
    match primary {
        "Permit" if msg.get("allowed").is_some() => {
            r.action = "dai-permit";
            r.flag("permit");
            r.set("spender", addr(&msg["spender"]).unwrap_or_default());
            if msg["allowed"] == Value::Bool(true) {
                r.flag("unlimited-approval");
            }
            deadline(&mut r, "expiry", &msg["expiry"], true);
        }
        "Permit" => {
            r.action = "erc2612-permit";
            r.flag("permit");
            r.set("spender", addr(&msg["spender"]).unwrap_or_default());
            amount(&mut r, "amount", &msg["value"]);
            deadline(&mut r, "deadline", &msg["deadline"], false);
        }
        "PermitSingle" | "PermitBatch" => {
            r.action = "permit2-allowance";
            r.flag("permit");
            r.set("spender", addr(&msg["spender"]).unwrap_or_default());
            let details: Vec<&Value> = match &msg["details"] {
                Value::Array(a) => a.iter().collect(),
                d => vec![d],
            };
            let tokens: Vec<Value> = details.iter().filter_map(|d| d.get("token").cloned()).collect();
            r.set("tokens", tokens);
            for d in details {
                amount(&mut r, "amount", &d["amount"]);
                deadline(&mut r, "expiration", &d["expiration"], false);
            }
            deadline(&mut r, "sigDeadline", &msg["sigDeadline"], false);
        }
        "PermitTransferFrom" | "PermitBatchTransferFrom" | "PermitWitnessTransferFrom" => {
            r.action = "permit2-transfer";
            r.flag("permit");
            r.set("spender", addr(&msg["spender"]).unwrap_or_default());
            let permitted: Vec<&Value> = match &msg["permitted"] {
                Value::Array(a) => a.iter().collect(),
                p => vec![p],
            };
            for p in permitted {
                amount(&mut r, "amount", &p["amount"]);
            }
            deadline(&mut r, "deadline", &msg["deadline"], false);
        }
        "OrderComponents" => {
            r.action = "marketplace-order";
            r.flag("marketplace-listing");
            r.set("offerer", addr(&msg["offerer"]).unwrap_or_default());
            deadline(&mut r, "endTime", &msg["endTime"], false);
        }
        _ => {}
    }
    r.set("primaryType", primary);
    for k in ["name", "version", "verifyingContract"] {
        if let Some(v) = domain.get(k).filter(|v| !v.is_null()) {
            r.set(k, v.clone());
        }
    }
    match domain.get("chainId").filter(|v| !v.is_null()).map(num::u64).transpose() {
        Ok(Some(id)) => {
            r.set("chainId", id);
            if expected_chain.is_some_and(|e| e != id) {
                r.flag("chain-mismatch");
            }
        }
        Ok(None) => r.flag("no-chain-id"),
        Err(_) => return Err(invalid("domain chainId is not a u64")),
    }
    if r.flags.contains(&"permit") && domain.get("verifyingContract").map_or(true, Value::is_null) {
        r.flag("no-verifying-contract");
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_and_fee_math() {
        assert_eq!(decimal(&[0; 32]), "0");
        assert_eq!(
            decimal(&[0xff; 32]),
            "115792089237316195423570985008687907853269984665640564039457584007913129639935"
        );
        assert_eq!(decimal(&mul(21000, 20_000_000_000)), "420000000000000");
        assert_eq!(decimal(&mul(u64::MAX, u128::MAX)), "6277101735386680763495507056286727952620534092958556749825");
    }
}
