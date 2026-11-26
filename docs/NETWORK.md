# Network design: no chain, proof-checked data, Shine nodes

This is the second pass on the first design. Every claim here was either re-checked against live
chains on 2026-11-26 or is marked **unverified**. Section 4 lists what changed and why.

## Design goals

1. The user sees dollars and never thinks about chains, gas, nodes or bridges.
2. Self-custody. No server can move, freeze or misreport funds without the client noticing.
3. Near-zero operating cost for the user: no node, no stake, no token, no gas on everyday sends.
4. No single operator, including us, is required for correctness or for funds to keep working.
5. Advanced users can reach the full crypto layer underneath: every chain, raw transactions,
   PSBTs, typed data.

---

## 1. Do we need our own chain or ledger? No.

The first pass reached the same answer. The reasons survive review:

- **Real dollars only exist where the issuer issues them.** A Cicada chain would carry wrapped
  IOUs backed by a pot we guard.
- **A hub chain is a lock-and-mint bridge.** That pot is the most attacked target in crypto.
- **A ledger of other people's balances is money transmission or custody.** Signing with the
  user's own keys is not.

What a chain would add (one balance, instant and free sends) the current design already provides.

### Moving dollars between chains: CCTP V2, checked on-chain

Circle's CCTP V2 burns USDC on one chain and mints native USDC on another. No wrapped token and
no pool exist. Both V2 contracts are deployed at the same address on every EVM chain we support:

- `TokenMessengerV2` `0x28b5a0e9C621a5BadaA536219b3a228C8168cf5d`
- `MessageTransmitterV2` `0x81D40F21F12A8F0E3252Bccb954D722d4c464B64`

| Chain | CCTP domain (read from `localDomain()`) |
|---|---|
| Ethereum | 0 |
| Avalanche | 1 |
| Optimism | 2 |
| Arbitrum | 3 |
| Base | 6 |
| Polygon | 7 |

**Unverified:**

- Solana's domain (5 in Circle's documentation) and its program addresses.
- V2 "fast transfer" timing and fees. Read Circle's current terms before promising users a speed.

USDT0 moves through its own LayerZero OFT deployment. That is also burn-and-mint, but a different
trust set from CCTP.

This replaces the "intent + solver" mesh the first pass proposed (see section 4).

---

## 2. Getting chain data without trusting anyone

The client asks for data plus a proof and checks the proof itself. Who served the data stops
mattering for correctness. That is what makes the system decentralized at no cost to the user.

### 2.1 What a client can prove, by chain (checked live)

| Chain | Balance proof | Proof source today | Header trust |
|---|---|---|---|
| Ethereum | `eth_getProof` against `stateRoot` (verified, about 7 KB) | public nodes, but flaky: one run refused proofs near the head | sync-committee light client |
| Arbitrum | `eth_getProof` (verified, 6.5 KB) | public nodes serve proofs at the head and a few blocks back | sequencer feed for fresh blocks; L1 assertion after the confirm period (45,818 L1 blocks, about 6.4 days, read from `confirmPeriodBlocks()`) |
| Base, Optimism | `eth_getProof` | public nodes serve proofs **only at the exact head**; `mainnet.optimism.io` had no state for some recent blocks | sequencer-signed unsafe blocks (Base signer `0xaf6e19BE0F9cE7f8afd49a1824851023A8249e8a`, read from `SystemConfig.unsafeBlockSigner()`); dispute game after resolution |
| Polygon PoS, Avalanche | `eth_getProof` | public nodes serve proofs at the head and 2 blocks back | validator-set signatures |
| BSC | `eth_getProof` | **refused at every block tried** | validator signatures |
| Tron | **not possible.** Block headers carry only `txTrieRoot` and no state root (header fields read live: number, parentHash, timestamp, txTrieRoot, version, witness_address). Only transaction inclusion can be proved. | — | 27 super-representative signatures |
| Solana | **not possible today.** There is no state-root proof RPC (`getProof`: "Method not found"). | — | none succinct |
| Bitcoin family | transaction inclusion by SPV | any node | proof-of-work header chain |

What this means for the client:

- **Provable dollars:** USDC, PYUSD and USD₮0 on Ethereum, Arbitrum, Base, Optimism, Polygon and
  Avalanche. These carry most of the balance and are where gasless sends live.
- **Quorum dollars:** Solana, Tron and BSC. The client asks k independent sources, shows the
  value only when they agree, and flags disagreement. Balances here render with a "confirming"
  state, never as proven.
- **Fresh L2 data is sequencer-attested, not L1-final.** That is acceptable: the sequencer already
  controls ordering, and a payment confirmation in Cash App terms is soft until it settles. The
  client shows "Sent" on sequencer inclusion and never on a node's word alone.

### 2.2 Two facts the proof must also check (found in this pass)

1. **USDC's top storage bit is the blacklist flag.** An address Circle has blacklisted has bit 255
   set (confirmed with `isBlacklisted()` on Ethereum and Arbitrum). Unblacklisted addresses have
   it clear. The proof now reports `blacklisted` (`scripts/prove_balance.py`). A blacklisted
   balance cannot be spent, so the dollar layer must not show it as spendable. **Fixed in core
   (v43):** holdings carry `frozen`. Frozen dollars are reported separately and the send planner
   never uses them.
2. **The balance slot is only meaningful for a known implementation.** USDC is a proxy, so slot 9
   holds balances only while the implementation behind it is one we recognise. The proof now also
   covers the proxy's implementation slot (Ethereum `0x4350…02dd`, Arbitrum `0x86e7…57b3`).
   The client must pin the implementations it understands and refuse to show a proven balance if
   one changes. In that case it falls back to quorum and alerts us.

### 2.3 Header trust cost on a phone

- **Ethereum:** one sync-committee update about every 27 hours, plus a signature check per header.
- **L2s:** verify the sequencer's signature on the head block, a single secp256k1 recovery. Only
  for withdrawals or large amounts, wait for L1 finality of that L2 state.
- **Bitcoin:** 80-byte headers.

None of this needs a node, a stake or storage beyond a few kilobytes.

---

## 3. Shine nodes, revised

### 3.1 What they are now

A Shine node is a **stateless proof server**: one endpoint per chain that answers with data plus
proof. It earns trust only for availability and privacy, never correctness. It needs no consensus
with other Shine nodes, because the client checks every answer itself.

The first pass justified running full nodes for every chain on two grounds: privacy, and "public
RPCs ration proofs". The second point holds, but less broadly than claimed:

| Need | Who can serve it |
|---|---|
| Proofs on Arbitrum, Polygon, Avalanche | public RPCs already do |
| Proofs on Base, Optimism, Ethereum | public RPCs do, but only at the exact head and unreliably, so the client races several sources |
| Proofs on BSC | only a node we or others run with proofs enabled |
| Solana, Tron data | any RPC; correctness comes from quorum, not from whoever runs the node |
| Privacy | needs a relay in front of every source, Shine or public |
| Gas sponsorship (relayer) | anyone with gas on the L2 |

The cheapest design that meets the goals is therefore **source-agnostic**. The client keeps a
signed list of endpoints, Shine and public, and for each query:

1. Races the request to 2–3 sources through Oblivious HTTP (RFC 9458) relays, so no source sees
   who is asking.
2. Accepts the first answer whose proof verifies. For chains without proofs, waits for k matching
   answers.
3. Drops sources that serve bad proofs and reports them.

Shine nodes then exist to fill gaps: BSC proofs, a reliable proof window on Base, Optimism and
Ethereum, archive history, and the relayer. Anyone can run one from the published spec. **The
app keeps working with zero Shine nodes,** just with worse availability on a few chains.

### 3.2 Gas relayer, corrected

The first pass said a relayer fee should be "a separate, visible authorization". **That is
unsound.** A separate fee authorization can be submitted on its own: the relayer collects the fee
and never submits the payment.

Corrected design:

- **Default: no fee.** Sponsored gas on an L2 costs fractions of a cent, as in Cash App's free P2P.
  The user signs one `transferWithAuthorization` directly to the recipient (what the core does
  today). Anyone holding it can submit it, but the outcome is fixed by the signature: same amount,
  same recipient. Several independent relayers can race to submit, so there is no single point of
  failure, and the worst a relayer can do is nothing. The 10-minute default validity window then
  lets the client re-sign and use another relayer.
- **If a fee is ever charged:** fee and payment must be one atomic signature. Every EIP-3009 token
  we support also implements `receiveWithAuthorization` (checked on Base USDC, Ethereum USDC,
  Arbitrum USD₮0 and Ethereum PYUSD; typehash matches the spec). It can only be called by the
  `to` address.
  - The user authorizes `amount + fee` to a minimal immutable splitter contract.
  - The nonce is bound to the split: `nonce = keccak256(recipient, amount, fee, salt)`.
  - The splitter recomputes the nonce, calls `receiveWithAuthorization`, and pays the recipient and
    the relayer in the same transaction.
  - Nothing can be split off. This needs a small audited contract per chain and is not built.

### 3.3 Cross-chain sends

Example: the sender holds Base USDC and the recipient only has a Solana rail.

- **v1:** send through CCTP V2 (burn on Base, mint on Solana) to the recipient's address. It is
  slower than an instant fill but needs no solver, no escrow and no new trust.
- The planner already reports "funds exist but not where the recipient can receive". That is the
  trigger for this path.
- **Better still:** remove most cross-chain sends at the source. One EVM address receives on every
  EVM network, so pay requests and the directory should publish a single `evm` rail. **Added in
  core (v43):** `{"network":"evm","address":...}` expands to all seven EVM networks, so a
  Base-only sender can always pay a recipient who published an EVM address.
- An instant solver layer stays deferred. If it is ever needed, integrate an existing intent
  standard rather than inventing one. **Unverified:** ERC-7683 and Across-style fillers need
  their own review.

### 3.4 Operating cost

| Party | Cost |
|---|---|
| User | none: no node, no token, no gas on gasless L2 sends, a few KB of proofs per refresh |
| Cicada (minimum) | relayer gas on L2s, an Oblivious HTTP gateway, the directory, endpoint-list signing |
| Cicada (optional Shine) | full nodes where proofs are rationed: BSC, plus Base, Optimism and Ethereum with a proof window. Solana or Tron nodes add availability, not correctness, so rent rather than run them. |
| Third parties | can run Shine nodes or relayers. Neither can steal, redirect or misreport funds without detection. |

---

## 4. What the second pass changed

| First-pass claim | Status | Correction |
|---|---|---|
| USDC top-bit "flag" meaning unconfirmed | resolved | It is the blacklist flag. Frozen balances are now excluded from spendable dollars in core. |
| Proving slot 9 proves the balance | incomplete | Also prove and pin the proxy implementation. |
| Tron light client is "small" | **wrong for balances** | Tron headers have no state root, so balances are quorum-only. |
| L2 state "checked against output posted on Ethereum" | misleading | That is only for state about a week old (Arbitrum) or after dispute resolution (Base). Fresh state is sequencer-attested. |
| Public RPCs refuse proofs, so we must run nodes | overstated | Arbitrum, Polygon and Avalanche serve them; Base, Optimism and Ethereum do so only at the head; BSC refuses. Nodes are gap-fillers, not a requirement. |
| Relayer fee as a separate authorization | **unsound** | Default zero fee; any fee goes atomic through `receiveWithAuthorization` and a nonce-bound splitter. |
| Intent and solver mesh for cross-chain | deferred | CCTP V2 (verified deployed), plus one `evm` rail to avoid cross-chain sends. |
| Run full nodes for nine networks | dropped | Source-agnostic client with Shine nodes as optional gap-fillers. |

## 5. Order of work

1. **Core: proof verifier. Done (v46–v47).** `crates/core/src/proof.rs`:
   - strict RLP and Merkle-Patricia verification, covering both inclusion and exclusion proofs
   - header rebuild through Prague (`requestsHash`)
   - `prove_dollar_balance(token, holder, header, proof, trusted_hash?)`, exposed in the FFI and
     WASM bindings

   It is tested against proofs recorded live (`scripts/record_proofs.py`) on Ethereum, Arbitrum,
   Polygon and Optimism. Those cover a funded holder, the blacklisted address and an empty
   address on each chain. A byte flip in any proof node is rejected. Implementations are pinned
   per token in `data/stablecoins.json`; on mismatch, the verifier refuses and asks for quorum.

   **Avalanche is excluded.** Coreth headers carry extension fields we do not rebuild. Worse, the
   recorded `eth_getProof` account proof did not hash to the block's `stateRoot`, or to any
   block's within the next 24. Until that is understood, Avalanche balances are quorum-only.

   Base is provable by layout, but its public node would not serve a proof within the recording
   window, so it has no fixture yet.
2. **Core: header trust.** Ethereum sync committee, then L2 sequencer-signature checks.
3. **Client source layer.** Signed endpoint list, racing, Oblivious HTTP, k-of-n quorum for
   Solana, Tron and BSC.
4. **Relayer.** Zero-fee `transferWithAuthorization` submission. Several instances, any of which
   can submit any authorization.
5. **CCTP V2 path** in the planner, used when funds cannot reach a recipient's rail directly.
6. **Optional Shine node** for BSC proofs and a reliable proof window.

## Reproduce

```sh
pip install pycryptodome
python3 scripts/prove_balance.py ethereum 0x000000000004444c5dc75cb358380d2e3de08a90
python3 scripts/prove_balance.py arbitrum 0x28C6c06298d514Db089934071355E5743bf21d60
```

The second address is blacklisted on Arbitrum; the output shows `"blacklisted": true`.
