use crate::error::{Error, Result};

pub const DEFAULT_SLIPPAGE_BPS: u16 = 50;
pub const WARN_SLIPPAGE_BPS: u16 = 200;
pub const MAX_SLIPPAGE_BPS: u16 = 500;
pub const WARN_PRICE_IMPACT_BPS: u16 = 300;
pub const MAX_PRICE_IMPACT_BPS: u16 = 1500;
pub const MAX_QUOTE_AGE_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub chain: String,
    pub address: Option<String>,
    pub symbol: String,
    pub decimals: u8,
}

impl Asset {
    pub fn native(chain: &str, symbol: &str, decimals: u8) -> Self {
        Asset { chain: chain.into(), address: None, symbol: symbol.into(), decimals }
    }

    pub fn token(chain: &str, address: &str, symbol: &str, decimals: u8) -> Self {
        Asset { chain: chain.into(), address: Some(address.to_lowercase()), symbol: symbol.into(), decimals }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeMode {
    ExactIn,
    ExactOut,
}

#[derive(Debug, Clone)]
pub struct QuoteRequest {
    pub from: Asset,
    pub to: Asset,
    pub mode: TradeMode,
    pub amount: u128,
}

#[derive(Debug, Clone)]
pub struct Route {
    pub provider: String,
    pub amount_out: u128,
    pub fee_out: u128,
    pub wallet_fee_in: u128,
    pub price_impact_bps: u16,
    pub calldata_ref: String,
}

impl Route {
    pub fn net_out(&self) -> u128 {
        self.amount_out.saturating_sub(self.fee_out)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    HighSlippage,
    HighPriceImpact,
    UnlimitedApproval,
    CrossChainBridgeRisk,
}

#[derive(Debug, Clone)]
pub struct SwapPlan {
    pub request: QuoteRequest,
    pub route: Route,
    pub slippage_bps: u16,
    pub amount_out_minimum: u128,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlanOptions {
    pub quote_age_secs: u64,
    pub unlimited_approval: bool,
    pub cross_chain: bool,
}

pub fn amount_out_minimum(amount_out: u128, slippage_bps: u16) -> Result<u128> {
    if slippage_bps > MAX_SLIPPAGE_BPS {
        return Err(reject(format!("slippage {slippage_bps} bps exceeds cap {MAX_SLIPPAGE_BPS}")));
    }
    Ok(mul_div_10k(amount_out, 10_000 - u128::from(slippage_bps)))
}

pub fn price_impact_bps(amount_out: u128, fair_out: u128) -> u16 {
    if fair_out == 0 {
        return u16::MAX;
    }
    let loss = fair_out.saturating_sub(amount_out);
    let bps = match loss.checked_mul(10_000) {
        Some(scaled) => scaled / fair_out,
        None => loss / (fair_out / 10_000),
    };
    bps.min(10_000) as u16
}

pub fn rank_routes(routes: &[Route]) -> Vec<&Route> {
    let mut v: Vec<&Route> = routes.iter().collect();
    v.sort_by(|a, b| {
        b.net_out()
            .cmp(&a.net_out())
            .then(a.price_impact_bps.cmp(&b.price_impact_bps))
            .then_with(|| a.provider.cmp(&b.provider))
    });
    v
}

pub fn build_plan(request: QuoteRequest, route: Route, slippage_bps: u16, opts: PlanOptions) -> Result<SwapPlan> {
    if request.from.chain != request.to.chain && !opts.cross_chain {
        return Err(reject("cross-chain swap without explicit bridge consent"));
    }
    if opts.quote_age_secs > MAX_QUOTE_AGE_SECS {
        return Err(reject(format!("quote is {}s old, max {MAX_QUOTE_AGE_SECS}s", opts.quote_age_secs)));
    }
    if route.price_impact_bps >= MAX_PRICE_IMPACT_BPS {
        return Err(reject(format!("price impact {} bps, block at {MAX_PRICE_IMPACT_BPS}", route.price_impact_bps)));
    }
    let amount_out_minimum = amount_out_minimum(route.net_out(), slippage_bps)?;
    let warnings = [
        (slippage_bps >= WARN_SLIPPAGE_BPS, Warning::HighSlippage),
        (route.price_impact_bps >= WARN_PRICE_IMPACT_BPS, Warning::HighPriceImpact),
        (opts.unlimited_approval, Warning::UnlimitedApproval),
        (opts.cross_chain, Warning::CrossChainBridgeRisk),
    ]
    .into_iter()
    .filter_map(|(hit, w)| hit.then_some(w))
    .collect();
    Ok(SwapPlan { request, route, slippage_bps, amount_out_minimum, warnings })
}

fn mul_div_10k(x: u128, num: u128) -> u128 {
    x / 10_000 * num + x % 10_000 * num / 10_000
}

fn reject(why: impl Into<String>) -> Error {
    Error::Rejected(why.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> QuoteRequest {
        QuoteRequest {
            from: Asset::native("eip155:1", "ETH", 18),
            to: Asset::token("eip155:1", "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48", "USDC", 6),
            mode: TradeMode::ExactIn,
            amount: 10u128.pow(18),
        }
    }

    fn route(provider: &str, out: u128, wallet_fee: u128, impact: u16) -> Route {
        Route {
            provider: provider.into(),
            amount_out: out,
            fee_out: 0,
            wallet_fee_in: wallet_fee,
            price_impact_bps: impact,
            calldata_ref: String::new(),
        }
    }

    fn opts(age: u64) -> PlanOptions {
        PlanOptions { quote_age_secs: age, ..Default::default() }
    }

    #[test]
    fn ranking_ignores_wallet_fee() {
        let rs = [route("greedy", 1_900_000, 5_000_000, 10), route("honest", 2_000_000, 0, 10)];
        assert_eq!(rank_routes(&rs)[0].provider, "honest");
        let tie = [route("zzz", 1_000, 9_999_999, 10), route("aaa", 1_000, 0, 10)];
        assert_eq!(rank_routes(&tie)[0].provider, "aaa");
    }

    #[test]
    fn ranking_is_on_net_output() {
        let mut costly = route("costly", 2_000_000, 0, 10);
        costly.fee_out = 200_000;
        let rs = [costly, route("cheap", 1_900_000, 0, 10)];
        assert_eq!(rank_routes(&rs)[0].provider, "cheap");
    }

    #[test]
    fn min_out_floors_and_never_overflows() {
        assert_eq!(amount_out_minimum(1_000_000, 50).unwrap(), 995_000);
        assert_eq!(amount_out_minimum(999, 50).unwrap(), 994);
        assert_eq!(amount_out_minimum(123_456, 0).unwrap(), 123_456);
        assert_eq!(amount_out_minimum(u128::MAX, 50).unwrap(), 338580955086333771146057734394609370397);
        assert_eq!(amount_out_minimum(u128::MAX, 500).unwrap(), 323268248574891540290205877060179800882);
        assert!(amount_out_minimum(1, MAX_SLIPPAGE_BPS + 1).is_err());
    }

    #[test]
    fn price_impact_math() {
        assert_eq!(price_impact_bps(970, 1000), 300);
        assert_eq!(price_impact_bps(1500, 1000), 0);
        assert_eq!(price_impact_bps(0, u128::MAX), 10_000);
        assert_eq!(price_impact_bps(u128::MAX / 2, u128::MAX), 5_000);
    }

    #[test]
    fn plan_guards() {
        assert!(build_plan(req(), route("x", 1_000_000, 0, MAX_PRICE_IMPACT_BPS), 50, opts(0)).is_err());
        assert!(build_plan(req(), route("x", 1_000_000, 0, 10), 50, opts(MAX_QUOTE_AGE_SECS + 1)).is_err());
        assert!(build_plan(req(), route("x", 1_000_000, 0, 10), MAX_SLIPPAGE_BPS + 1, opts(0)).is_err());
        let plan = build_plan(req(), route("x", 1_000_000, 0, 10), 50, opts(5)).unwrap();
        assert_eq!((plan.amount_out_minimum, plan.warnings.len()), (995_000, 0));
    }

    #[test]
    fn min_out_is_taken_from_net_output() {
        let mut r = route("x", 1_000_000, 0, 10);
        r.fee_out = 100_000;
        assert_eq!(build_plan(req(), r, 0, opts(0)).unwrap().amount_out_minimum, 900_000);
    }

    #[test]
    fn warnings_and_cross_chain_consent() {
        let all = PlanOptions { unlimited_approval: true, ..opts(0) };
        let plan = build_plan(req(), route("x", 1, 0, WARN_PRICE_IMPACT_BPS), WARN_SLIPPAGE_BPS, all).unwrap();
        assert_eq!(plan.warnings, [Warning::HighSlippage, Warning::HighPriceImpact, Warning::UnlimitedApproval]);
        let mut bridge = req();
        bridge.to.chain = "eip155:42161".into();
        assert!(build_plan(bridge.clone(), route("b", 1, 0, 10), 50, opts(0)).is_err());
        let plan = build_plan(bridge, route("b", 1, 0, 10), 50, PlanOptions { cross_chain: true, ..opts(0) }).unwrap();
        assert_eq!(plan.warnings, [Warning::CrossChainBridgeRisk]);
    }
}
