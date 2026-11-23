//! Swap quoting, routing and the safety guards around them.
//!
//! This module is deliberately split from transaction *building*. It has one
//! job: decide whether a swap is safe to offer, and hand a fully-guarded
//! `SwapPlan` to the signer. Every guard here exists because the corresponding
//! mistake has lost users money in production wallets:
//!
//!  * slippage enforced on-chain (`amountOutMinimum`), not just in the UI
//!  * price impact shown separately from slippage, with a hard block on the
//!    extreme case (thin liquidity looks exactly like a bad trade)
//!  * stale quotes rejected rather than executed at a stale price
//!  * **fee integrity**: a route must never win because it pays the wallet a
//!    fee. Ranking is on net user output only. This is a hard invariant, tested
//!    below, because it is the one guard a business incentive actively pushes
//!    against.

use crate::error::{Error, Result};

/// Maximum slippage a user may set without an explicit override flow.
pub const DEFAULT_SLIPPAGE_BPS: u16 = 50; // 0.50%
pub const MAX_SLIPPAGE_BPS: u16 = 500; // 5.00% hard cap
pub const WARN_SLIPPAGE_BPS: u16 = 200; // 2.00% warnings start here

/// Price impact at or above this is blocked outright (thin/poisoned pool).
pub const MAX_PRICE_IMPACT_BPS: u16 = 1500; // 15%
pub const WARN_PRICE_IMPACT_BPS: u16 = 300; // 3%

/// A quote older than this is refused.
pub const MAX_QUOTE_AGE_SECS: u64 = 30;

/// Identifies an asset on a chain. Native assets have no contract address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// CAIP-2 chain id, e.g. "eip155:1".
    pub chain: String,
    /// "native" for the gas token, otherwise the lowercased contract address.
    pub address: String,
    pub symbol: String,
    pub decimals: u8,
}

impl Asset {
    pub fn native(chain: &str, symbol: &str, decimals: u8) -> Self {
        Asset {
            chain: chain.to_string(),
            address: "native".to_string(),
            symbol: symbol.to_string(),
            decimals,
        }
    }
    pub fn token(chain: &str, address: &str, symbol: &str, decimals: u8) -> Self {
        Asset {
            chain: chain.to_string(),
            address: address.to_lowercase(),
            symbol: symbol.to_string(),
            decimals,
        }
    }
    pub fn is_native(&self) -> bool {
        self.address == "native"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeMode {
    ExactIn,
    ExactOut,
}

/// One candidate route returned by a quoting source.
#[derive(Debug, Clone)]
pub struct Route {
    pub provider: String,
    /// Amount the user receives before slippage, in the output asset's base units.
    pub amount_out: u128,
    /// Price impact in basis points, as reported by the source.
    pub price_impact_bps: u16,
/// Estimated fees in the **output** asset's base units, so routes are
    /// comparable on a net basis (see `Route::net_out`).
    pub fee_in: u128,
    /// Fee the wallet itself would earn on this route, in input-asset base
    /// units. Recorded for accounting only; **never** used for ranking — see
    /// `rank_routes`.
    pub wallet_fee_in: u128,
    /// Opaque calldata handle the builder resolves; not interpreted here.
    pub calldata_ref: String,
}

impl Route {
    /// Net output to the user, in the **output asset's base units**.
    ///
    /// `fee_in` must therefore be expressed in output units by the quoting
    /// source. Subtracting an input-denominated fee from an output-denominated
    /// amount is meaningless, so the contract is stated here rather than left
    /// to each caller to get subtly wrong.
    pub fn net_out(&self) -> i128 {
        self.amount_out as i128 - self.fee_in as i128
    }
}

#[derive(Debug, Clone)]
pub struct QuoteRequest {
    pub from: Asset,
    pub to: Asset,
    pub mode: TradeMode,
    /// Amount in the input asset's base units (ExactIn) or output units (ExactOut).
    pub amount: u128,
}

/// A validated, ready-to-sign swap.
#[derive(Debug, Clone)]
pub struct SwapPlan {
    pub request: QuoteRequest,
    pub route: Route,
    pub slippage_bps: u16,
    /// On-chain minimum out. Must be passed to the router; the UI value alone
    /// is not sufficient protection.
    pub amount_out_minimum: u128,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    HighSlippage,
    HighPriceImpact,
    UnlimitedApproval,
    CrossChainBridgeRisk,
}

/// Compute the on-chain minimum out for a slippage tolerance.
///
/// Rounds *down* (favouring protection): `min = out * (10000 - bps) / 10000`.
pub fn amount_out_minimum(amount_out: u128, slippage_bps: u16) -> Result<u128> {
    if slippage_bps > MAX_SLIPPAGE_BPS {
        return Err(Error::Crypto(format!(
            "slippage {slippage_bps} bps exceeds hard cap {MAX_SLIPPAGE_BPS}"
        )));
    }
    let bps = slippage_bps as u128;
    Ok(amount_out.saturating_mul(10_000 - bps) / 10_000)
}

/// Price impact in basis points given quoted output and a reference (fair) output.
pub fn price_impact_bps(amount_out: u128, fair_out: u128) -> u16 {
    if fair_out == 0 {
        return u16::MAX;
    }
    if amount_out >= fair_out {
        return 0;
    }
    let loss = fair_out - amount_out;
    ((loss * 10_000) / fair_out).min(u16::MAX as u128) as u16
}

/// Rank routes for the user.
///
/// INVARIANT: ordering depends only on net output. `wallet_fee_in` is
/// explicitly excluded. A route that pays the wallet more must never outrank a
/// route that gives the user more — if that were allowed, the incentive to
/// mis-rank would be built into the code.
pub fn rank_routes(routes: &[Route]) -> Vec<&Route> {
    let mut v: Vec<&Route> = routes.iter().collect();
    v.sort_by(|a, b| {
        b.net_out()
            .cmp(&a.net_out())
            // tie-break deterministically on lower price impact, then provider name,
            // never on wallet fee
            .then_with(|| a.price_impact_bps.cmp(&b.price_impact_bps))
            .then_with(|| a.provider.cmp(&b.provider))
    });
    v
}

/// Turn a chosen route into a validated plan, or refuse.
pub fn build_plan(
    request: QuoteRequest,
    route: Route,
    slippage_bps: u16,
    quote_age_secs: u64,
    approval_unlimited: bool,
    cross_chain: bool,
) -> Result<SwapPlan> {
    if request.from.chain != request.to.chain && !cross_chain {
        return Err(Error::UnsupportedChain);
    }
    if quote_age_secs > MAX_QUOTE_AGE_SECS {
        return Err(Error::Crypto(format!(
            "quote is {quote_age_secs}s old (max {MAX_QUOTE_AGE_SECS}s); re-quote"
        )));
    }
    if slippage_bps > MAX_SLIPPAGE_BPS {
        return Err(Error::Crypto(format!(
            "slippage {slippage_bps} bps above hard cap"
        )));
    }
    if route.price_impact_bps >= MAX_PRICE_IMPACT_BPS {
        return Err(Error::Crypto(format!(
            "price impact {} bps at or above block threshold {MAX_PRICE_IMPACT_BPS}",
            route.price_impact_bps
        )));
    }

    let mut warnings = Vec::new();
    if slippage_bps >= WARN_SLIPPAGE_BPS {
        warnings.push(Warning::HighSlippage);
    }
    if route.price_impact_bps >= WARN_PRICE_IMPACT_BPS {
        warnings.push(Warning::HighPriceImpact);
    }
    if approval_unlimited {
        warnings.push(Warning::UnlimitedApproval);
    }
    if cross_chain {
        warnings.push(Warning::CrossChainBridgeRisk);
    }

    let amount_out_minimum = amount_out_minimum(route.amount_out, slippage_bps)?;

    Ok(SwapPlan {
        request,
        route,
        slippage_bps,
        amount_out_minimum,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> QuoteRequest {
        QuoteRequest {
            from: Asset::native("eip155:1", "ETH", 18),
            to: Asset::token("eip155:1", "0xA0b8...", "USDC", 6),
            mode: TradeMode::ExactIn,
            amount: 1_000_000_000_000_000_000, // 1 ETH
        }
    }

    fn route(provider: &str, out: u128, wallet_fee: u128, impact: u16) -> Route {
        Route {
            provider: provider.to_string(),
            amount_out: out,
            price_impact_bps: impact,
            fee_in: 0,
            wallet_fee_in: wallet_fee,
            calldata_ref: "0x00".into(),
        }
    }

    // --- the invariant the business would love to break ---------------------

    #[test]
    fn ranking_ignores_wallet_fee() {
        // Route A gives the user MORE but pays the wallet nothing.
        // Route B gives the user LESS but pays the wallet a lot.
        let a = route("dex-a", 2_000_000, 0, 10);
        let b = route("dex-b", 1_900_000, 5_000_000, 10);

        let candidates = vec![b.clone(), a.clone()];
        let ranked = rank_routes(&candidates);
        assert_eq!(
            ranked[0].provider, "dex-a",
            "a route paying the wallet more must never outrank a better user outcome"
        );
    }

    #[test]
    fn wallet_fee_does_not_affect_tie_break() {
        // identical user outcome, different wallet fee -> deterministic pick
        // must come from provider name, not the fee
        let a = route("aaa", 1_000, 0, 10);
        let b = route("zzz", 1_000, 9_999_999, 10);
        let candidates = vec![b, a];
        let ranked = rank_routes(&candidates);
        assert_eq!(ranked[0].provider, "aaa");
    }

    // --- slippage / min-out -------------------------------------------------

    #[test]
    fn min_out_rounds_down_and_respects_bps() {
        // 0.5% of 1_000_000 = 5_000
        assert_eq!(amount_out_minimum(1_000_000, 50).unwrap(), 995_000);
        // 999 * 9950 / 10000 = 994.005 -> integer division floors to 994,
        // which is the protective direction (never promise more than out).
        assert_eq!(amount_out_minimum(999, 50).unwrap(), 994);
    }

    #[test]
    fn min_out_rejects_above_hard_cap() {
        assert!(amount_out_minimum(1_000_000, MAX_SLIPPAGE_BPS + 1).is_err());
    }

    #[test]
    fn zero_slippage_means_exact_minimum() {
        assert_eq!(amount_out_minimum(123_456, 0).unwrap(), 123_456);
    }

    // --- price impact -------------------------------------------------------

    #[test]
    fn price_impact_math() {
        assert_eq!(price_impact_bps(970, 1000), 300); // 3%
        assert_eq!(price_impact_bps(1000, 1000), 0);
        assert_eq!(price_impact_bps(1500, 1000), 0); // better than fair -> clamp 0
    }

    #[test]
    fn extreme_impact_is_blocked_outright() {
        let r = route("bad-pool", 1_000_000, 0, MAX_PRICE_IMPACT_BPS);
        let err = build_plan(req(), r, 50, 0, false, false);
        assert!(err.is_err(), "extreme price impact must be refused");
    }

    // --- quote freshness ----------------------------------------------------

    #[test]
    fn stale_quote_is_rejected() {
        let r = route("ok", 1_000_000, 0, 10);
        let res = build_plan(req(), r, 50, MAX_QUOTE_AGE_SECS + 1, false, false);
        assert!(res.is_err(), "stale quote must not be executable");
    }

    #[test]
    fn fresh_quote_is_accepted() {
        let r = route("ok", 1_000_000, 0, 10);
        let plan = build_plan(req(), r, 50, 5, false, false).unwrap();
        assert_eq!(plan.amount_out_minimum, 995_000);
        assert!(plan.warnings.is_empty());
    }

    // --- warnings -----------------------------------------------------------

    #[test]
    fn high_slippage_and_impact_warn() {
        let r = route("ok", 1_000_000, 0, WARN_PRICE_IMPACT_BPS);
        let plan = build_plan(req(), r, WARN_SLIPPAGE_BPS, 0, true, false).unwrap();
        assert!(plan.warnings.contains(&Warning::HighSlippage));
        assert!(plan.warnings.contains(&Warning::HighPriceImpact));
        assert!(plan.warnings.contains(&Warning::UnlimitedApproval));
    }

    #[test]
    fn cross_chain_requires_flag() {
        let mut r = req();
        r.to.chain = "eip155:42161".into();
        let rt = route("bridge", 1_000_000, 0, 10);
        // without the cross_chain flag this must be refused
        assert!(build_plan(r.clone(), rt.clone(), 50, 0, false, false).is_err());
        // with it, it proceeds and warns
        let plan = build_plan(r, rt, 50, 0, false, true).unwrap();
        assert!(plan.warnings.contains(&Warning::CrossChainBridgeRisk));
    }
}
