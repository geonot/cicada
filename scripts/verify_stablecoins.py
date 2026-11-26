#!/usr/bin/env python3
"""Read every stablecoin in the registry from its chain and write data/stablecoins.json.

Nothing here is typed from memory: name, symbol, decimals, the EIP-712 domain and EIP-3009
support are read from the contracts themselves, and the domain separator is recomputed and
compared with the one the contract reports.
"""

import json
import sys
import urllib.request
from pathlib import Path

from Crypto.Hash import keccak

EVM = {
    "ethereum": (1, "https://ethereum-rpc.publicnode.com"),
    "base": (8453, "https://base-rpc.publicnode.com"),
    "arbitrum": (42161, "https://arbitrum-one-rpc.publicnode.com"),
    "optimism": (10, "https://optimism-rpc.publicnode.com"),
    "polygon": (137, "https://polygon-bor-rpc.publicnode.com"),
    "avalanche": (43114, "https://avalanche-c-chain-rpc.publicnode.com"),
    "bsc": (56, "https://bsc-rpc.publicnode.com"),
}
TOKENS = [
    ("ethereum", "USDC", "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"),
    ("ethereum", "USDT", "0xdAC17F958D2ee523a2206206994597C13D831ec7"),
    ("ethereum", "PYUSD", "0x6c3ea9036406852006290770BEdFcAbA0e23A0e8"),
    ("base", "USDC", "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
    ("arbitrum", "USDC", "0xaf88d065e77c8cC2239327C5EDb3A432268e5831"),
    ("arbitrum", "USDT", "0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9"),
    ("optimism", "USDC", "0x0b2C639c533813f4Aa9D7837CAf62653d097Ff85"),
    ("polygon", "USDC", "0x3c499c542cEF5E3811e1192ce70d8cC03d5c3359"),
    ("polygon", "USDT", "0xc2132D05D31c914a87C6611C10748AEb04B58e8F"),
    ("avalanche", "USDC", "0xB97EF9Ef8734C71904D8002F8b6Bc66Dd9c48a6E"),
    ("bsc", "USDC", "0x8AC76a51cc950d9822D68b83fE1Ad97B32Cd580d"),
    ("bsc", "USDT", "0x55d398326f99059fF775485246999027B3197955"),
]
SOLANA = [
    ("USDC", "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"),
    ("USDT", "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB"),
    ("PYUSD", "2b1kV6DkPAnxd5ixfnxCpjxmKwqjjaYmCZfHsFu24GXo"),
]
TRON = [("USDT", "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t")]


def k256(b: bytes) -> bytes:
    return keccak.new(digest_bits=256, data=b).digest()


def post(url, body):
    req = urllib.request.Request(url, json.dumps(body).encode(), {"content-type": "application/json", "user-agent": "cicada"})
    return json.load(urllib.request.urlopen(req, timeout=30))


def eth_call(url, to, data):
    r = post(url, {"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": to, "data": data}, "latest"]})
    res = r.get("result")
    return None if not res or res == "0x" or "error" in r else bytes.fromhex(res[2:])


def text(b):
    n = int.from_bytes(b[32:64], "big")
    return b[64 : 64 + n].decode()


def domain(name, version, chain_id, contract):
    t = k256(b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)")
    enc = t + k256(name.encode()) + k256(version.encode()) + chain_id.to_bytes(32, "big") + bytes(12) + bytes.fromhex(contract[2:])
    return k256(enc)


def evm(network, symbol, contract):
    chain_id, url = EVM[network]
    assert int(post(url, {"jsonrpc": "2.0", "id": 1, "method": "eth_chainId", "params": []})["result"], 16) == chain_id
    name = text(eth_call(url, contract, "0x06fdde03"))
    onchain_symbol = text(eth_call(url, contract, "0x95d89b41"))
    decimals = int.from_bytes(eth_call(url, contract, "0x313ce567"), "big")
    separator = eth_call(url, contract, "0x3644e515")
    version_raw = eth_call(url, contract, "0x54fd4d50")
    eip3009 = eth_call(url, contract, "0xe94a0102" + "00" * 64) is not None
    entry = {"network": network, "chainId": chain_id, "symbol": symbol, "contract": contract, "name": name,
             "onchainSymbol": onchain_symbol, "decimals": decimals, "eip3009": False, "domain": None}
    if separator and eip3009:
        versions = [text(version_raw)] if version_raw else ["1", "2"]
        match = [v for v in versions if domain(name, v, chain_id, contract) == separator]
        if not match:
            raise SystemExit(f"{network} {symbol}: EIP-3009 token whose domain separator cannot be reproduced")
        entry["eip3009"] = True
        entry["domain"] = {"name": name, "version": match[0], "separator": "0x" + separator.hex()}
    return entry


IMPLEMENTATION_SLOT = "0x7050c9e0f4ca769c69bd3a8ef740bc37934f8e2c036e5a723fd8ee048ed3f8c3"
BALANCE_MASK = (1 << 255) - 1


def rpc_result(url, method, params):
    reply = post(url, {"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
    if "error" in reply:
        raise RuntimeError(f"{method}: {reply['error']}")
    return reply["result"]


def fiattoken_layout(entry):
    """Pin the proxy implementation and confirm balances live in slot 9 with the blacklist in bit 255."""
    _, url = EVM[entry["network"]]
    token = entry["contract"]
    impl = rpc_result(url, "eth_getStorageAt", [token, IMPLEMENTATION_SLOT, "latest"])
    head = int(rpc_result(url, "eth_blockNumber", []), 16)
    topic = "0x" + k256(b"Transfer(address,address,uint256)").hex()
    logs = rpc_result(url, "eth_getLogs", [{"address": token, "fromBlock": hex(head - 60), "toBlock": hex(head - 10), "topics": [topic]}])
    holders = list(dict.fromkeys("0x" + l["topics"][2][-40:] for l in logs))[:5]
    if len(holders) < 2:
        raise SystemExit(f"{entry['network']} {entry['symbol']}: not enough recent holders to check the layout")
    block = hex(head - 10)
    for h in holders:
        slot = "0x" + k256(bytes(12) + bytes.fromhex(h[2:]) + (9).to_bytes(32, "big")).hex()
        word = int(rpc_result(url, "eth_getStorageAt", [token, slot, block]), 16)
        balance = int(rpc_result(url, "eth_call", [{"to": token, "data": "0x70a08231" + "00" * 12 + h[2:]}, block]), 16)
        listed = int(rpc_result(url, "eth_call", [{"to": token, "data": "0xfe575a87" + "00" * 12 + h[2:]}, block]), 16)
        if word & BALANCE_MASK != balance or (word >> 255) != listed:
            raise SystemExit(f"{entry['network']} {entry['symbol']}: slot 9 does not hold balance|blacklist for {h}")
    return {"layout": "fiattoken", "balanceSlot": 9, "implementation": "0x" + impl[-40:], "checkedHolders": len(holders)}


def solana(symbol, mint):
    r = post("https://api.mainnet-beta.solana.com", {"jsonrpc": "2.0", "id": 1, "method": "getAccountInfo", "params": [mint, {"encoding": "jsonParsed"}]})
    v = r["result"]["value"]
    program = {"TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA": "spl-token", "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb": "token-2022"}[v["owner"]]
    return {"network": "solana", "chainId": None, "symbol": symbol, "contract": mint, "tokenProgram": program,
            "decimals": v["data"]["parsed"]["info"]["decimals"], "eip3009": False, "domain": None}


def tron(symbol, contract):
    r = post("https://api.trongrid.io/wallet/triggerconstantcontract", {"owner_address": contract, "contract_address": contract,
             "function_selector": "decimals()", "visible": True})
    return {"network": "tron", "chainId": None, "symbol": symbol, "contract": contract,
            "decimals": int(r["constant_result"][0], 16), "eip3009": False, "domain": None}


def main():
    out = [evm(*t) for t in TOKENS] + [solana(*t) for t in SOLANA] + [tron(*t) for t in TRON]
    for e in out:
        provable = e["symbol"] == "USDC" and e["network"] in EVM and e["network"] not in ("bsc", "avalanche")
        e["proof"] = fiattoken_layout(e) if provable else None
    path = Path(__file__).resolve().parent.parent / "data" / "stablecoins.json"
    path.write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    for e in out:
        print(f"{e['network']:10} {e['symbol']:6} {e['decimals']:>2} eip3009={e['eip3009']}", file=sys.stderr)


if __name__ == "__main__":
    main()
