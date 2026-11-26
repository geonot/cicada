# Own chain, bridges, and Shine nodes

The question: does Cicada need its own chain or ledger as a mesh or bridge between networks? And
should clients proxy through "Shine nodes", which run a full node for every chain we support?

**Short answer:** do not build a chain. Do build Shine nodes. But design them so the client never
has to trust them for correctness: every answer carries a proof the client checks itself. Once
that holds, a Shine node needs no token, no staking and no chain of its own. Anyone can run one,
and a lying node is caught by the client rather than punished by an economic game.

---

## 1. Our own chain or ledger

### What one would buy us

- One place where every user's dollars live, so transfers between Cicada users are instant and free.
- Control over fees, ordering and finality.
- A hub that connects the other chains.

### What it would cost us

| Problem | Why it matters for this product |
|---|---|
| **Dollars on our chain are IOUs** | USDC is only USDC on chains where Circle issues it. Anything we bridge in is a wrapped claim on a lock contract. The user's "$100" stops being redeemable USDC and becomes our liability. That breaks the self-custody promise behind the whole product. |
| **Bridges are where the money gets stolen** | A hub chain is a bridge by definition. Lock-and-mint bridges are the most attacked contracts in crypto because every wrapped dollar on the other side is backed by one pot. We would be building the single biggest target in our own stack. |
| **Security budget** | A new chain is only as safe as its validator set. An app chain secured by us is secured by us. |
| **Regulation** | Running a ledger of other people's dollar balances is money transmission and possibly custody in most jurisdictions. Signing transfers on public chains with keys the user holds is a different and lighter position. |
| **Liquidity and reach** | A recipient on Base, or a merchant on Solana, would still need us to bridge out to reach them. |
| **Cost** | Sequencers, explorers, indexers, RPC, audits and a bridge, before the first user. |

### What we use instead

Cash App's experience comes from three things: a single balance, instant peer transfers, and no
visible fees. Public chains plus our client already deliver all three:

- **Single balance:** already built (`docs/DOLLARS.md`). It is real USDC/PYUSD/USDT spread across
  chains, shown as one number.
- **Instant, free to the user:** EIP-3009 authorizations on L2s settle in seconds for fractions of
  a cent, and our relayer pays the gas (already built in the core).
- **Moving dollars between chains:** use issuer-native burn-and-mint, never lock-and-mint.
  - USDC: Circle CCTP burns on the source chain and Circle mints native USDC on the destination,
    so there is no wrapped token and no pool to drain.
  - USDT0: moves through its own cross-chain standard (LayerZero OFT).
  - Verify the supported routes and the fast-transfer terms against Circle's current
    documentation before building on them.

### When to revisit

Reconsider an app-specific rollup (OP Stack or Arbitrum Orbit, settling to Ethereum) only if all
three become true:

1. Circle (or another issuer) will issue native dollars on it.
2. Cicada-to-Cicada volume is large enough that L2 fees matter.
3. We need ordering guarantees public L2s cannot give, for example atomic batch settlement.

Even then, it would be one more rail in `data/stablecoins.json`, not a hub.

---

## 2. Shine nodes

### The idea

A Shine node runs complete nodes for every chain Cicada supports, behind one client protocol. The
client talks to a Shine node instead of a dozen third-party RPC providers.

Why it is attractive:

- **One protocol for every chain.** Balances, history, fees, nonces, blockhashes, broadcasting,
  mempool status.
- **Capabilities public RPCs ration or refuse.** Proofs, traces, mempool access, archive state.
  This is not hypothetical: in testing, the public Base endpoint refused every `eth_getProof` call
  near the head ("distance to target block exceeds maximum proof window"), and `mainnet.base.org`
  had no state for the requested block. Whether proofs are available is up to whoever runs the
  node.
- **Privacy (requirement P-1).** Today a user's full address set leaks to every RPC provider.
  Behind a Shine node with oblivious transport, it leaks to no one.
- **A home for the services the dollar layer needs.** Relayer, indexer, rail directory, solver.

### The danger, and the novel part

A plain proxy is a single point of trust. A lying node can show a user a fake balance, a fake
confirmation, or a fake fee. The usual fix is a token, staking and slashing, which is a chain
again by the back door.

The better fix is to make every answer **proof-carrying**. The client keeps a light client per
chain to track block headers it trusts. The Shine node returns each answer together with a Merkle
proof against one of those headers. The client verifies the proof before showing anything. The
Shine node is then trusted only for **availability and privacy, never correctness**.

### What I verified

`scripts/prove_balance.py` asks an untrusted public RPC for `eth_getProof` and walks the
Merkle-Patricia proof from the block's `stateRoot`, through the USDC account, to the holder's
balance slot. It decodes the balance itself and compares that with `eth_call`:

| Network | Proved balance | `eth_call` | Proof size |
|---|---|---|---|
| Ethereum (block 26,499,379) | 52,363.119552 USDC | 52,363.119552 | 6,850 B, 16 nodes |
| Arbitrum (block 527,725,228) | 37.013599 USDC | 37.013599 | 6,510 B, 15 nodes |
| Base | — | — | public node refuses proofs near the head |

A verified dollar balance costs about 7 KB and 16 hash checks. That is cheap enough to do on
every screen refresh on a phone.

Pitfall found along the way: USDC packs a flag into the **top bit** of the balance slot. Read
naively, the first attempt "proved" a balance of about 5.8 × 10^70. Proof decoding must mask the
slot to 255 bits. The meaning of the flag bit must be confirmed against the deployed FiatToken
implementation before anything relies on it.

What this test does **not** prove yet: that the `stateRoot` itself is canonical. The proof binds
the balance to a header the node supplied. Trusting the header is the job of the per-chain light
client below.

### Header trust per chain

| Chain | How the client trusts a header | Cost on a phone |
|---|---|---|
| Ethereum | Beacon-chain sync-committee light client (Helios-style) | Small; one committee update about every 27 hours |
| Base, Optimism, Arbitrum | L2 state root checked against the output or assertion posted on Ethereum. Fault-proof finality is days; a fresh L2 header is a soft confirmation. | One Ethereum storage proof per L2 checkpoint |
| Polygon PoS, BSC, Avalanche | Validator-set signatures on headers (checkpoints, BLS, Snowman) | Moderate; track validator-set changes |
| Bitcoin, Litecoin, Dogecoin, BCH | SPV: header chain plus proof of work, Merkle inclusion for transactions | Very small (80-byte headers) |
| Tron | Signatures from 27 super representatives on block headers | Small |
| Solana | No succinct light client. Fall back to a quorum of independent Shine nodes and RPCs, plus vote-account signatures where available. | The weak spot; design for quorum |
| TON | Validator-set signatures on masterchain blocks; the protocol supports Merkle proofs of account state | Moderate |

Where a chain has no cheap light client (Solana today), correctness falls back to agreement among
several independent operators. This is the one place where "anyone can run a Shine node" matters
for security, not just availability.

### What can and cannot be proved

| Client asks | Provable? |
|---|---|
| Token or native balance, nonce, allowance | Yes: state proof |
| A transaction was included or confirmed | Yes: receipt or transaction proof plus header depth |
| Recipient's rails | Yes: already signed by the recipient (pay requests) |
| History list ("all my transfers") | Only each item; completeness needs an index commitment, which is future work |
| Fee estimate, mempool contents | No; treat as advice. The core's fee ceilings bound the damage. |
| Fiat price of non-dollar assets | No; label with source and timestamp (requirement X-7) |

### Privacy

The Shine node sees which addresses the user asks about, unless we design otherwise:

1. **Oblivious HTTP (RFC 9458)** through an independent relay: the relay sees the user's IP but
   not the query; the Shine node sees the query but not the IP.
2. **Split queries across Shine nodes**, so no single operator sees the full address set.
3. **Later:** private information retrieval for balance lookups.

### Shine nodes as the bridge layer: intents, not a chain

The mesh between chains can be a set of signed intents filled by solvers, instead of a ledger.
For example: "pay $20 from my Base USDC to Ana, who only has a Solana rail."

1. The client signs an EIP-3009 authorization on Base to a solver, along with a signed intent
   stating the destination rail, the amount, and a deadline.
2. A solver (Shine operators are natural ones) pays Ana from its own Solana USDC inventory
   immediately.
3. The solver submits the Base authorization to get repaid, and rebalances its inventory later
   through CCTP.
4. The client verifies Ana's receipt with an inclusion proof before showing "Sent".

The user sees an instant cross-chain send with no bridge wait and no wrapped asset. The risks:

- **Solver default:** the solver takes the Base authorization and never pays Ana. Close this by
  signing the Base authorization only after the Solana payment is proven, or through an escrow
  that releases on proof. Specifying this is the main design work.
- **Regulation:** solvers holding inventory and paying third parties may be money transmitters.
  That is a reason to keep solvers independent of Cicada the app.

### Operating cost (estimate; size it before committing)

Full nodes for nine networks are not one box:

- Solana RPC nodes need server-class memory and NVMe.
- Ethereum needs an execution client plus a consensus client.
- Arbitrum and Optimism nodes need an Ethereum RPC underneath them.
- The Bitcoin-family chains are cheap.

Start with Ethereum, Base, Arbitrum and Solana, which carry most dollar volume. Use quorum across
providers for the rest.

---

## 3. Recommendation and order of work

1. **No chain.** Dollars stay as issuer-native tokens on public chains. Use burn-and-mint (CCTP)
   for USDC, never a lock-and-mint bridge.
2. **Proof-verifying client first, Shine nodes second.** The verifier is what makes any node safe
   to use, ours or third-party.
   - Core: Merkle-Patricia proof verification and balance/receipt decoding, ported from
     `scripts/prove_balance.py`, with tests against recorded proofs.
   - Core: header trust, starting with Ethereum (sync committee) and OP-stack/Arbitrum (output
     roots on Ethereum).
   - Until then: quorum across independent RPCs.
3. **Shine node v1:** Ethereum, Base, Arbitrum and Solana full nodes; one proof-carrying API;
   the EIP-3009 relayer; oblivious HTTP. The operator is trusted for availability only.
4. **Open operation:** a published Shine spec and client-side quorum, so anyone can run one.
5. **Intent and solver layer** for instant cross-chain sends, once the solver-default question has
   a written design.

## Reproduce

```sh
pip install pycryptodome
python3 scripts/prove_balance.py ethereum 0x28C6c06298d514Db089934071355E5743bf21d60
python3 scripts/prove_balance.py arbitrum
```
