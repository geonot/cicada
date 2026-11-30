use serde_json::{json, Value};

use super::{find, registry, Stablecoin, Usd};
use crate::error::{invalid, Result};
use crate::validate::validate;
use crate::Chain;

const TOKEN_2022: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
const COST_RANK: [&str; 9] =
    ["base", "arbitrum", "optimism", "polygon", "solana", "avalanche", "tron", "bsc", "ethereum"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holding {
    pub coin: &'static Stablecoin,
    pub units: u128,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rail {
    pub network: String,
    pub address: String,
    pub tokens: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    pub coin: &'static Stablecoin,
    pub units: u128,
    pub usd: Usd,
    pub to: String,
    pub gasless: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GasNeed {
    pub network: &'static str,
    pub min_native: u128,
    pub unit: &'static str,
    pub symbol: &'static str,
    pub blocked_usd: Usd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
    pub reason: &'static str,
    pub message: String,
    pub available: Usd,
    pub total: Usd,
    pub shortfall: Usd,
    pub needs_gas: Vec<GasNeed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanOutcome {
    Ready(Vec<Leg>),
    Shortfall(Shortfall),
}

pub fn min_native_gas(network: &str) -> Option<(&'static str, u128, &'static str, &'static str)> {
    Some(match network {
        "ethereum" => ("ethereum", 2_000_000_000_000_000, "wei", "ETH"),
        "base" => ("base", 100_000_000_000_000, "wei", "ETH"),
        "arbitrum" => ("arbitrum", 200_000_000_000_000, "wei", "ETH"),
        "optimism" => ("optimism", 100_000_000_000_000, "wei", "ETH"),
        "polygon" => ("polygon", 50_000_000_000_000_000, "wei", "POL"),
        "avalanche" => ("avalanche", 10_000_000_000_000_000, "wei", "AVAX"),
        "bsc" => ("bsc", 500_000_000_000_000, "wei", "BNB"),
        "solana" => ("solana", 2_500_000, "lamports", "SOL"),
        "tron" => ("tron", 40_000_000, "sun", "TRX"),
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    pub total: Usd,
    pub frozen: Usd,
    pub rows: Vec<(&'static Stablecoin, Usd, bool)>,
}

pub fn holdings(v: &Value) -> Result<Vec<Holding>> {
    let list = v.as_array().ok_or_else(|| invalid("holdings must be a list of {token, units}"))?;
    let mut out: Vec<Holding> = vec![];
    for h in list {
        let obj = h.as_object().ok_or_else(|| invalid("holding must be an object"))?;
        if let Some(k) = obj.keys().find(|k| !matches!(k.as_str(), "token" | "units" | "frozen")) {
            return Err(invalid(format!("unexpected holding field {k}")));
        }
        let coin = find(h["token"].as_str().ok_or_else(|| invalid("holding token must be a string"))?)?;
        let units = crate::num::u128(&h["units"])?;
        let frozen = match h.get("frozen").filter(|f| !f.is_null()) {
            None => false,
            Some(f) => f.as_bool().ok_or_else(|| invalid("frozen must be a boolean"))?,
        };
        if out.iter().any(|o| o.coin == coin) {
            return Err(invalid(format!("{} listed twice", coin.id())));
        }
        out.push(Holding { coin, units, frozen });
    }
    Ok(out)
}

pub fn rails(v: &Value) -> Result<Vec<Rail>> {
    let list = v.as_array().ok_or_else(|| invalid("rails must be a list of {network, address}"))?;
    let mut out: Vec<Rail> = vec![];
    for r in list {
        let obj = r.as_object().ok_or_else(|| invalid("rail must be an object"))?;
        if let Some(k) = obj.keys().find(|k| !matches!(k.as_str(), "network" | "address" | "tokens")) {
            return Err(invalid(format!("unexpected rail field {k}")));
        }
        let network =
            r["network"].as_str().ok_or_else(|| invalid("rail network must be a string"))?.to_ascii_lowercase();
        if network == "evm" {
            if r.get("tokens").is_some_and(|t| !t.is_null()) {
                return Err(invalid(
                    "an evm rail covers every EVM network; list networks separately to restrict tokens",
                ));
            }
            let raw = r["address"].as_str().ok_or_else(|| invalid("rail address must be a string"))?;
            let address = validate(Chain::Ethereum, raw)?;
            if address.kind == "zero" {
                return Err(invalid("rail address is the zero address"));
            }
            for coin in registry().iter().filter(|c| c.chain() == Chain::Ethereum) {
                if !out.iter().any(|o| o.network == coin.network) {
                    out.push(Rail { network: coin.network.clone(), address: address.normalized.clone(), tokens: None });
                }
            }
            continue;
        }
        let coin = registry()
            .iter()
            .find(|c| c.network == network)
            .ok_or_else(|| invalid(format!("{network} carries no supported dollar token")))?;
        let address =
            validate(coin.chain(), r["address"].as_str().ok_or_else(|| invalid("rail address must be a string"))?)?;
        if address.kind == "zero" {
            return Err(invalid("rail address is the zero address"));
        }
        let tokens = match r.get("tokens").filter(|t| !t.is_null()) {
            None => None,
            Some(t) => Some(
                t.as_array()
                    .ok_or_else(|| invalid("rail tokens must be a list"))?
                    .iter()
                    .map(|s| {
                        let sym =
                            s.as_str().ok_or_else(|| invalid("rail token must be a string"))?.to_ascii_uppercase();
                        find(&format!("{network}:{sym}"))?;
                        Ok(sym)
                    })
                    .collect::<Result<Vec<_>>>()?,
            ),
        };
        if out.iter().any(|o| o.network == network) {
            return Err(invalid(format!("two rails for {network}")));
        }
        out.push(Rail { network, address: address.normalized, tokens });
    }
    Ok(out)
}

pub fn balance(holdings: &[Holding]) -> Result<Balance> {
    let mut rows = vec![];
    let (mut total, mut frozen) = (Usd::ZERO, Usd::ZERO);
    for h in holdings {
        let usd = h.coin.to_usd(h.units)?;
        match h.frozen {
            true => frozen = frozen.checked_add(usd)?,
            false => total = total.checked_add(usd)?,
        }
        rows.push((h.coin, usd, h.frozen));
    }
    rows.sort_by(|a, b| a.2.cmp(&b.2).then(b.1.cmp(&a.1)).then_with(|| a.0.id().cmp(&b.0.id())));
    Ok(Balance { total, frozen, rows })
}

fn rank(network: &str) -> usize {
    COST_RANK.iter().position(|n| *n == network).unwrap_or(COST_RANK.len())
}

pub fn diagnose_send(
    holdings: &[Holding],
    rails: &[Rail],
    amount: Usd,
    gas_networks: &[String],
) -> Result<PlanOutcome> {
    if amount == Usd::ZERO {
        return Err(invalid("amount must be positive"));
    }
    if rails.is_empty() {
        return Err(invalid("the recipient has no payment rails"));
    }
    let mut usable: Vec<(&Holding, &Rail, Usd, bool)> = vec![];
    let mut gas_blocked: Vec<(&str, Usd)> = vec![];
    for h in holdings.iter().filter(|h| !h.frozen) {
        let Some(rail) = rails.iter().find(|r| r.network == h.coin.network) else { continue };
        if rail.tokens.as_ref().is_some_and(|t| !t.contains(&h.coin.symbol.to_ascii_uppercase())) {
            continue;
        }
        let usd = h.coin.to_usd(h.units)?;
        if usd == Usd::ZERO {
            continue;
        }
        let gasless = h.coin.eip3009.is_some();
        if !gasless && !gas_networks.iter().any(|g| g.eq_ignore_ascii_case(&h.coin.network)) {
            if let Some((_, sum)) = gas_blocked.iter_mut().find(|(n, _)| *n == h.coin.network) {
                *sum = sum.checked_add(usd)?;
            } else {
                gas_blocked.push((&h.coin.network, usd));
            }
            continue;
        }
        usable.push((h, rail, usd, gasless));
    }
    usable.sort_by(|a, b| {
        (!a.3, rank(&a.0.coin.network), std::cmp::Reverse(a.2), a.0.coin.id()).cmp(&(
            !b.3,
            rank(&b.0.coin.network),
            std::cmp::Reverse(b.2),
            b.0.coin.id(),
        ))
    });
    let leg = |h: &Holding, rail: &Rail, usd: Usd, gasless: bool| -> Result<Leg> {
        Ok(Leg { coin: h.coin, units: h.coin.to_units(usd)?, usd, to: rail.address.clone(), gasless })
    };
    if let Some((h, r, _, g)) = usable.iter().find(|u| u.2 >= amount) {
        return Ok(PlanOutcome::Ready(vec![leg(h, r, amount, *g)?]));
    }
    let available = usable.iter().try_fold(Usd::ZERO, |t, u| t.checked_add(u.2))?;
    let unfrozen: Vec<Holding> = holdings.iter().filter(|h| !h.frozen).cloned().collect();
    if available < amount {
        let total = balance(&unfrozen)?.total;
        let shortfall = amount.checked_sub(available).unwrap_or(Usd::ZERO);
        gas_blocked.sort_by_key(|(n, _)| rank(n));
        let mut needs_gas = vec![];
        let mut blocked_total = Usd::ZERO;
        for (net, blocked_usd) in gas_blocked {
            blocked_total = blocked_total.checked_add(blocked_usd)?;
            if let Some((network, min_native, unit, symbol)) = min_native_gas(net) {
                needs_gas.push(GasNeed { network, min_native, unit, symbol, blocked_usd });
            }
        }
        let reason = if total < amount {
            "insufficient_funds"
        } else if available.checked_add(blocked_total).unwrap_or(available) >= amount && !needs_gas.is_empty() {
            "needs_gas"
        } else {
            "no_shared_rail"
        };
        let message = match total >= amount {
            true => {
                let mut msg = format!(
                    "{} of your {} cannot reach this recipient directly (no shared network or no gas); short by {}",
                    total.checked_sub(available).unwrap_or(Usd::ZERO).display(),
                    total.display(),
                    shortfall.display()
                );
                if !needs_gas.is_empty() {
                    let nets: Vec<&str> = needs_gas.iter().map(|g| g.network).collect();
                    msg.push_str(&format!(" (needs gas on {})", nets.join(", ")));
                }
                msg
            }
            false => {
                format!("insufficient funds: short by {}", amount.checked_sub(total).unwrap_or(Usd::ZERO).display())
            }
        };
        return Ok(PlanOutcome::Shortfall(Shortfall { reason, message, available, total, shortfall, needs_gas }));
    }
    let mut left = amount;
    let mut out = vec![];
    for (h, r, usd, g) in usable {
        if left == Usd::ZERO {
            break;
        }
        let take = usd.min(left);
        out.push(leg(h, r, take, g)?);
        left = left.checked_sub(take).expect("take <= left");
    }
    Ok(PlanOutcome::Ready(out))
}

pub fn plan_send(holdings: &[Holding], rails: &[Rail], amount: Usd, gas_networks: &[String]) -> Result<Vec<Leg>> {
    match diagnose_send(holdings, rails, amount, gas_networks)? {
        PlanOutcome::Ready(legs) => Ok(legs),
        PlanOutcome::Shortfall(s) => Err(invalid(s.message)),
    }
}

impl Leg {
    pub fn request(&self) -> Value {
        let c = self.coin;
        let units = self.units.to_string();
        let body = match (c.network.as_str(), self.gasless) {
            (_, true) => json!({ "method": "eip3009", "token": c.id(), "to": self.to, "amount": self.usd.exact() }),
            ("solana", _) => {
                let mut tx = json!({ "to": self.to, "mint": c.contract, "amount": units, "decimals": c.decimals, "createAccount": true });
                if c.token_program.as_deref() == Some("token-2022") {
                    tx["tokenProgram"] = TOKEN_2022.into();
                }
                json!({ "method": "transfer", "chain": "sol", "tx": tx })
            }
            ("tron", _) => {
                json!({ "method": "transfer", "chain": "trx", "tx": { "to": self.to, "token": c.contract, "amount": units } })
            }
            _ => json!({
                "method": "transfer",
                "chain": "eth",
                "tx": {
                    "chainId": c.chain_id,
                    "token": { "standard": "erc20", "contract": c.contract, "to": self.to, "amount": units }
                }
            }),
        };
        let mut out =
            json!({ "token": c.id(), "network": c.network, "usd": self.usd.exact(), "gasless": self.gasless });
        out.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
        out
    }
}
