#!/usr/bin/env python3
"""Prove a stablecoin balance from an untrusted RPC instead of trusting eth_call.

The node returns eth_getProof; we walk the Merkle-Patricia proof from the block's stateRoot to the
token's storage slot and decode the balance ourselves, then compare with eth_call.
Usage: prove_balance.py [network] [holder]
"""

import json
import sys
import urllib.request

from Crypto.Hash import keccak

TOKENS = {
    "ethereum": ("https://ethereum-rpc.publicnode.com", "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"),
    "base": ("https://base-rpc.publicnode.com", "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
    "arbitrum": ("https://arbitrum-one-rpc.publicnode.com", "0xaf88d065e77c8cC2239327C5EDb3A432268e5831"),
}
BALANCE_SLOT = 9
BALANCE_MASK = (1 << 255) - 1
IMPLEMENTATION_SLOT = "0x7050c9e0f4ca769c69bd3a8ef740bc37934f8e2c036e5a723fd8ee048ed3f8c3"


def k(b):
    return keccak.new(digest_bits=256, data=b).digest()


def rpc(url, method, params):
    req = urllib.request.Request(url, json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode(),
                                 {"content-type": "application/json", "user-agent": "cicada"})
    reply = json.load(urllib.request.urlopen(req, timeout=30))
    if "error" in reply:
        raise RuntimeError(f"{method}: {reply['error'].get('message')}")
    return reply["result"]


def rlp(b):
    def item(i):
        p = b[i]
        if p < 0x80:
            return b[i:i + 1], i + 1
        if p < 0xb8:
            return b[i + 1:i + 1 + p - 0x80], i + 1 + p - 0x80
        if p < 0xc0:
            ln = p - 0xb7
            n, s = int.from_bytes(b[i + 1:i + 1 + ln], "big"), i + 1 + ln
            return b[s:s + n], s + n
        if p < 0xf8:
            n, s = p - 0xc0, i + 1
        else:
            ln = p - 0xf7
            n, s = int.from_bytes(b[i + 1:i + 1 + ln], "big"), i + 1 + ln
        out, j = [], s
        while j < s + n:
            x, j = item(j)
            out.append(x)
        return out, s + n
    return item(0)[0]


def nibbles(b):
    return [x for c in b for x in (c >> 4, c & 15)]


def walk(root, key, proof):
    path, want = nibbles(k(key)), root
    for raw in proof:
        node = bytes.fromhex(raw[2:])
        if k(node) != want:
            raise ValueError("proof node does not hash to its parent: the node lied")
        n = rlp(node)
        if len(n) == 17:
            if not path:
                return n[16]
            want, path = n[path[0]], path[1:]
            if want == b"":
                return None
            continue
        enc = nibbles(n[0])
        rest = enc[2:] if enc[0] in (0, 2) else enc[1:]
        if path[:len(rest)] != rest:
            return None
        path = path[len(rest):]
        if enc[0] in (2, 3):
            return n[1]
        want = n[1]
    raise ValueError("proof ended early")


def main():
    network = sys.argv[1] if len(sys.argv) > 1 else "ethereum"
    holder = sys.argv[2] if len(sys.argv) > 2 else "0x28C6c06298d514Db089934071355E5743bf21d60"
    url, token = TOKENS[network]
    slot = k(bytes(12) + bytes.fromhex(holder[2:]) + BALANCE_SLOT.to_bytes(32, "big"))
    head = int(rpc(url, "eth_blockNumber", []), 16)
    for back in (2, 1, 0, 4, 8):
        try:
            block = rpc(url, "eth_getBlockByNumber", [hex(head - back), False])
            proof = rpc(url, "eth_getProof", [token, ["0x" + slot.hex(), IMPLEMENTATION_SLOT], block["number"]])
            break
        except RuntimeError as e:
            error = e
    else:
        raise SystemExit(f"{network}: node serves no proofs near the head ({error})")
    account = rlp(walk(bytes.fromhex(block["stateRoot"][2:]), bytes.fromhex(token[2:]), proof["accountProof"]))
    value = walk(account[2], slot, proof["storageProof"][0]["proof"])
    word = int.from_bytes(rlp(value), "big") if value else 0
    proved = word & BALANCE_MASK
    impl_raw = walk(account[2], bytes.fromhex(IMPLEMENTATION_SLOT[2:]), proof["storageProof"][1]["proof"])
    implementation = "0x" + rlp(impl_raw).rjust(20, b"\0")[-20:].hex() if impl_raw else None
    claimed = int(rpc(url, "eth_call", [{"to": token, "data": "0x70a08231" + "00" * 12 + holder[2:]}, block["number"]]), 16)
    size = sum(len(x) // 2 - 1 for x in proof["accountProof"] + proof["storageProof"][0]["proof"])
    print(json.dumps({"network": network, "block": int(block["number"], 16), "proved": proved / 1e6, "ethCall": claimed / 1e6,
                      "match": proved == claimed, "blacklisted": bool(word >> 255), "implementation": implementation,
                      "proofBytes": size,
                      "nodes": len(proof["accountProof"]) + len(proof["storageProof"][0]["proof"])}))


if __name__ == "__main__":
    main()
