use serde_json::{json, Value};

use super::gasless::Request;
use super::plan::{balance, holdings, plan_send, rails};
use super::request::PayRequest;
use super::{registry, Usd};
use crate::error::{invalid, Result};

pub fn registry_json() -> Value {
    registry()
        .iter()
        .map(|c| {
            json!({
                "id": c.id(),
                "network": c.network,
                "symbol": c.symbol,
                "contract": c.contract,
                "decimals": c.decimals,
                "chainId": c.chain_id,
                "gasless": c.eip3009.is_some(),
            })
        })
        .collect()
}

pub fn usd_json(u: Usd) -> Value {
    json!({ "micros": u.micros().to_string(), "exact": u.exact(), "display": u.display() })
}

pub fn parse_usd(s: &str) -> Result<Value> {
    Usd::parse(s).map(usd_json)
}

pub fn balance_json(held: &Value) -> Result<Value> {
    let b = balance(&holdings(held)?)?;
    let rows: Vec<Value> = b
        .rows
        .iter()
        .map(|(c, u, f)| json!({ "token": c.id(), "network": c.network, "symbol": c.symbol, "usd": usd_json(*u), "frozen": f }))
        .collect();
    Ok(json!({ "total": usd_json(b.total), "frozen": usd_json(b.frozen), "rows": rows }))
}

pub fn plan_send_json(held: &Value, to: &Value, amount: &str, gas_networks: &Value) -> Result<Value> {
    let gas = gas_networks
        .as_array()
        .ok_or_else(|| invalid("gasNetworks must be a list of network names"))?
        .iter()
        .map(|g| g.as_str().map(str::to_owned).ok_or_else(|| invalid("gas network must be a string")))
        .collect::<Result<Vec<_>>>()?;
    let legs = plan_send(&holdings(held)?, &rails(to)?, Usd::parse(amount)?, &gas)?;
    Ok(legs.iter().map(|l| l.request()).collect())
}

pub fn usd_request<'a>(v: &'a Value, now: u64) -> Result<(Request<'a>, Usd)> {
    let obj = v.as_object().ok_or_else(|| invalid("authorization request must be an object"))?;
    if let Some(k) =
        obj.keys().find(|k| !matches!(k.as_str(), "token" | "to" | "amount" | "validAfter" | "validBefore" | "nonce"))
    {
        return Err(invalid(format!("unexpected field {k}")));
    }
    let s = |k: &str| v[k].as_str().ok_or_else(|| invalid(format!("{k} must be a string")));
    let amount = Usd::parse(s("amount")?)?;
    let nonce = match v.get("nonce").filter(|n| !n.is_null()) {
        None => None,
        Some(n) => {
            Some(crate::signing::hex_fixed::<32>("nonce", n.as_str().ok_or_else(|| invalid("nonce must be hex"))?)?)
        }
    };
    let u = |k: &str, default: u64| match v.get(k).filter(|x| !x.is_null()) {
        None => Ok(default),
        Some(x) => crate::num::u64(x),
    };
    let req = Request {
        token: s("token")?,
        to: s("to")?,
        amount,
        valid_after: u("validAfter", 0)?,
        valid_before: u("validBefore", now + 600)?,
        nonce,
        now,
    };
    Ok((req, amount))
}

pub fn read_pay_request(uri: &str, now: u64) -> Result<Value> {
    let req = PayRequest::parse(uri, now)?;
    let mut links = serde_json::Map::new();
    for coin in registry() {
        let link = match coin.network.as_str() {
            "solana" => req.solana_pay(&coin.id()),
            _ if coin.chain_id.is_some() => req.eip681(&coin.id()),
            _ => continue,
        };
        if let Ok(l) = link {
            links.insert(coin.id(), l.into());
        }
    }
    let mut out = req.to_json();
    out["links"] = links.into();
    if let Some(a) = req.amount {
        out["amountUsd"] = usd_json(a);
    }
    Ok(out)
}
