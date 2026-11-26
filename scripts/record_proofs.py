#!/usr/bin/env python3
"""Record live USDC balance proofs and block headers as offline test fixtures.

For each network: the full block header as returned by the node, eth_getProof for a funded holder,
a blacklisted holder (where one is known) and an empty address (an exclusion proof), each with the
proxy implementation slot, plus what eth_call says the balance and blacklist status are.
Writes crates/core/testdata/proofs.json.
"""

import json
import sys
import urllib.request
from pathlib import Path

from Crypto.Hash import keccak

NETWORKS = {
    "ethereum": ("https://ethereum-rpc.publicnode.com", "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"),
    "arbitrum": ("https://arb1.arbitrum.io/rpc", "0xaf88d065e77c8cC2239327C5EDb3A432268e5831"),
    "polygon": ("https://polygon-bor-rpc.publicnode.com", "0x3c499c542cEF5E3811e1192ce70d8cC03d5c3359"),
    "avalanche": ("https://avalanche-c-chain-rpc.publicnode.com", "0xB97EF9Ef8734C71904D8002F8b6Bc66Dd9c48a6E"),
    "base": ("https://base-rpc.publicnode.com", "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
    "optimism": ("https://optimism-rpc.publicnode.com", "0x0b2C639c533813f4Aa9D7837CAf62653d097Ff85"),
}
BLACKLISTED = "0x28C6c06298d514Db089934071355E5743bf21d60"
EMPTY = "0x3535353535353535353535353535353535353535"
IMPLEMENTATION_SLOT = "0x7050c9e0f4ca769c69bd3a8ef740bc37934f8e2c036e5a723fd8ee048ed3f8c3"


def k(b):
    return keccak.new(digest_bits=256, data=b).digest()


def rpc(url, method, params):
    req = urllib.request.Request(url, json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode(),
                                 {"content-type": "application/json", "user-agent": "cicada"})
    reply = json.load(urllib.request.urlopen(req, timeout=40))
    if "error" in reply:
        raise RuntimeError(f"{method}: {reply['error'].get('message')}")
    return reply["result"]


def selector(sig):
    return "0x" + k(sig.encode())[:4].hex()


def holder_from_logs(url, token, head):
    topic = "0x" + k(b"Transfer(address,address,uint256)").hex()
    logs = rpc(url, "eth_getLogs", [{"address": token, "fromBlock": hex(head - 40), "toBlock": hex(head - 10), "topics": [topic]}])
    for log in logs:
        candidate = "0x" + log["topics"][2][-40:]
        if int(candidate, 16) > 0xffff:
            return candidate
    raise SystemExit("no recent transfer to pick a holder from")


def record(network, url, token):
    head = int(rpc(url, "eth_blockNumber", []), 16)
    holders = [holder_from_logs(url, token, head), BLACKLISTED, EMPTY]
    error = None
    for attempt in range(8):
        head = int(rpc(url, "eth_blockNumber", []), 16)
        number = hex(head - (attempt % 3 if attempt < 3 else 0))
        try:
            block = rpc(url, "eth_getBlockByNumber", [number, False])
            cases = []
            for h in holders:
                slot = "0x" + k(bytes(12) + bytes.fromhex(h[2:]) + (9).to_bytes(32, "big")).hex()
                proof = rpc(url, "eth_getProof", [token, [slot, IMPLEMENTATION_SLOT], number])
                balance = int(rpc(url, "eth_call", [{"to": token, "data": "0x70a08231" + "00" * 12 + h[2:]}, number]), 16)
                listed = int(rpc(url, "eth_call", [{"to": token, "data": selector("isBlacklisted(address)") + "00" * 12 + h[2:]}, number]), 16)
                cases.append({"holder": h, "balance": str(balance), "blacklisted": bool(listed), "proof": proof})
            block.pop("transactions", None)
            return {"network": network, "token": token, "header": block, "cases": cases}
        except RuntimeError as e:
            error = e
    print(f"skipping {network}: {error}", file=sys.stderr)
    return None


def main():
    out = [r for r in (record(n, url, token) for n, (url, token) in NETWORKS.items()) if r]
    path = Path(__file__).resolve().parent.parent / "crates" / "core" / "testdata" / "proofs.json"
    path.write_text(json.dumps(out, indent=1) + "\n")
    for r in out:
        print(r["network"], int(r["header"]["number"], 16), [(c["holder"][:8], c["balance"], c["blacklisted"]) for c in r["cases"]])


if __name__ == "__main__":
    main()
