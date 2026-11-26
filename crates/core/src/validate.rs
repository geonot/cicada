use crate::address::{
    self, decode_cashaddr, decode_stellar, decode_tron, decode_x_address, decode_xrp, eip55, parse_ethereum,
};
use crate::error::{Error, Result};
use crate::signing::{aptos, near, sui, ton, utxo};
use crate::Chain;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validated {
    pub normalized: String,
    pub kind: &'static str,
    pub tag: Option<u32>,
}

fn ok(normalized: impl Into<String>, kind: &'static str) -> Result<Validated> {
    Ok(Validated { normalized: normalized.into(), kind, tag: None })
}

fn bad(chain: Chain, s: &str) -> Error {
    Error::InvalidAddress(format!("not a {} address: {s}", chain.id()))
}

pub fn validate(chain: Chain, input: &str) -> Result<Validated> {
    let s = input.trim();
    if s.is_empty() || s.len() > 128 || s != input {
        return Err(bad(chain, input));
    }
    match chain {
        Chain::Bitcoin | Chain::Litecoin | Chain::Dogecoin | Chain::BitcoinCash => utxo_address(chain, s),
        Chain::Ethereum => {
            let a = parse_ethereum(s)?;
            ok(eip55(&a), if a == [0; 20] { "zero" } else { "account" })
        }
        Chain::Tron => decode_tron(s).and_then(|_| ok(s, "account")),
        Chain::Xrp => match s.starts_with('X') || s.starts_with('T') {
            true => {
                let (account, tag) = decode_x_address(s)?;
                Ok(Validated { normalized: address::xrp_classic(&account), kind: "x-address", tag })
            }
            false => decode_xrp(s).and_then(|_| ok(s, "classic")),
        },
        Chain::Solana => match bs58::decode(s).into_vec().map(|b| b.len()) {
            Ok(32) => ok(s, "account"),
            _ => Err(bad(chain, s)),
        },
        Chain::Stellar => decode_stellar(s).and_then(|_| ok(s, "account")),
        Chain::Sui => sui::address(s).map(|a| Validated {
            normalized: format!("0x{}", hex::encode(a)),
            kind: "account",
            tag: None,
        }),
        Chain::Aptos => aptos::address(s).and_then(|a| ok(format!("0x{}", hex::encode(a)), "account")),
        Chain::Near => {
            let id = near::account_id(s)?;
            let implicit = id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
            let evm = id.len() == 42 && id.starts_with("0x");
            let kind = match (implicit, evm, id.contains('.')) {
                (true, _, _) => "implicit",
                (_, true, _) => "eth-implicit",
                (_, _, true) => "named",
                _ => "top-level",
            };
            ok(id, kind)
        }
        Chain::Ton => {
            let ((wc, hash), bounceable) = ton::parse_address(s)?;
            ok(format!("{wc}:{}", hex::encode(hash)), if bounceable { "bounceable" } else { "non-bounceable" })
        }
    }
    .map_err(|e| match e {
        Error::InvalidAddress(_) => e,
        _ => bad(chain, s),
    })
}

fn utxo_address(chain: Chain, s: &str) -> Result<Validated> {
    let script = utxo::output_script(chain, s)?;
    let kind = match script.as_slice() {
        [0x76, 0xa9, 0x14, .., 0x88, 0xac] => "p2pkh",
        [0xa9, 0x14, .., 0x87] => "p2sh",
        [0xaa, 0x20, .., 0x87] => "p2sh32",
        [0x00, 0x14, ..] => "p2wpkh",
        [0x00, 0x20, ..] => "p2wsh",
        [0x51, 0x20, ..] => "p2tr",
        _ => return Err(bad(chain, s)),
    };
    let normalized = match chain {
        Chain::BitcoinCash => {
            let (t, h) = decode_cashaddr(s, "bitcoincash")?;
            address::cashaddr("bitcoincash", t, &h)?
        }
        _ if kind.starts_with("p2w") || kind == "p2tr" => s.to_ascii_lowercase(),
        _ => s.to_string(),
    };
    ok(normalized, kind)
}
