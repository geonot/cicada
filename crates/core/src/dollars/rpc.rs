use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::{find, registry};
use crate::address::{decode_tron, parse_ethereum};
use crate::error::{invalid, Error, Result};
use crate::num;
use crate::signing::evm::{selector, token_call, Transaction};
use crate::validate::validate;
use crate::Chain;

const TRON_JSONRPC: &str = "/jsonrpc";
const TRON_BROADCAST: &str = "/wallet/broadcasthex";
const TRON_TX_INFO: &str = "/wallet/gettransactioninfobyid";
const TRON_FEE_LIMIT: u64 = 40_000_000;
const TRON_VALIDITY_MS: u64 = 10 * 60 * 1000;
const EVM_GAS_CAP: u64 = 250_000;
const SOL_COMPUTE_UNITS: u64 = 80_000;
const SOL_MAX_CU_PRICE: u64 = 2_000_000;
const SOL_BASE_FEE: u64 = 5_000;

fn kind(network: &str) -> Chain {
    match network {
        "solana" => Chain::Solana,
        "tron" => Chain::Tron,
        _ => Chain::Ethereum,
    }
}

fn known(network: &str) -> Result<&str> {
    match registry().iter().any(|c| c.network == network) {
        true => Ok(network),
        false => Err(invalid(format!("{network} carries no supported dollar token"))),
    }
}

fn call(id: &str, network: &str, method: &str, params: Value) -> Value {
    let path = if network == "tron" { TRON_JSONRPC } else { "" };
    json!({
        "id": id,
        "network": network,
        "path": path,
        "body": { "jsonrpc": "2.0", "id": id, "method": method, "params": params }
    })
}

fn check_owners(owners: &Value) -> Result<()> {
    let obj = owners.as_object().ok_or_else(|| invalid("addresses must be an object of {evm, solana, tron}"))?;
    match obj.keys().find(|k| !matches!(k.as_str(), "evm" | "solana" | "tron")) {
        Some(k) => Err(invalid(format!("unexpected address field {k}"))),
        None => Ok(()),
    }
}

fn owner(owners: &Value, network: &str) -> Result<Option<String>> {
    let chain = kind(network);
    let key = match chain {
        Chain::Solana => "solana",
        Chain::Tron => "tron",
        _ => "evm",
    };
    let Some(raw) = owners.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let raw = raw.as_str().ok_or_else(|| invalid(format!("{key} address must be a string")))?;
    let v = validate(chain, raw)?;
    Ok(Some(match chain {
        Chain::Tron => hex20(&decode_tron(&v.normalized)?[1..]),
        Chain::Ethereum => v.normalized.to_ascii_lowercase(),
        _ => v.normalized,
    }))
}

fn hex20(b: &[u8]) -> String {
    format!("0x{}", hex::encode(b))
}

fn contract_hex(network: &str, contract: &str) -> Result<String> {
    match kind(network) {
        Chain::Tron => Ok(hex20(&decode_tron(contract)?[1..])),
        _ => Ok(contract.to_ascii_lowercase()),
    }
}

fn balance_of(holder: &str) -> String {
    format!("0x{}{:0>64}", hex::encode(selector("balanceOf(address)")), &holder[2..])
}

pub fn holdings_queries(owners: &Value) -> Result<Value> {
    check_owners(owners)?;
    let mut out = vec![];
    let mut networks: Vec<&str> = vec![];
    for c in registry() {
        let Some(who) = owner(owners, &c.network)? else { continue };
        let id = format!("bal:{}", c.id());
        out.push(match kind(&c.network) {
            Chain::Solana => call(
                &id,
                &c.network,
                "getTokenAccountsByOwner",
                json!([who, { "mint": c.contract }, { "encoding": "jsonParsed", "commitment": "confirmed" }]),
            ),
            _ => call(
                &id,
                &c.network,
                "eth_call",
                json!([{ "to": contract_hex(&c.network, &c.contract)?, "data": balance_of(&who) }, "latest"]),
            ),
        });
        if !networks.contains(&c.network.as_str()) {
            networks.push(&c.network);
            let id = format!("native:{}", c.network);
            out.push(match kind(&c.network) {
                Chain::Solana => call(&id, &c.network, "getBalance", json!([who, { "commitment": "confirmed" }])),
                _ => call(&id, &c.network, "eth_getBalance", json!([who, "latest"])),
            });
        }
    }
    Ok(out.into())
}

fn result(r: &Value) -> Result<&Value> {
    if let Some(e) = r.get("error").filter(|e| !e.is_null()) {
        let msg = e.get("message").and_then(Value::as_str).map_or_else(|| e.to_string(), str::to_owned);
        return Err(Error::Rejected(msg));
    }
    r.get("result").ok_or_else(|| invalid("response has neither result nor error"))
}

fn responses(v: &Value) -> Result<Map<String, Value>> {
    let list = v.as_array().ok_or_else(|| invalid("responses must be a list of JSON-RPC responses"))?;
    let mut m = Map::new();
    for r in list {
        let id = r.get("id").and_then(Value::as_str).ok_or_else(|| invalid("response id must be a string"))?;
        if m.insert(id.into(), r.clone()).is_some() {
            return Err(invalid(format!("duplicate response {id}")));
        }
    }
    Ok(m)
}

fn spl_units(result: &Value, mint: &str) -> Result<(u128, bool)> {
    let accounts = result["value"].as_array().ok_or_else(|| invalid("expected a list of token accounts"))?;
    let (mut free, mut frozen) = (0u128, 0u128);
    for a in accounts {
        let info = &a["account"]["data"]["parsed"]["info"];
        if info["mint"].as_str() != Some(mint) {
            return Err(invalid("token account for a different mint"));
        }
        let units = info["tokenAmount"]["amount"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u128>().ok())
            .ok_or_else(|| invalid("bad token amount"))?;
        let slot = match info["state"].as_str() {
            Some("frozen") => &mut frozen,
            Some("initialized") => &mut free,
            _ => return Err(invalid("bad token account state")),
        };
        *slot = slot.checked_add(units).ok_or_else(|| invalid("token amount overflows"))?;
    }
    Ok(match free == 0 && frozen > 0 {
        true => (frozen, true),
        false => (free, false),
    })
}

pub fn holdings_from(responses_json: &Value) -> Result<Value> {
    let (mut holdings, mut native, mut failed) = (vec![], Map::new(), vec![]);
    for (id, r) in responses(responses_json)? {
        let parsed = (|| -> Result<()> {
            let res = result(&r)?;
            if let Some(token) = id.strip_prefix("bal:") {
                let coin = find(token)?;
                let (units, frozen) = match kind(&coin.network) {
                    Chain::Solana => spl_units(res, &coin.contract)?,
                    _ => (num::u128(res)?, false),
                };
                if units > 0 {
                    holdings.push(json!({ "token": coin.id(), "units": units.to_string(), "frozen": frozen }));
                }
                return Ok(());
            }
            let network = id.strip_prefix("native:").ok_or_else(|| invalid(format!("unexpected response id {id}")))?;
            let amount = match kind(known(network)?) {
                Chain::Solana => u128::from(res["value"].as_u64().ok_or_else(|| invalid("bad lamport balance"))?),
                _ => num::u128(res)?,
            };
            native.insert(network.into(), amount.to_string().into());
            Ok(())
        })();
        if let Err(e) = parsed {
            failed.push(json!({ "id": id, "code": e.code(), "message": e.to_string() }));
        }
    }
    let gas: Vec<&String> = native.iter().filter(|(_, v)| v.as_str() != Some("0")).map(|(k, _)| k).collect();
    Ok(json!({ "holdings": holdings, "native": native, "gasNetworks": gas, "failed": failed }))
}

fn legs(plan: &Value) -> Result<&Vec<Value>> {
    plan.as_array().ok_or_else(|| invalid("plan must be the list returned by planSend"))
}

fn leg_ids(leg: &Value) -> Result<(&str, &str)> {
    let token = leg["token"].as_str().ok_or_else(|| invalid("leg token must be a string"))?;
    let coin = find(token)?;
    let network = leg["network"].as_str().ok_or_else(|| invalid("leg network must be a string"))?;
    if coin.network != network {
        return Err(invalid(format!("{token} is not on {network}")));
    }
    Ok((token, network))
}

fn gasless(leg: &Value) -> bool {
    leg["method"] == "eip3009"
}

fn evm_sender(owners: &Value, network: &str) -> Result<String> {
    owner(owners, network)?.ok_or_else(|| invalid(format!("no sending address for {network}")))
}

pub fn prepare_queries(plan: &Value, owners: &Value) -> Result<Value> {
    check_owners(owners)?;
    let mut out: Vec<Value> = vec![];
    for leg in legs(plan)? {
        let (token, network) = leg_ids(leg)?;
        if gasless(leg) {
            continue;
        }
        match kind(network) {
            Chain::Ethereum => {
                let who = evm_sender(owners, network)?;
                let (contract, data) = token_call(&leg["tx"]["token"], &parse_ethereum(&who)?)?;
                out.push(call(
                    &format!("nonce:{network}"),
                    network,
                    "eth_getTransactionCount",
                    json!([who, "pending"]),
                ));
                out.push(call(&format!("block:{network}"), network, "eth_getBlockByNumber", json!(["latest", false])));
                out.push(call(&format!("tip:{network}"), network, "eth_maxPriorityFeePerGas", json!([])));
                out.push(call(
                    &format!("gas:{token}"),
                    network,
                    "eth_estimateGas",
                    json!([{ "from": who, "to": hex20(&contract), "data": format!("0x{}", hex::encode(data)) }]),
                ));
                out.push(call(&format!("native:{network}"), network, "eth_getBalance", json!([who, "latest"])));
            }
            Chain::Solana => {
                out.push(call(
                    "blockhash:solana",
                    network,
                    "getLatestBlockhash",
                    json!([{ "commitment": "confirmed" }]),
                ));
                out.push(call("fees:solana", network, "getRecentPrioritizationFees", json!([[leg["tx"]["mint"]]])));
                if let Some(who) = owner(owners, network)? {
                    out.push(call("native:solana", network, "getBalance", json!([who, { "commitment": "confirmed" }])));
                }
            }
            _ => {
                out.push(call("block:tron", network, "eth_getBlockByNumber", json!(["latest", false])));
                if let Some(who) = owner(owners, network)? {
                    out.push(call("native:tron", network, "eth_getBalance", json!([who, "latest"])));
                }
            }
        }
    }
    let mut seen = vec![];
    out.retain(|q| {
        let fresh = !seen.contains(&q["id"]);
        seen.push(q["id"].clone());
        fresh
    });
    Ok(out.into())
}

fn median_cu_price(fees: &Value) -> Result<u64> {
    let mut prices = fees
        .as_array()
        .ok_or_else(|| invalid("prioritization fees must be a list"))?
        .iter()
        .map(|f| f["prioritizationFee"].as_u64().ok_or_else(|| invalid("bad prioritization fee")))
        .collect::<Result<Vec<_>>>()?;
    prices.sort_unstable();
    Ok(prices.get(prices.len() / 2).copied().unwrap_or(0).min(SOL_MAX_CU_PRICE))
}

pub fn prepare(plan: &Value, owners: &Value, responses_json: &Value, now: u64) -> Result<Value> {
    check_owners(owners)?;
    let rs = responses(responses_json)?;
    let get = |id: String| -> Result<&Value> {
        result(rs.get(&id).ok_or_else(|| invalid(format!("missing response {id}")))?)
    };
    let overflow = || invalid("fee arithmetic overflows");
    let mut offsets: HashMap<&str, u64> = HashMap::new();
    let mut fee_totals: HashMap<&str, (u128, &'static str)> = HashMap::new();
    let mut out = vec![];
    for leg in legs(plan)? {
        let (token, network) = leg_ids(leg)?;
        let mut p = json!({ "token": token, "network": network, "usd": leg["usd"], "gasless": gasless(leg) });
        if gasless(leg) {
            p["authorization"] = json!({ "token": leg["token"], "to": leg["to"], "amount": leg["amount"] });
            out.push(p);
            continue;
        }
        let chain = leg["chain"].as_str().ok_or_else(|| invalid("leg chain must be a string"))?;
        let mut tx = leg["tx"].clone();
        if !tx.is_object() {
            return Err(invalid("leg tx must be an object"));
        }
        let (fee_amount, fee_unit, fee) = match kind(network) {
            Chain::Ethereum => {
                let who = evm_sender(owners, network)?;
                let offset = offsets.entry(network).or_insert(0);
                let nonce = num::u64(get(format!("nonce:{network}"))?)?.checked_add(*offset).ok_or_else(overflow)?;
                *offset += 1;
                let block = get(format!("block:{network}"))?;
                let base = num::u128(
                    block.get("baseFeePerGas").ok_or_else(|| invalid(format!("{network} block has no base fee")))?,
                )?;
                let tip = num::u128(get(format!("tip:{network}"))?)?;
                let estimate = num::u64(get(format!("gas:{token}"))?)?;
                if estimate > EVM_GAS_CAP {
                    return Err(Error::Rejected(format!("{token} transfer would use {estimate} gas")));
                }
                let gas = (estimate + estimate / 5).clamp(21_000, EVM_GAS_CAP);
                let max_fee = base.checked_mul(2).and_then(|b| b.checked_add(tip)).ok_or_else(overflow)?;
                tx["type"] = 2.into();
                tx["nonce"] = nonce.into();
                tx["gas"] = gas.into();
                tx["maxFeePerGas"] = max_fee.to_string().into();
                tx["maxPriorityFeePerGas"] = tip.to_string().into();
                let checked = Transaction::from_request(&tx, &parse_ethereum(&who)?)?;
                let total_wei = checked.max_fee().ok_or_else(overflow)?;
                (total_wei, "wei", json!({ "amount": total_wei.to_string(), "unit": "wei" }))
            }
            Chain::Solana => {
                let hash = get("blockhash:solana".into())?["value"]["blockhash"]
                    .as_str()
                    .ok_or_else(|| invalid("bad latest blockhash"))?;
                let price = median_cu_price(get("fees:solana".into())?)?;
                tx["recentBlockhash"] = hash.into();
                tx["computeUnitLimit"] = SOL_COMPUTE_UNITS.into();
                tx["computeUnitPrice"] = price.into();
                let lamports = SOL_BASE_FEE + (SOL_COMPUTE_UNITS * price).div_ceil(1_000_000);
                (
                    u128::from(lamports),
                    "lamports",
                    json!({ "amount": lamports.to_string(), "unit": "lamports", "excludes": "token account rent if the recipient has none" }),
                )
            }
            _ => {
                let block = get("block:tron".into())?;
                let number = num::u64(&block["number"])?;
                let hash = num::hex_bytes(block["hash"].as_str().ok_or_else(|| invalid("bad tron block hash"))?)?;
                if hash.len() != 32 || hash[..8] != number.to_be_bytes() {
                    return Err(invalid("tron block hash does not carry its block number"));
                }
                let timestamp = now.checked_mul(1000).ok_or_else(overflow)?;
                tx["refBlockBytes"] = hex::encode(&number.to_be_bytes()[6..]).into();
                tx["refBlockHash"] = hex::encode(&hash[8..16]).into();
                tx["timestamp"] = timestamp.into();
                tx["expiration"] = (timestamp + TRON_VALIDITY_MS).into();
                tx["feeLimit"] = TRON_FEE_LIMIT.into();
                (u128::from(TRON_FEE_LIMIT), "sun", json!({ "amount": TRON_FEE_LIMIT.to_string(), "unit": "sun" }))
            }
        };
        let entry = fee_totals.entry(network).or_insert((0, fee_unit));
        entry.0 = entry.0.checked_add(fee_amount).ok_or_else(overflow)?;
        p["chain"] = chain.into();
        p["tx"] = tx;
        p["maxFee"] = fee;
        out.push(p);
    }
    for (network, (needed, unit)) in fee_totals {
        let key = format!("native:{network}");
        if let Some(resp) = rs.get(&key) {
            let res = result(resp)?;
            let have = match kind(network) {
                Chain::Solana => u128::from(res["value"].as_u64().ok_or_else(|| invalid("bad lamport balance"))?),
                _ => num::u128(res)?,
            };
            if have < needed {
                let sym = super::plan::min_native_gas(network).map(|(_, _, _, s)| s).unwrap_or(unit);
                return Err(Error::Rejected(format!(
                    "insufficient {sym} on {network} for network fee: need at most {needed} {unit}, have {have} {unit}"
                )));
            }
        }
    }
    Ok(out.into())
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(c.get(1).copied().unwrap_or(0)) << 8
            | u32::from(c.get(2).copied().unwrap_or(0));
        for i in 0..4 {
            s.push(match i <= c.len() {
                true => A[(n >> (18 - 6 * i)) as usize & 63] as char,
                false => '=',
            });
        }
    }
    s
}

pub fn broadcast_query(network: &str, raw: &[u8]) -> Result<Value> {
    let id = format!("send:{}", known(network)?);
    Ok(match kind(network) {
        Chain::Solana => call(
            &id,
            network,
            "sendTransaction",
            json!([base64(raw), { "encoding": "base64", "preflightCommitment": "confirmed" }]),
        ),
        Chain::Tron => json!({
            "id": id,
            "network": network,
            "path": TRON_BROADCAST,
            "body": { "transaction": hex::encode(raw) }
        }),
        _ => call(&id, network, "eth_sendRawTransaction", json!([format!("0x{}", hex::encode(raw))])),
    })
}

pub fn broadcast_result(network: &str, response: &Value) -> Result<String> {
    let txid = match kind(known(network)?) {
        Chain::Tron => match response["result"].as_bool() {
            Some(true) => response["txid"].as_str(),
            _ => {
                let code = response["code"].as_str().unwrap_or("REJECTED");
                let msg = response["message"].as_str().unwrap_or_default();
                let msg = hex::decode(msg).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| msg.into());
                return Err(Error::Rejected(format!("{code}: {msg}")));
            }
        },
        _ => result(response)?.as_str(),
    };
    txid.map(str::to_owned).ok_or_else(|| invalid("broadcast reply carries no transaction id"))
}

fn normalize_txid(network: &str, txid: &str) -> Result<String> {
    let t = txid.trim();
    if t.is_empty() {
        return Err(invalid("transaction id must not be empty"));
    }
    match kind(network) {
        Chain::Ethereum => {
            let bytes = num::hex_bytes(t)?;
            if bytes.len() != 32 {
                return Err(invalid("EVM transaction hash must be 32 bytes"));
            }
            Ok(format!("0x{}", hex::encode(bytes)))
        }
        Chain::Solana => {
            let bytes = bs58::decode(t).into_vec().map_err(|_| invalid("Solana signature must be base58"))?;
            if bytes.len() != 64 {
                return Err(invalid("Solana signature must be 64 bytes"));
            }
            Ok(t.to_owned())
        }
        Chain::Tron => {
            let raw = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
            let bytes = hex::decode(raw).map_err(|_| invalid("Tron transaction id must be hex"))?;
            if bytes.len() != 32 {
                return Err(invalid("Tron transaction id must be 32 bytes"));
            }
            Ok(hex::encode(bytes))
        }
        _ => Err(invalid(format!("{network} carries no supported dollar token"))),
    }
}

pub fn status_query(network: &str, txid: &str) -> Result<Value> {
    let network = known(network)?;
    let txid = normalize_txid(network, txid)?;
    let id = format!("status:{network}:{txid}");
    Ok(match kind(network) {
        Chain::Solana => {
            call(&id, network, "getSignatureStatuses", json!([[txid], { "searchTransactionHistory": true }]))
        }
        Chain::Tron => json!({
            "id": id,
            "network": network,
            "path": TRON_TX_INFO,
            "body": { "value": txid }
        }),
        _ => call(&id, network, "eth_getTransactionReceipt", json!([txid])),
    })
}

pub fn status_result(network: &str, response: &Value) -> Result<Value> {
    let network = known(network)?;
    match kind(network) {
        Chain::Ethereum => {
            let res = result(response)?;
            if res.is_null() {
                return Ok(json!({ "state": "pending" }));
            }
            let status_v = res.get("status").ok_or_else(|| invalid("EVM receipt missing status"))?;
            let ok = match num::u64(status_v)? {
                0 => false,
                1 => true,
                other => return Err(invalid(format!("unexpected EVM receipt status {other}"))),
            };
            let mut out = json!({ "state": if ok { "confirmed" } else { "failed" } });
            if let Some(bn) = res.get("blockNumber").filter(|v| !v.is_null()) {
                out["block"] = num::u64(bn)?.into();
            }
            if !ok {
                out["error"] = "transaction reverted".into();
            }
            Ok(out)
        }
        Chain::Solana => {
            let res = result(response)?;
            let arr = res["value"].as_array().ok_or_else(|| invalid("Solana signature statuses must be a list"))?;
            let entry = arr.first().ok_or_else(|| invalid("Solana signature statuses list is empty"))?;
            if entry.is_null() {
                return Ok(json!({ "state": "pending" }));
            }
            let block = entry.get("slot").and_then(Value::as_u64);
            if let Some(err) = entry.get("err").filter(|e| !e.is_null()) {
                let mut out = json!({
                    "state": "failed",
                    "error": err.as_str().map(str::to_owned).unwrap_or_else(|| err.to_string()),
                });
                if let Some(b) = block {
                    out["block"] = b.into();
                }
                return Ok(out);
            }
            let state = match entry.get("confirmationStatus").and_then(Value::as_str) {
                Some("confirmed" | "finalized") => "confirmed",
                Some("processed") | None => "pending",
                Some(other) => return Err(invalid(format!("unexpected Solana confirmationStatus {other}"))),
            };
            let mut out = json!({ "state": state });
            if let Some(b) = block {
                out["block"] = b.into();
            }
            Ok(out)
        }
        Chain::Tron => {
            if let Some(e) = response.get("error").filter(|e| !e.is_null()) {
                let msg = e.get("message").and_then(Value::as_str).map_or_else(|| e.to_string(), str::to_owned);
                return Err(Error::Rejected(msg));
            }
            let obj = response.as_object().ok_or_else(|| invalid("Tron tx info response must be an object"))?;
            if !obj.contains_key("blockNumber") && !obj.contains_key("receipt") && !obj.contains_key("result") {
                return Ok(json!({ "state": "pending" }));
            }
            let block = obj.get("blockNumber").and_then(Value::as_u64);
            let receipt_res = obj.get("receipt").and_then(|r| r.get("result")).and_then(Value::as_str);
            let top_failed = obj.get("result").and_then(Value::as_str) == Some("FAILED");
            let failed = top_failed || receipt_res.is_some_and(|r| r != "SUCCESS");
            let mut out = json!({ "state": if failed { "failed" } else { "confirmed" } });
            if let Some(b) = block {
                out["block"] = b.into();
            }
            if failed {
                let msg = obj
                    .get("resMessage")
                    .and_then(Value::as_str)
                    .and_then(|h| hex::decode(h).ok())
                    .and_then(|b| String::from_utf8(b).ok())
                    .filter(|s| !s.is_empty());
                let reason = match (receipt_res, msg) {
                    (Some(r), Some(m)) => format!("{r}: {m}"),
                    (Some(r), None) => r.to_owned(),
                    (None, Some(m)) => m,
                    (None, None) => "transaction failed".into(),
                };
                out["error"] = reason.into();
            }
            Ok(out)
        }
        _ => Err(invalid(format!("{network} carries no supported dollar token"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dollars::api::plan_send_json;
    use crate::Wallet;

    const ABANDON: &str =
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const SOL_TO: &str = "AKnL4NNf3DGWZJS6cPknBuEGnVsV4A4m5tgebLHaRSZ9";
    const TRON_TO: &str = "TDkLewmd4x2WsEvaYJNSP6YvnmRrf68hK8";
    const EVM_TO: &str = "0x1111111111111111111111111111111111111111";

    fn ok(id: &str, result: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "result": result })
    }

    #[test]
    fn base64_matches_rfc4648() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(i.as_bytes()), o);
        }
    }

    #[test]
    fn holdings_roundtrip() {
        let w = Wallet::restore(ABANDON, "").unwrap();
        let owners = json!({
            "evm": w.address(Chain::Ethereum, 0, 0).unwrap(),
            "solana": w.address(Chain::Solana, 0, 0).unwrap(),
            "tron": w.address(Chain::Tron, 0, 0).unwrap(),
        });
        let qs = holdings_queries(&owners).unwrap();
        let qs = qs.as_array().unwrap();
        assert_eq!(qs.len(), registry().len() + 9);
        let base = qs.iter().find(|q| q["id"] == "bal:base:usdc").unwrap();
        assert_eq!(base["body"]["method"], "eth_call");
        assert_eq!(
            base["body"]["params"][0]["data"],
            "0x70a082310000000000000000000000009858effd232b4033e47d90003d41ec34ecaeda94"
        );
        let tron = qs.iter().find(|q| q["id"] == "bal:tron:usdt").unwrap();
        assert_eq!(tron["path"], "/jsonrpc");
        assert_eq!(tron["body"]["params"][0]["to"], "0xa614f803b6fd780986a42c78ec9c7f77e6ded13c");
        assert!(qs.iter().all(|q| q["id"] == q["body"]["id"]));
        assert!(holdings_queries(&json!({ "btc": "x" })).is_err());
        assert!(holdings_queries(&json!({ "evm": SOL_TO })).is_err());

        let spl = |amount: &str, state: &str| {
            json!({ "account": { "data": { "parsed": { "info": {
                "mint": find("solana:usdc").unwrap().contract, "state": state, "tokenAmount": { "amount": amount }
            } } } } })
        };
        let rs = json!([
            ok("bal:base:usdc", json!(format!("0x{:064x}", 2_500_000))),
            ok("bal:polygon:usdt", json!(format!("0x{:064x}", 0))),
            ok("bal:solana:usdc", json!({ "value": [spl("700000", "initialized"), spl("300000", "initialized")] })),
            ok("bal:solana:usdt", json!({ "value": [spl("5", "frozen")] })),
            ok("bal:tron:usdt", json!("0x")),
            { "jsonrpc": "2.0", "id": "bal:arbitrum:usdc", "error": { "code": -32000, "message": "boom" } },
            ok("native:base", json!("0x0")),
            ok("native:solana", json!({ "value": 5000 })),
        ]);
        let h = holdings_from(&rs).unwrap();
        assert_eq!(
            h["holdings"],
            json!([
                { "token": "base:usdc", "units": "2500000", "frozen": false },
                { "token": "solana:usdc", "units": "1000000", "frozen": false },
            ])
        );
        assert_eq!(h["gasNetworks"], json!(["solana"]));
        let failed: Vec<&str> = h["failed"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(failed, ["bal:arbitrum:usdc", "bal:solana:usdt", "bal:tron:usdt"]);
        assert_eq!(h["failed"][0]["code"], "rejected");
        assert!(holdings_from(&json!([ok("a", json!(1)), ok("a", json!(1))])).is_err());
        let frozen = holdings_from(&json!([ok("bal:solana:usdc", json!({ "value": [spl("9", "frozen")] }))])).unwrap();
        assert_eq!(frozen["holdings"][0]["frozen"], true);
    }

    #[test]
    fn prepared_legs_sign() {
        let w = Wallet::restore(ABANDON, "").unwrap();
        let owners = json!({ "evm": w.address(Chain::Ethereum, 0, 0).unwrap() });
        let held = json!([
            { "token": "base:usdc", "units": "1000000" },
            { "token": "bsc:usdt", "units": "1000000000000000000" },
            { "token": "bsc:usdc", "units": "1000000000000000000" },
            { "token": "solana:usdc", "units": "1000000" },
            { "token": "tron:usdt", "units": "1000000" },
        ]);
        let rails = json!([
            { "network": "evm", "address": EVM_TO },
            { "network": "solana", "address": SOL_TO },
            { "network": "tron", "address": TRON_TO },
        ]);
        let plan = plan_send_json(&held, &rails, "5", &json!(["bsc", "solana", "tron"])).unwrap();
        assert_eq!(plan.as_array().unwrap().len(), 5);
        let qs = prepare_queries(&plan, &owners).unwrap();
        let ids: Vec<&str> = qs.as_array().unwrap().iter().map(|q| q["id"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            [
                "blockhash:solana",
                "fees:solana",
                "block:tron",
                "nonce:bsc",
                "block:bsc",
                "tip:bsc",
                "gas:bsc:usdc",
                "native:bsc",
                "gas:bsc:usdt"
            ]
        );
        assert!(prepare_queries(&plan, &json!({})).is_err());

        let number: u64 = 62_000_000;
        let rs = json!([
            ok("blockhash:solana", json!({ "value": { "blockhash": "US517G5965aydkZ46HS38QLi7UQiSojurfbQfKCELFx" } })),
            ok(
                "fees:solana",
                json!([{ "prioritizationFee": 0 }, { "prioritizationFee": 1000 }, { "prioritizationFee": 9_000_000 }])
            ),
            ok(
                "block:tron",
                json!({ "number": format!("0x{number:x}"), "hash": format!("0x{number:016x}{}", "ab".repeat(24)) })
            ),
            ok("nonce:bsc", json!("0x7")),
            ok("block:bsc", json!({ "baseFeePerGas": "0x0" })),
            ok("tip:bsc", json!("0x3b9aca00")),
            ok("gas:bsc:usdc", json!("0xfde8")),
            ok("gas:bsc:usdt", json!("0xc350")),
        ]);
        let prepared = prepare(&plan, &owners, &rs, 1_790_000_000).unwrap();
        let legs = prepared.as_array().unwrap();
        assert_eq!(legs[0]["authorization"], json!({ "token": "base:usdc", "to": EVM_TO, "amount": "1.00" }));
        let mut nonces = vec![];
        for leg in &legs[1..] {
            let chain = Chain::from_id(leg["chain"].as_str().unwrap()).unwrap();
            assert!(w.sign_transaction(chain, &leg["tx"], 0, 0).is_ok(), "{leg}");
            if chain == Chain::Ethereum {
                nonces.push(leg["tx"]["nonce"].as_u64().unwrap());
            }
        }
        assert_eq!(nonces, [7, 8]);
        let sol = legs.iter().find(|l| l["network"] == "solana").unwrap();
        assert_eq!(
            (sol["tx"]["computeUnitPrice"].clone(), sol["maxFee"]["amount"].clone()),
            (json!(1000), json!("5080"))
        );
        let tron = legs.iter().find(|l| l["network"] == "tron").unwrap();
        assert_eq!(tron["tx"]["refBlockBytes"], format!("{:04x}", number & 0xffff));
        assert_eq!(tron["tx"]["refBlockHash"], "ab".repeat(8));
        let usdc = legs.iter().find(|l| l["token"] == "bsc:usdc").unwrap();
        assert_eq!(usdc["tx"]["gas"], 78_000);
        assert_eq!(usdc["maxFee"], json!({ "amount": "78000000000000", "unit": "wei" }));

        let mut bad = rs.clone();
        bad[2] = ok("block:tron", json!({ "number": "0x1", "hash": format!("0x{}", "00".repeat(32)) }));
        assert!(prepare(&plan, &owners, &bad, 1_790_000_000).is_err());
        let mut greedy = rs.clone();
        greedy[6] = ok("gas:bsc:usdc", json!("0x100000"));
        assert_eq!(prepare(&plan, &owners, &greedy, 1_790_000_000).unwrap_err().code(), "rejected");
        assert!(prepare(&plan, &owners, &json!(rs.as_array().unwrap()[1..]), 1_790_000_000).is_err());

        // T-5: cumulative fees across two BSC legs (78k + 60k = 138k gwei = 138_000_000_000_000 wei) exceed native balance.
        let mut low_gas = rs.as_array().unwrap().clone();
        low_gas.push(ok("native:bsc", json!("0x10")));
        let err = prepare(&plan, &owners, &Value::Array(low_gas), 1_790_000_000).unwrap_err();
        assert_eq!(err.code(), "rejected");
        assert!(err.to_string().contains("insufficient BNB on bsc for network fee"), "{err}");

        // Exact cumulative fee passes.
        let mut enough_gas = rs.as_array().unwrap().clone();
        enough_gas.push(ok("native:bsc", json!(format!("0x{:x}", 138_000_000_000_000u128))));
        assert!(prepare(&plan, &owners, &Value::Array(enough_gas), 1_790_000_000).is_ok());

        // Shortfall diagnosis surfaces needsGas when holdings are blocked on gas.
        let diag = crate::dollars::api::diagnose_send_json(
            &json!([{ "token": "tron:usdt", "units": "10000000" }]),
            &json!([{ "network": "tron", "address": TRON_TO }]),
            "5",
            &json!([]),
        )
        .unwrap();
        assert_eq!(diag["ok"], false);
        assert_eq!(diag["reason"], "needs_gas");
        assert_eq!(diag["needsGas"][0]["network"], "tron");
        assert_eq!(diag["needsGas"][0]["symbol"], "TRX");
        assert_eq!(diag["needsGas"][0]["minNative"], "40000000");
        assert_eq!(diag["needsGas"][0]["blockedUsd"]["display"], "$10.00");
    }

    #[test]
    fn broadcast_shapes() {
        assert_eq!(broadcast_query("solana", b"foo").unwrap()["body"]["params"][0], "Zm9v");
        assert_eq!(broadcast_query("base", &[1, 2]).unwrap()["body"]["params"][0], "0x0102");
        let t = broadcast_query("tron", &[0xab]).unwrap();
        assert_eq!((t["path"].as_str(), t["body"]["transaction"].as_str()), (Some("/wallet/broadcasthex"), Some("ab")));
        assert!(broadcast_query("bitcoin", &[1]).is_err());
        assert_eq!(broadcast_result("base", &ok("send:base", json!("0xabc"))).unwrap(), "0xabc");
        let e = broadcast_result("base", &json!({ "id": "x", "error": { "message": "nonce too low" } })).unwrap_err();
        assert_eq!((e.code(), e.to_string()), ("rejected", "rejected: nonce too low".into()));
        assert_eq!(broadcast_result("tron", &json!({ "result": true, "txid": "ff" })).unwrap(), "ff");
        let e =
            broadcast_result("tron", &json!({ "code": "SIGERROR", "message": hex::encode("bad sig") })).unwrap_err();
        assert_eq!(e.to_string(), "rejected: SIGERROR: bad sig");
    }

    #[test]
    fn status_fixtures_and_validation() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../testdata/status.json")).unwrap();
        assert!(cases.len() >= 9);
        for c in &cases {
            let network = c["network"].as_str().unwrap();
            let txid = c["txid"].as_str().unwrap();
            let q = status_query(network, txid).unwrap();
            assert_eq!(q["network"], network);
            assert_eq!(q["id"], format!("status:{network}:{txid}"));
            let got = status_result(network, &c["response"]).unwrap();
            assert_eq!(got, c["expect"], "case {}", c["name"]);
        }
        assert!(status_query("base", "0x1234").is_err());
        assert!(status_query("solana", "not-64-bytes").is_err());
        assert!(status_query("tron", "abcd").is_err());
        assert!(status_query("bitcoin", "00").is_err());
        assert_eq!(
            status_result("base", &json!({ "id": "x", "error": { "message": "rate limit" } })).unwrap_err().code(),
            "rejected"
        );
        assert_eq!(
            status_result("tron", &json!({ "error": { "message": "timeout" } })).unwrap_err().code(),
            "rejected"
        );
        // Transports attach the query id to Tron's empty {} pending reply.
        assert_eq!(status_result("tron", &json!({ "id": "status:tron:a1b2" })).unwrap(), json!({ "state": "pending" }));
    }
}
