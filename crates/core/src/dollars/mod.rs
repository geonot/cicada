pub mod api;
pub mod gasless;
pub mod plan;
pub mod request;
pub mod rpc;

use std::sync::OnceLock;

use serde_json::Value;

use crate::error::{invalid, Result};
use crate::Chain;

const MICROS: u128 = 1_000_000;
const MAX_MICROS: u128 = 1_000_000_000_000 * MICROS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Usd(u128);

impl Usd {
    pub const ZERO: Usd = Usd(0);

    pub fn from_micros(m: u128) -> Result<Self> {
        match m <= MAX_MICROS {
            true => Ok(Usd(m)),
            false => Err(invalid("amount exceeds one trillion dollars")),
        }
    }

    pub fn micros(self) -> u128 {
        self.0
    }

    pub fn parse(input: &str) -> Result<Self> {
        let bad = || invalid(format!("not a dollar amount: {input:?}"));
        let s = input.strip_prefix('$').unwrap_or(input);
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        if int.is_empty() || frac.len() > 6 || !frac.bytes().all(|b| b.is_ascii_digit()) || s.ends_with('.') {
            return Err(bad());
        }
        let digits: String = match int.contains(',') {
            true => {
                let groups: Vec<&str> = int.split(',').collect();
                let first_ok = (1..=3).contains(&groups[0].len());
                if !first_ok || groups[1..].iter().any(|g| g.len() != 3) {
                    return Err(bad());
                }
                groups.concat()
            }
            false => int.to_string(),
        };
        if !digits.bytes().all(|b| b.is_ascii_digit())
            || digits.len() > 13
            || (digits.len() > 1 && digits.starts_with('0'))
        {
            return Err(bad());
        }
        let whole: u128 = digits.parse().map_err(|_| bad())?;
        let frac_micros: u128 = format!("{frac:0<6}").parse().map_err(|_| bad())?;
        Usd::from_micros(whole * MICROS + frac_micros)
    }

    pub fn exact(self) -> String {
        let (whole, frac) = (self.0 / MICROS, self.0 % MICROS);
        let frac = format!("{frac:06}");
        let frac = frac.trim_end_matches('0');
        let frac = if frac.len() < 2 { format!("{frac:0<2}") } else { frac.to_string() };
        format!("{whole}.{frac}")
    }

    pub fn display(self) -> String {
        let cents = self.0 / 10_000;
        let whole = (cents / 100).to_string();
        let grouped: Vec<String> =
            whole.as_bytes().rchunks(3).rev().map(|c| String::from_utf8(c.to_vec()).unwrap()).collect();
        format!("${}.{:02}", grouped.join(","), cents % 100)
    }

    pub fn checked_add(self, o: Usd) -> Result<Usd> {
        Usd::from_micros(self.0 + o.0)
    }

    pub fn checked_sub(self, o: Usd) -> Option<Usd> {
        self.0.checked_sub(o.0).map(Usd)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Domain {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofLayout {
    pub balance_slot: u64,
    pub implementation: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stablecoin {
    pub network: String,
    pub chain_id: Option<u64>,
    pub symbol: String,
    pub contract: String,
    pub decimals: u8,
    pub token_program: Option<String>,
    pub eip3009: Option<Domain>,
    pub proof: Option<ProofLayout>,
}

impl Stablecoin {
    pub fn chain(&self) -> Chain {
        match self.network.as_str() {
            "solana" => Chain::Solana,
            "tron" => Chain::Tron,
            _ => Chain::Ethereum,
        }
    }

    pub fn id(&self) -> String {
        format!("{}:{}", self.network, self.symbol.to_ascii_lowercase())
    }

    pub fn to_usd(&self, units: u128) -> Result<Usd> {
        let d = u32::from(self.decimals);
        let micros = match d {
            0..=6 => units.checked_mul(10u128.pow(6 - d)).ok_or_else(|| invalid("token amount overflows"))?,
            _ => units / 10u128.pow(d - 6),
        };
        Usd::from_micros(micros)
    }

    pub fn to_units(&self, usd: Usd) -> Result<u128> {
        let d = u32::from(self.decimals);
        match d {
            6.. => Ok(usd.0 * 10u128.pow(d - 6)),
            _ => match usd.0 % 10u128.pow(6 - d) {
                0 => Ok(usd.0 / 10u128.pow(6 - d)),
                _ => Err(invalid(format!("{} has only {d} decimals", self.symbol))),
            },
        }
    }
}

fn load() -> Vec<Stablecoin> {
    let raw: Value = serde_json::from_str(include_str!("../../../../data/stablecoins.json")).expect("registry is JSON");
    raw.as_array()
        .expect("registry is a list")
        .iter()
        .map(|e| {
            let s = |k: &str| e[k].as_str().map(str::to_owned);
            Stablecoin {
                network: s("network").expect("network"),
                chain_id: e["chainId"].as_u64(),
                symbol: s("symbol").expect("symbol"),
                contract: s("contract").expect("contract"),
                decimals: e["decimals"].as_u64().and_then(|d| u8::try_from(d).ok()).expect("decimals"),
                token_program: s("tokenProgram"),
                eip3009: e["domain"].as_object().map(|d| Domain {
                    name: d["name"].as_str().expect("domain name").into(),
                    version: d["version"].as_str().expect("domain version").into(),
                }),
                proof: e["proof"].as_object().map(|p| ProofLayout {
                    balance_slot: p["balanceSlot"].as_u64().expect("balance slot"),
                    implementation: p["implementation"].as_str().expect("implementation").into(),
                }),
            }
        })
        .collect()
}

pub fn registry() -> &'static [Stablecoin] {
    static R: OnceLock<Vec<Stablecoin>> = OnceLock::new();
    R.get_or_init(load)
}

pub fn find(id: &str) -> Result<&'static Stablecoin> {
    let id = id.to_ascii_lowercase();
    registry().iter().find(|s| s.id() == id).ok_or_else(|| invalid(format!("{id} is not a supported dollar token")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        for (s, micros) in [
            ("0", 0),
            ("$0.01", 10_000),
            ("12.5", 12_500_000),
            ("$1,234.56", 1_234_560_000),
            ("1234.567891", 1_234_567_891),
            ("999,999,999,999.999999", 999_999_999_999_999_999),
            ("1000000000000", MAX_MICROS),
        ] {
            assert_eq!(Usd::parse(s).unwrap().micros(), micros, "{s}");
        }
        for bad in [
            "",
            "$",
            ".5",
            "5.",
            "1.2345678",
            "-1",
            "01",
            "1,23",
            "12,345,67",
            "1,2345",
            "$$1",
            "1e3",
            " 1",
            "1 ",
            "1000000000000.01",
            "١",
            ",123",
        ] {
            assert!(Usd::parse(bad).is_err(), "{bad:?}");
        }
        let u = Usd::parse("1234567.891").unwrap();
        assert_eq!((u.display(), u.exact()), ("$1,234,567.89".into(), "1234567.891".into()));
        assert_eq!(Usd::parse("0.009999").unwrap().display(), "$0.00");
        assert_eq!(Usd::parse("5").unwrap().exact(), "5.00");
        assert_eq!(Usd::parse("999").unwrap().display(), "$999.00");
    }

    #[test]
    fn token_conversion_never_overstates() {
        let bsc = find("bsc:usdc").unwrap();
        assert_eq!(bsc.decimals, 18);
        assert_eq!(bsc.to_usd(1_999_999_999_999_999).unwrap(), Usd::parse("0.001999").unwrap());
        assert_eq!(bsc.to_units(Usd::parse("1.5").unwrap()).unwrap(), 1_500_000_000_000_000_000);
        let base = find("base:usdc").unwrap();
        assert_eq!(base.to_usd(2_500_000).unwrap(), Usd::parse("2.50").unwrap());
        assert_eq!(base.to_units(Usd::parse("2.5").unwrap()).unwrap(), 2_500_000);
        let two = Stablecoin { decimals: 2, ..base.clone() };
        assert!(two.to_units(Usd::parse("0.001").unwrap()).is_err());
        assert_eq!(two.to_units(Usd::parse("0.01").unwrap()).unwrap(), 1);
        assert!(base.to_usd(u128::MAX).is_err());
    }

    #[test]
    fn registry_is_consistent() {
        let r = registry();
        assert_eq!(r.len(), 16);
        for s in r {
            assert!(crate::validate::validate(s.chain(), &s.contract).is_ok(), "{}", s.id());
            assert_eq!(s.chain_id.is_some(), s.chain() == Chain::Ethereum, "{}", s.id());
            assert!(s.eip3009.is_none() || s.chain() == Chain::Ethereum);
        }
        let ids: std::collections::BTreeSet<String> = r.iter().map(Stablecoin::id).collect();
        assert_eq!(ids.len(), r.len());
        assert_eq!(find("BASE:USDC").unwrap().eip3009.as_ref().unwrap().version, "2");
        assert_eq!(find("ethereum:pyusd").unwrap().eip3009.as_ref().unwrap().version, "1");
        assert!(find("ethereum:usdt").unwrap().eip3009.is_none());
        assert_eq!(find("solana:pyusd").unwrap().token_program.as_deref(), Some("token-2022"));
        assert!(find("ethereum:dai").is_err());
    }
}
