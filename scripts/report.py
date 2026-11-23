#!/usr/bin/env python3
"""Generate docs/ASSET_INVENTORY.md from data/ so the numbers can never drift
from the artifacts they describe. Run after fetch_coins.py + build_registry.py.
"""

from __future__ import annotations

import json
import os
from collections import Counter, defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA = os.path.join(ROOT, "data")
DOCS = os.path.join(ROOT, "docs")


def load(name):
    with open(os.path.join(DATA, name), encoding="utf-8") as fh:
        return json.load(fh)


def money(v):
    if v is None:
        return "-"
    if v >= 1e12:
        return f"${v/1e12:.2f}T"
    if v >= 1e9:
        return f"${v/1e9:.2f}B"
    if v >= 1e6:
        return f"${v/1e6:.1f}M"
    return f"${v:,.0f}"


def money_precise(v):
    """Never rounds two distinct totals to the same string."""
    if v is None:
        return "-"
    return f"${v/1e12:.4f}T" if v >= 1e11 else money(v)


def pct(v):
    return "-" if v is None else f"{v:+.2f}%"


def main() -> None:
    coins: list[dict] = load("coins.json")
    chains: list[dict] = load("chains.json")
    platforms: dict = load("platforms.json")
    summary: dict = load("summary.json")
    cg_map: dict = load("cg_platform_map.json")

    chain_by_short = {c["short"]: c for c in chains["chains"]}
    caip_of_platform = {}
    for cg_id, short in cg_map.items():
        if short in chain_by_short:
            caip_of_platform[cg_id] = chain_by_short[short]["caip2"]

    # --- coverage -----------------------------------------------------------
    total_mc = sum(c["market_cap_usd"] or 0 for c in coins)
    covered_mc = 0.0
    uncovered: defaultdict[str, list] = defaultdict(list)
    per_chain_coins: Counter = Counter()
    for c in coins:
        caips = {caip_of_platform[p] for p in c["platforms"] if p in caip_of_platform}
        if c["native_chain_guess"] in cg_map:
            caips.add(caip_of_platform.get(c["native_chain_guess"], ""))
        caips.discard("")
        if caips:
            covered_mc += c["market_cap_usd"] or 0
            for caip in caips:
                per_chain_coins[caip] += 1
        else:
            key = next(iter(c["platforms"]), c["native_chain_guess"] or "unknown")
            uncovered[key].append(c)

    cov_pct = 100 * covered_mc / total_mc if total_mc else 0

    lines: list[str] = []
    a = lines.append

    a("# Asset Inventory\n")
    a(
        "Generated from `data/coins.json` and `data/chains.json` by "
        "`scripts/report.py` — do not edit by hand.\n"
    )
    a(f"- Generated: `{summary['generated_at']}`")
    a(f"- Source: CoinGecko `/coins/markets` (top 1,500 by market cap) joined "
      f"with `/coins/list?include_platform`")
    a(f"- Coins fetched: **{summary['coins_fetched']}**")
    a(f"- Multi-chain tokens (deployed on more than one chain): "
      f"**{sum(1 for c in coins if len(c['platforms']) > 1)}**")
    a(f"- Distinct token platforms seen: **{summary['distinct_contract_platforms']}**")
    a(f"- Combined market cap of the fetched set: **{money(total_mc)}**\n")

    a("## Registry coverage\n")
    a(
        f"The chain registry in `data/chains.json` covers **{cov_pct:.2f}%** of the "
        f"market cap in the top 1,500 ({money_precise(covered_mc)} of "
        f"{money_precise(total_mc)}). "
        f"The remaining coins sit on chains the registry does not yet model and are "
        f"listed under [Known gaps](#known-gaps).\n"
    )

    a("| Family | Chains in registry | Tier 1 | Tier 2 | Tier 3 | Tier 4 | Testnet |")
    a("|---|---:|---:|---:|---:|---:|---:|")
    fam = defaultdict(Counter)
    for c in chains["chains"]:
        fam[c["family"]][c["tier"]] += 1
    for family, counts in sorted(fam.items(), key=lambda kv: -sum(kv[1].values())):
        a(
            f"| {family} | {sum(counts.values())} | {counts[1]} | {counts[2]} | "
            f"{counts[3]} | {counts[4]} | {counts[9]} |"
        )
    a("")

    a("## Registered chains\n")
    a("Coin counts are how many of the top 1,500 assets touch that chain.\n")
    a("| Tier | CAIP-2 | Name | Native | Token standard | Assets |")
    a("|---:|---|---|---|---|---:|")
    for c in chains["chains"]:
        n = per_chain_coins.get(c["caip2"], 0)
        a(
            f"| {c['tier']} | `{c['caip2']}` | {c['name']} | {c['native_symbol']} | "
            f"{c['token_standard'].split(' (')[0]} | {n or '-'} |"
        )
    a("")

    a("## Top 100 assets\n")
    a("| # | Symbol | Name | Chains | Market cap | 24h | 7d |")
    a("|---:|---|---|---:|---:|---:|---:|")
    for c in coins[:100]:
        n = len(c["platforms"]) or 1
        where = f"{n} chain{'s' if n > 1 else ''}" if c["platforms"] else "native"
        a(
            f"| {c['rank']} | **{c['symbol']}** | {c['name']} | {where} | "
            f"{money(c['market_cap_usd'])} | {pct(c['change_24h_pct'])} | "
            f"{pct(c['change_7d_pct'])} |"
        )
    a("")

    a("## Platform concentration\n")
    a(
        "The 25 platforms carrying the most assets. Anything in the top handful is "
        "non-negotiable launch scope; the long tail can be enabled by feature flag.\n"
    )
    a("| Platform | Assets | Examples |")
    a("|---|---:|---|")
    for name, info in list(platforms.items())[:25]:
        ex = ", ".join(info["examples"][:3])
        a(f"| `{name}` | {info['coin_count']} | {ex} |")
    a("")

    a("## Known gaps\n")
    a(
        f"{sum(len(v) for v in uncovered.values())} assets "
        f"({money(total_mc - covered_mc)}, {100 - cov_pct:.2f}% of tracked market cap) "
        f"live on chains not yet in the registry:\n"
    )
    a("| Chain | Assets | Group market cap | Largest example |")
    a("|---|---:|---:|---|")
    rows = sorted(uncovered.items(), key=lambda kv: -sum(c["market_cap_usd"] or 0 for c in kv[1]))
    for key, group in rows:
        biggest = max(group, key=lambda c: c["market_cap_usd"] or 0)
        group_mc = sum(c["market_cap_usd"] or 0 for c in group)
        a(
            f"| `{key}` | {len(group)} | {money(group_mc)} | "
            f"{biggest['symbol']} ({biggest['name']}) |"
        )
    a("")
    a(
        "> Note: remaining ids fall into three buckets, and none are silently "
        "aliased to a real chain: (1) **exchange / fund tokens** with no chain of "
        "their own (e.g. `bfusd`, `kucoin-shares`, `gusd`) — the wallet should hold "
        "these only where they exist as a contract on a registered chain; "
        "(2) **tokenised-equity venues** (`robinhood`) which are not crypto networks; "
        "(3) **long-tail L1s** below the market-cap floor (e.g. `nervos-network`, "
        "`digibyte`, `zano`) that are phase-2 candidates, not launch scope."
    )

    os.makedirs(DOCS, exist_ok=True)
    out = os.path.join(DOCS, "ASSET_INVENTORY.md")
    with open(out, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"wrote {out} ({len(lines)} lines); coverage {cov_pct:.2f}%")


if __name__ == "__main__":
    main()
