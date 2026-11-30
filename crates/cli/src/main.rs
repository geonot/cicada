mod transport;

use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use cicada_core::dollars::{api, rpc};
use cicada_core::validate::validate;
use cicada_core::vault::KdfParams;
use cicada_core::{Chain, Wallet};
use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use transport::Transport;
use zeroize::Zeroizing;

type Res<T> = Result<T, String>;

const DEFAULT_ENDPOINTS: [(&str, &str); 9] = [
    ("ethereum", "https://ethereum-rpc.publicnode.com"),
    ("base", "https://mainnet.base.org"),
    ("arbitrum", "https://arb1.arbitrum.io/rpc"),
    ("optimism", "https://mainnet.optimism.io"),
    ("polygon", "https://polygon-bor-rpc.publicnode.com"),
    ("avalanche", "https://api.avax.network/ext/bc/C/rpc"),
    ("bsc", "https://bsc-dataseed.bnbchain.org"),
    ("solana", "https://api.mainnet-beta.solana.com"),
    ("tron", "https://api.trongrid.io"),
];

#[derive(Parser)]
#[command(name = "cicada", version, about = "Cicada reference client: one dollar balance, send dollars to anyone")]
struct Cli {
    #[arg(long, env = "CICADA_HOME", help = "wallet directory (default ~/.cicada)")]
    home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "Create a wallet and print its recovery phrase")]
    Init {
        #[arg(long, default_value_t = 12)]
        words: usize,
    },
    #[command(about = "Restore a wallet from a recovery phrase")]
    Restore,
    #[command(about = "Show receiving addresses")]
    Address { chain: Option<String> },
    #[command(about = "Show the dollar balance")]
    Balance {
        #[arg(long, help = "show every token and native gas balance")]
        detail: bool,
    },
    #[command(about = "Create a signed cicada:pay request others can pay")]
    Request {
        #[arg(long)]
        amount: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        memo: Option<String>,
    },
    #[command(about = "Send dollars to an address or cicada:pay request")]
    Send {
        to: String,
        amount: Option<String>,
        #[arg(long, short, help = "skip confirmation")]
        yes: bool,
        #[arg(long, help = "sign but do not broadcast")]
        dry_run: bool,
        #[arg(long, help = "return after broadcast without waiting for confirmation")]
        no_wait: bool,
    },
    #[command(about = "Show the RPC endpoints and relayer in use")]
    Config,
}

fn core(e: cicada_core::Error) -> String {
    format!("[{}] {e}", e.code())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock before 1970").as_secs()
}

struct Home {
    dir: PathBuf,
}

impl Home {
    fn new(dir: Option<PathBuf>) -> Res<Self> {
        let dir = match dir {
            Some(d) => d,
            None => PathBuf::from(std::env::var("HOME").map_err(|_| "set HOME or --home")?).join(".cicada"),
        };
        Ok(Home { dir })
    }

    fn vault(&self) -> PathBuf {
        self.dir.join("vault")
    }

    fn config(&self) -> Res<Value> {
        let mut endpoints: serde_json::Map<String, Value> =
            DEFAULT_ENDPOINTS.iter().map(|(n, u)| (n.to_string(), Value::from(*u))).collect();
        let mut relayer = Value::Null;
        let path = self.dir.join("config.json");
        if path.exists() {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let user: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            if let Some(m) = user["endpoints"].as_object() {
                endpoints.extend(m.clone());
            }
            relayer = user["relayer"].clone();
        }
        Ok(json!({ "endpoints": endpoints, "relayer": relayer }))
    }

    fn save(&self, w: &Wallet, pass: &str) -> Res<()> {
        let path = self.vault();
        if path.exists() {
            return Err(format!("{} already exists; move it away first", path.display()));
        }
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let blob = w.seal(pass, KdfParams::OWASP).map_err(core)?;
        let tmp = self.dir.join("vault.tmp");
        write_private(&tmp, &blob)?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    fn open(&self) -> Res<Wallet> {
        let blob = fs::read(self.vault())
            .map_err(|_| format!("no wallet at {}; run `cicada init`", self.vault().display()))?;
        let pass = passphrase("Vault passphrase: ", false)?;
        Ok(Wallet::open(&blob, &pass).map_err(core)?.0)
    }
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> Res<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(data).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> Res<()> {
    fs::write(path, data).map_err(|e| e.to_string())
}

fn passphrase(prompt: &str, confirm: bool) -> Res<Zeroizing<String>> {
    if let Ok(p) = std::env::var("CICADA_PASSPHRASE") {
        return Ok(Zeroizing::new(p));
    }
    let p = Zeroizing::new(rpassword::prompt_password(prompt).map_err(|e| e.to_string())?);
    if confirm && *p != *Zeroizing::new(rpassword::prompt_password("Repeat: ").map_err(|e| e.to_string())?) {
        return Err("passphrases differ".into());
    }
    if confirm && p.chars().count() < 8 {
        return Err("use at least 8 characters".into());
    }
    Ok(p)
}

fn addresses(w: &Wallet) -> Res<Value> {
    let a = |c| w.address(c, 0, 0).map_err(core);
    Ok(json!({ "evm": a(Chain::Ethereum)?, "solana": a(Chain::Solana)?, "tron": a(Chain::Tron)? }))
}

fn rails_for(addrs: &Value) -> Value {
    json!([
        { "network": "evm", "address": addrs["evm"] },
        { "network": "solana", "address": addrs["solana"] },
        { "network": "tron", "address": addrs["tron"] },
    ])
}

fn holdings(t: &Transport, addrs: &Value) -> Res<Value> {
    let qs = rpc::holdings_queries(addrs).map_err(core)?;
    rpc::holdings_from(&t.run(&qs)).map_err(core)
}

fn warn_failed(h: &Value) {
    let failed = h["failed"].as_array().map_or(0, Vec::len);
    if failed > 0 {
        eprintln!("warning: {failed} balance lookups failed; the total may be low (use --detail)");
    }
}

fn recipient(to: &str, amount: Option<String>) -> Res<(Value, String, Option<String>)> {
    if to.starts_with("cicada:") {
        let req = api::read_pay_request(to, now()).map_err(core)?;
        let asked = req["amount"].as_str().map(str::to_owned);
        let amount = match (asked, amount) {
            (Some(a), Some(b)) if api::parse_usd(&a).ok() != api::parse_usd(&b).ok() => {
                return Err(format!("the request asks for {a}, not {b}"));
            }
            (Some(a), _) | (None, Some(a)) => a,
            (None, None) => return Err("the request has no amount; give one".into()),
        };
        let who = req["name"].as_str().map(str::to_owned);
        return Ok((req["rails"].clone(), amount, who));
    }
    let amount = amount.ok_or("give an amount")?;
    for (chain, network) in [(Chain::Ethereum, "evm"), (Chain::Solana, "solana"), (Chain::Tron, "tron")] {
        if let Ok(v) = validate(chain, to) {
            return Ok((json!([{ "network": network, "address": v.normalized }]), amount, None));
        }
    }
    Err(format!("{to} is not an EVM, Solana or Tron address, or a cicada:pay request"))
}

fn confirm(question: &str) -> Res<bool> {
    eprint!("{question} [y/N] ");
    std::io::stderr().flush().ok();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes"))
}

fn fee_text(network: &str, fee: &Value) -> String {
    let (amount, unit) = (fee["amount"].as_str().unwrap_or("?"), fee["unit"].as_str().unwrap_or(""));
    let evm = match network {
        "polygon" => "POL",
        "avalanche" => "AVAX",
        "bsc" => "BNB",
        _ => "ETH",
    };
    let (div, sym) = match unit {
        "wei" => (18, evm),
        "lamports" => (9, "SOL"),
        "sun" => (6, "TRX"),
        _ => (0, unit),
    };
    let padded = format!("{amount:0>width$}", width = div + 1);
    let (whole, frac) = padded.split_at(padded.len() - div);
    let frac = frac.trim_end_matches('0');
    match frac.is_empty() {
        true => format!("{whole} {sym}"),
        false => format!("{whole}.{frac} {sym}"),
    }
}

fn wait_status(t: &Transport, network: &str, txid: &str) -> Res<Value> {
    let q = rpc::status_query(network, txid).map_err(core)?;
    let deadline = now() + 90;
    loop {
        let reply = t.run(&json!([q]));
        if let Ok(st) = rpc::status_result(network, &reply[0]) {
            if st["state"].as_str() != Some("pending") {
                return Ok(st);
            }
        }
        if now() >= deadline {
            return Ok(json!({ "state": "pending" }));
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

fn format_status(network: &str, txid: &str, st: &Value) -> String {
    let state = st["state"].as_str().unwrap_or("pending");
    let block = st.get("block").and_then(Value::as_u64).map(|b| format!(" (block {b})")).unwrap_or_default();
    let err = st.get("error").and_then(Value::as_str).map(|e| format!(": {e}")).unwrap_or_default();
    format!("{network}: {txid} {state}{block}{err}")
}

fn send(w: &Wallet, cfg: &Value, to: &str, amount: Option<String>, yes: bool, dry_run: bool, no_wait: bool) -> Res<()> {
    let t = Transport::new(cfg["endpoints"].clone());
    let (rails, amount, who) = recipient(to, amount)?;
    let addrs = addresses(w)?;
    let h = holdings(&t, &addrs)?;
    warn_failed(&h);
    let plan = api::plan_send_json(&h["holdings"], &rails, &amount, &h["gasNetworks"]).map_err(core)?;
    let qs = rpc::prepare_queries(&plan, &addrs).map_err(core)?;
    let legs = rpc::prepare(&plan, &addrs, &t.run(&qs), now()).map_err(core)?;
    let legs = legs.as_array().cloned().unwrap_or_default();

    let total = api::parse_usd(&amount).map_err(core)?;
    println!("Send {} to {}", total["display"].as_str().unwrap_or(&amount), who.as_deref().unwrap_or(to));
    for leg in &legs {
        let how = match leg["gasless"].as_bool() {
            Some(true) => "gasless".to_string(),
            _ => {
                format!("network fee at most {}", fee_text(leg["network"].as_str().unwrap_or_default(), &leg["maxFee"]))
            }
        };
        println!("  ${:<12} {:<18} {how}", leg["usd"].as_str().unwrap_or("?"), leg["token"].as_str().unwrap_or("?"));
    }
    if !yes && !dry_run && !confirm("Send?")? {
        return Err("cancelled".into());
    }

    let mut submitted: Vec<(String, String)> = vec![];
    for leg in &legs {
        let network = leg["network"].as_str().unwrap_or_default();
        if leg["gasless"] == true {
            let auth = w.sign_usd_authorization_json(&leg["authorization"], now(), 0, 0).map_err(core)?;
            match cfg["relayer"].as_str() {
                Some(url) if !dry_run => {
                    let reply = t.post(url, &auth)?;
                    println!("{network}: relayed {}", reply);
                    if let Some(txid) = reply["txid"].as_str() {
                        submitted.push((network.to_owned(), txid.to_owned()));
                    }
                }
                _ => println!("{network}: signed authorization (no relayer configured; valid 10 minutes)\n{auth}"),
            }
            continue;
        }
        let chain = Chain::from_id(leg["chain"].as_str().unwrap_or_default()).ok_or("leg has no chain")?;
        let signed = w.sign_transaction(chain, &leg["tx"], 0, 0).map_err(core)?;
        if dry_run {
            println!("{network}: {} (not broadcast)\n{}", signed.id, hex::encode(&signed.raw));
            continue;
        }
        let q = rpc::broadcast_query(network, &signed.raw).map_err(core)?;
        let reply = t.run(&json!([q]));
        match rpc::broadcast_result(network, &reply[0]) {
            Ok(txid) => {
                println!("{network}: sent {txid}");
                submitted.push((network.to_owned(), txid));
            }
            Err(e) => return Err(format!("{network}: {} (earlier legs were already sent)", core(e))),
        }
    }
    if !dry_run && !no_wait {
        let mut any_failed = false;
        for (network, txid) in submitted {
            let st = wait_status(&t, &network, &txid)?;
            println!("{}", format_status(&network, &txid, &st));
            if st["state"].as_str() == Some("failed") {
                any_failed = true;
            }
        }
        if any_failed {
            return Err("one or more transactions failed on-chain".into());
        }
    }
    Ok(())
}

fn run(cli: Cli) -> Res<()> {
    let home = Home::new(cli.home)?;
    match cli.cmd {
        Cmd::Init { words } => {
            let w = Wallet::generate(words).map_err(core)?;
            let pass = passphrase("New vault passphrase: ", true)?;
            home.save(&w, &pass)?;
            eprintln!("Write these words down. They are the only way to recover this wallet:\n");
            println!("{}", w.phrase());
            eprintln!("\nSaved to {}", home.vault().display());
        }
        Cmd::Restore => {
            let phrase = Zeroizing::new(match std::io::stdin().is_terminal() {
                true => rpassword::prompt_password("Recovery phrase: ").map_err(|e| e.to_string())?,
                false => {
                    let mut line = String::new();
                    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
                    line
                }
            });
            let extra = Zeroizing::new(std::env::var("CICADA_BIP39_PASSPHRASE").unwrap_or_default());
            let w = Wallet::restore(phrase.trim(), &extra).map_err(core)?;
            let pass = passphrase("New vault passphrase: ", true)?;
            home.save(&w, &pass)?;
            eprintln!("Restored to {}", home.vault().display());
        }
        Cmd::Address { chain } => {
            let w = home.open()?;
            match chain {
                Some(c) => {
                    let c = Chain::from_id(&c).ok_or_else(|| format!("[unknown_chain] {c}"))?;
                    println!("{}", w.address(c, 0, 0).map_err(core)?);
                }
                None => {
                    let a = addresses(&w)?;
                    for (label, key) in [("EVM (all networks)", "evm"), ("Solana", "solana"), ("Tron", "tron")] {
                        println!("{label:<20} {}", a[key].as_str().unwrap_or_default());
                    }
                }
            }
        }
        Cmd::Balance { detail } => {
            let w = home.open()?;
            let t = Transport::new(home.config()?["endpoints"].clone());
            let h = holdings(&t, &addresses(&w)?)?;
            let b = api::balance_json(&h["holdings"]).map_err(core)?;
            println!("{}", b["total"]["display"].as_str().unwrap_or("?"));
            if b["frozen"]["micros"] != "0" {
                println!("{} frozen by the issuer", b["frozen"]["display"].as_str().unwrap_or("?"));
            }
            if detail {
                for r in b["rows"].as_array().into_iter().flatten() {
                    let frozen = if r["frozen"] == true { " (frozen)" } else { "" };
                    println!(
                        "  {:<18} {}{frozen}",
                        r["token"].as_str().unwrap_or(""),
                        r["usd"]["display"].as_str().unwrap_or("")
                    );
                }
                println!("gas: {}", h["native"]);
                for f in h["failed"].as_array().into_iter().flatten() {
                    println!("  failed {}: {}", f["id"].as_str().unwrap_or(""), f["message"].as_str().unwrap_or(""));
                }
            } else {
                warn_failed(&h);
            }
        }
        Cmd::Request { amount, name, memo } => {
            let w = home.open()?;
            let mut spec = json!({ "rails": rails_for(&addresses(&w)?) });
            for (k, v) in [("amount", amount), ("name", name), ("memo", memo)] {
                if let Some(v) = v {
                    spec[k] = v.into();
                }
            }
            println!("{}", w.create_pay_request(&spec, 0, 0).map_err(core)?);
        }
        Cmd::Send { to, amount, yes, dry_run, no_wait } => {
            let cfg = home.config()?;
            let w = home.open()?;
            send(&w, &cfg, &to, amount, yes, dry_run, no_wait)?;
        }
        Cmd::Config => {
            println!("{}", serde_json::to_string_pretty(&home.config()?).expect("config is JSON"));
            println!("vault: {}", home.vault().display());
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fees_render_in_whole_units() {
        assert_eq!(fee_text("bsc", &json!({ "amount": "78000000000000", "unit": "wei" })), "0.000078 BNB");
        assert_eq!(fee_text("base", &json!({ "amount": "1", "unit": "wei" })), "0.000000000000000001 ETH");
        assert_eq!(fee_text("solana", &json!({ "amount": "5080", "unit": "lamports" })), "0.00000508 SOL");
        assert_eq!(fee_text("tron", &json!({ "amount": "40000000", "unit": "sun" })), "40 TRX");
    }

    #[test]
    fn recipients_resolve_to_rails() {
        let (r, a, _) = recipient("0x1111111111111111111111111111111111111111", Some("5".into())).unwrap();
        assert_eq!((r[0]["network"].as_str(), a.as_str()), (Some("evm"), "5"));
        let (r, _, _) = recipient("TDkLewmd4x2WsEvaYJNSP6YvnmRrf68hK8", Some("1".into())).unwrap();
        assert_eq!(r[0]["network"], "tron");
        let (r, _, _) = recipient("AKnL4NNf3DGWZJS6cPknBuEGnVsV4A4m5tgebLHaRSZ9", Some("1".into())).unwrap();
        assert_eq!(r[0]["network"], "solana");
        assert!(recipient("bc1qxyz", Some("1".into())).is_err());
        assert!(recipient("0x1111111111111111111111111111111111111111", None).is_err());

        let w = Wallet::restore(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            "",
        )
        .unwrap();
        let spec = json!({ "rails": rails_for(&addresses(&w).unwrap()), "amount": "12.5", "name": "Ann" });
        let uri = w.create_pay_request(&spec, 0, 0).unwrap();
        let (r, a, who) = recipient(&uri, None).unwrap();
        assert_eq!((r.as_array().unwrap().len(), a.as_str(), who.as_deref()), (9, "12.50", Some("Ann")));
        assert!(recipient(&uri, Some("3".into())).is_err());
        assert!(recipient(&uri, Some("12.50".into())).is_ok());
    }
}
