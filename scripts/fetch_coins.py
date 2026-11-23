#!/usr/bin/env python3
"""Fetch the top N coins/tokens from CoinGecko and join them with per-chain
contract metadata from /coins/{id} + /coins/list?include_platform.

Outputs (all under data/):
  raw/markets_<page>.json   verbatim CoinGecko market pages (cached)
  raw/coins_list.json       verbatim id -> platforms map
  coins.json                list of enriched coin records
  coins.csv                 flat table for spreadsheets / SQL load
  platforms.json            platform id -> coin count + example coins
  summary.json              totals, per-chain counts, fetch metadata

CoinGecko public API is rate limited (~30 req/min on the demo tier). We sleep
between calls and honour Retry-After on 429. Raw responses are cached so that
re-runs are free and deterministic.
"""

from __future__ import annotations

import csv
import json
import os
import sys
import time
from collections import Counter, defaultdict
from datetime import datetime, timezone

import requests

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA = os.path.join(ROOT, "data")
RAW = os.path.join(DATA, "raw")
BASE = "https://api.coingecko.com/api/v3"

TOP_N = int(os.environ.get("TOP_N", "1500"))
PER_PAGE = 250
SLEEP = float(os.environ.get("CG_SLEEP", "2.5"))
TIMEOUT = 30
MAX_RETRIES = 5

SESSION = requests.Session()
SESSION.headers.update({"User-Agent": "cicada-wallet-research/0.1"})


def log(msg: str) -> None:
    print(f"[{datetime.now().strftime('%H:%M:%S')}] {msg}", flush=True)


def get_json(url: str, cache_path: str, params: dict | None = None) -> dict | list:
    """GET with retry/backoff, caching the successful body to cache_path."""
    if os.path.exists(cache_path):
        with open(cache_path, "r", encoding="utf-8") as fh:
            return json.load(fh)

    last_err = None
    for attempt in range(1, MAX_RETRIES + 1):
        try:
            resp = SESSION.get(url, params=params, timeout=TIMEOUT)
            if resp.status_code == 429:
                wait = float(resp.headers.get("Retry-After", SLEEP * attempt * 2))
                log(f"  429 rate limit, sleeping {wait:.0f}s (attempt {attempt})")
                time.sleep(wait)
                continue
            resp.raise_for_status()
            body = resp.json()
            os.makedirs(os.path.dirname(cache_path), exist_ok=True)
            with open(cache_path, "w", encoding="utf-8") as fh:
                json.dump(body, fh)
            return body
        except Exception as exc:  # noqa: BLE001 - retry anything transient
            last_err = exc
            wait = min(60.0, SLEEP * (2 ** attempt))
            log(f"  error {exc!r}; retrying in {wait:.0f}s")
            time.sleep(wait)
    raise SystemExit(f"failed to fetch {url}: {last_err}")


def fetch_markets() -> list[dict]:
    pages = (TOP_N + PER_PAGE - 1) // PER_PAGE
    out: list[dict] = []
    for page in range(1, pages + 1):
        cache = os.path.join(RAW, f"markets_p{page}.json")
        log(f"markets page {page}/{pages}")
        body = get_json(
            f"{BASE}/coins/markets",
            cache,
            params={
                "vs_currency": "usd",
                "order": "market_cap_desc",
                "per_page": PER_PAGE,
                "page": page,
                "sparkline": "false",
                "price_change_percentage": "24h,7d,30d",
            },
        )
        if isinstance(body, dict):  # error payload
            raise SystemExit(f"markets error: {body}")
        out.extend(body)
        if len(body) < PER_PAGE:
            break
        if page < pages:
            time.sleep(SLEEP)
    return out[:TOP_N]


def fetch_coin_platforms() -> dict[str, dict]:
    """id -> {platform_id: contract_address}. One 3.8 MB call instead of N."""
    log("coins/list?include_platform=true (single bulk call)")
    body = get_json(
        f"{BASE}/coins/list",
        os.path.join(RAW, "coins_list.json"),
        params={"include_platform": "true"},
    )
    return {c["id"]: c.get("platforms") or {} for c in body}


def native_chain_of(coin_id: str, platforms: dict[str, str]) -> str | None:
    """Best-effort: a coin with no platform contracts is the native asset of a
    chain whose CoinGecko id usually matches its own id (bitcoin, ethereum,
    ripple, litecoin, ...). Known aliases are fixed up in build_registry.py."""
    if platforms:
        return None
    return coin_id


def split_platforms(platforms: dict[str, str]) -> tuple[dict[str, str], str | None]:
    """CoinGecko sometimes lists a native asset as a platform with an empty
    contract string (e.g. VET -> {"vechain": ""}). That is a native-asset
    declaration, not a token deployment, and must not become a fake contract."""
    contracts = {k: v for k, v in platforms.items() if v}
    natives = [k for k, v in platforms.items() if not v]
    return contracts, (natives[0] if natives else None)


def build(markets: list[dict], platforms_by_id: dict[str, dict]) -> list[dict]:
    rows: list[dict] = []
    for index, m in enumerate(markets, start=1):
        cid = m.get("id")
        contracts, declared_native = split_platforms(platforms_by_id.get(cid, {}))
        row = {
            # `rank` is our position in the fetched list (stable, gapless);
            # cg_market_cap_rank is CoinGecko's global rank which skips values.
            "rank": index,
            "cg_market_cap_rank": m.get("market_cap_rank"),
            "id": cid,
            "symbol": (m.get("symbol") or "").upper(),
            "name": m.get("name"),
            "price_usd": m.get("current_price"),
            "market_cap_usd": m.get("market_cap"),
            "fdv_usd": m.get("fully_diluted_valuation"),
            "volume_24h_usd": m.get("total_volume"),
            "change_24h_pct": m.get("price_change_percentage_24h_in_currency"),
            "change_7d_pct": m.get("price_change_percentage_7d_in_currency"),
            "change_30d_pct": m.get("price_change_percentage_30d_in_currency"),
            "circulating_supply": m.get("circulating_supply"),
            "max_supply": m.get("max_supply"),
            "ath_usd": m.get("ath"),
            "ath_date": m.get("ath_date"),
            "image": m.get("image"),
            "native_chain_guess": declared_native or native_chain_of(cid, contracts),
            "platforms": contracts,
        }
        rows.append(row)
    return rows


def main() -> None:
    os.makedirs(RAW, exist_ok=True)
    markets = fetch_markets()
    platforms_by_id = fetch_coin_platforms()
    coins = build(markets, platforms_by_id)

    with open(os.path.join(DATA, "coins.json"), "w", encoding="utf-8") as fh:
        json.dump(coins, fh, indent=1)

    # Flat CSV: one row per (coin, chain) so tokens on many chains expand.
    with open(os.path.join(DATA, "coins.csv"), "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(
            [
                "rank", "id", "symbol", "name", "chain", "contract_address",
                "is_native", "price_usd", "market_cap_usd", "volume_24h_usd",
                "change_24h_pct", "circulating_supply", "max_supply",
            ]
        )
        for c in coins:
            if c["platforms"]:
                for chain, addr in sorted(c["platforms"].items()):
                    w.writerow(
                        [
                            c["rank"], c["id"], c["symbol"], c["name"], chain, addr,
                            False, c["price_usd"], c["market_cap_usd"],
                            c["volume_24h_usd"], c["change_24h_pct"],
                            c["circulating_supply"], c["max_supply"],
                        ]
                    )
            else:
                w.writerow(
                    [
                        c["rank"], c["id"], c["symbol"], c["name"],
                        c["native_chain_guess"] or "unknown", "", True,
                        c["price_usd"], c["market_cap_usd"], c["volume_24h_usd"],
                        c["change_24h_pct"], c["circulating_supply"], c["max_supply"],
                    ]
                )

    platform_counts: Counter = Counter()
    platform_examples: defaultdict[str, list] = defaultdict(list)
    for c in coins:
        for chain in c["platforms"]:
            platform_counts[chain] += 1
            if len(platform_examples[chain]) < 5:
                platform_examples[chain].append(f'{c["symbol"]} ({c["name"]})')

    platforms_out = {
        chain: {"coin_count": n, "examples": platform_examples[chain]}
        for chain, n in platform_counts.most_common()
    }
    with open(os.path.join(DATA, "platforms.json"), "w", encoding="utf-8") as fh:
        json.dump(platforms_out, fh, indent=1)

    native_chains = Counter(c["native_chain_guess"] for c in coins if not c["platforms"])
    summary = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "source": "coingecko:/coins/markets + /coins/list?include_platform",
        "top_n_requested": TOP_N,
        "coins_fetched": len(coins),
        "coins_with_contracts": sum(1 for c in coins if c["platforms"]),
        "coins_native_only": sum(1 for c in coins if not c["platforms"]),
        "distinct_contract_platforms": len(platform_counts),
        "distinct_native_chain_guesses": len(native_chains),
        "top_platforms": dict(platform_counts.most_common(30)),
        "native_chains": dict(native_chains.most_common()),
    }
    with open(os.path.join(DATA, "summary.json"), "w", encoding="utf-8") as fh:
        json.dump(summary, fh, indent=1)

    log(
        f"done: {len(coins)} coins, {summary['coins_with_contracts']} tokenized, "
        f"{len(platform_counts)} contract platforms"
    )


if __name__ == "__main__":
    sys.exit(main())
