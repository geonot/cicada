# Cicada — Requirements

Status: draft for review. Numbers here are generated from `data/` (see
`docs/ASSET_INVENTORY.md`) and were verified against live nodes during research.

---

## 1. Product statement

A self-custody, multi-chain wallet that a person can actually use for the
whole of their crypto life: Bitcoin, Ethereum and its L2s, ERC-20s and NFTs,
XRP, USDT/USDC everywhere they exist, Litecoin, Bitcoin Cash — plus the long
tail of chains.

**Scope decision: full feature set in v1.** Swaps, dapp connectivity, NFTs,
all chains. Nothing is deferred behind a "phase 2" label; where a chain or
feature is gated it is for *safety* (spam tokens hidden, long-tail chains
feature-flagged until audited), not to reduce scope.

Still non-goals (these are different businesses, not missing features):
custody on our behalf, lending/borrowing, portfolio advice, our own exchange
order book. A swap *aggregator* is in scope; running a matching engine is not.

---

## 2. What the asset data actually says

The registry was built from the top 1,500 assets by market cap, not a hand-made
shortlist. Full tables in `docs/ASSET_INVENTORY.md`; the shape matters for scope:

| Observation | Number | Consequence |
|---|---:|---|
| Assets ingested | 1,500 | The "top 1000" ask is exceeded with headroom |
| (asset, chain) pairs | 3,562 | One "coin" is often many contracts |
| Assets on more than one chain | 695 | A balance is per chain, never per coin |
| Max chains for one asset | 89 (LINK) | The UI must not render 89 rows by default |
| Chains in registry | 124 across 34 signing families | 34 is the real cost driver, not 124 |
| Tier-1 chains | 13 | 13 is a realistic launch surface |
| Market-cap coverage | 99.74% | The registry is not the bottleneck |
| Asset-count coverage | 92.3% | The tail is long and low-value — feature-flag it |
| Stablecoins in top 1,000 | 32, $279.8B | Multi-chain stable balance is a *primary* use case, not a nice-to-have |
| Assets on Ethereum | 734 | Ethereum is the default chain |
| Assets on BNB / Solana / Base | 510 / 357 / 285 | These three are mandatory launch chains |
| Chains with ≥1 asset | 79 | Enable-by-flag, not enable-by-default |

**Scope conclusion:** launch with 13 chains, all 32 top-1,000 stablecoins on the
chains where they exist, and the remaining 111 chains read-only behind a flag.

---

## 3. Functional requirements

Priority: **M**ust / **S**hould / **C**ould. "v1" = first public release.

### 3.1 Keys and accounts

| ID | Pri | Requirement |
|---|---|---|
| K-1 | M | Create a wallet from a 12- or 24-word BIP-39 mnemonic. |
| K-2 | M | Import an existing mnemonic and restore every supported chain from it. |
| K-3 | M | HD derivation per family: BIP-84 (BTC), BIP-44 (ETH/EVM, TRX, XRP, LTC, BCH), Solana ed25519, plus the per-family paths in `data/chains.json`. |
| K-4 | M | Support passphrase-protected (BIP-39) seeds — the "25th word". |
| K-5 | M | Multiple accounts per vault, each with its own index, all from one seed. |
| K-6 | M | Import a single private key (hex/WIF) into a non-derived "imported" account, clearly marked. |
| K-7 | M | Encrypt the vault at rest with Argon2id; never store the mnemonic in plaintext. |
| K-8 | M | Biometric unlock (Face ID / Touch ID / Android BiometricPrompt / Windows Hello) as an *unlock gate*, never as the key itself. |
| K-9 | S | Watch-only accounts (xpub / address import) with no signing capability. |
| K-10 | S | Hardware wallet signing: Ledger over USB-HID (desktop/Android) and WebHID (Chrome/Edge). Trezor over WebUSB. |
| K-11 | C | Duress / hidden vault with a second passphrase. |
| K-12 | C | Social or multi-device recovery via user-held shares (no custodian). |

### 3.2 Chains and assets

| ID | Pri | Requirement |
|---|---|---|
| A-1 | M | Tier-1 chains at launch: Bitcoin, Ethereum, OP Mainnet, Base, Arbitrum One, BNB Smart Chain, Polygon PoS, Avalanche C-Chain, Solana, XRP Ledger, Tron, Litecoin, Bitcoin Cash. |
| A-2 | M | ERC-20 balances and transfers, with correct decimals read from the contract (not a hardcoded table). |
| A-3 | M | ERC-721 and ERC-1155 display and transfer. |
| A-4 | M | SPL tokens and Metaplex NFTs on Solana. |
| A-5 | M | TRC-20 on Tron, with energy/bandwidth estimation before send. |
| A-6 | M | XRPL issued currencies (trust lines) and X-address handling, including destination tags. |
| A-7 | M | CashTokens on BCH. |
| A-8 | M | Native gas-token balance shown separately from tokens on every chain. |
| A-9 | M | Detect and hide spam/scam tokens by default (allowlist + heuristics + user override). |
| A-10 | M | Add a custom token by contract address, validated against the chain before saving. |
| A-11 | S | Tier-2/3 chains enabled per user (DOGE, ZEC, XMR, XLM, ATOM, DOT, SUI, APT, HBAR, NEAR, TON, KAS, XTZ, STX). |
| A-12 | S | NFT gallery with metadata from a trusted indexer, with the image hosted through a privacy-preserving proxy. |
| A-13 | C | Nested/NFT-bound accounts, inscriptions, ordinals. |
| A-14 | C | Token approvals viewer and revoke on EVM chains. |

### 3.3 Transfers

| ID | Pri | Requirement |
|---|---|---|
| T-1 | M | Send native and token assets on all tier-1 chains. |
| T-2 | M | Address validation per chain *before* signing, including checksum, network prefix, and XRPL destination tag. |
| T-3 | M | Fee estimation with user-selectable speed (EVM: EIP-1559 max/base; BTC: fee rate in sat/vB; Solana: priority fee; XRP: drops). |
| T-4 | M | Clear pre-sign confirmation: recipient (full, not truncated), amount, fee in both native units and fiat, chain, and network cost. |
| T-5 | M | Insufficient-funds detection including fee, with a specific message. |
| T-6 | M | Transaction history per chain, with pending/confirmed states and block explorer links. |
| T-7 | M | Receive screen per chain with copy, QR, and a "wrong chain" warning. |
| T-8 | M | Contact/address book with chain-scoped and chain-agnostic entries. |
| T-9 | S | ENS / SNS / Unstoppable Domains resolution and reverse lookup, with the *resolved address* shown at confirmation. |
| T-10 | S | Sweep all funds from an account (per-chain, fee-aware). |
| T-11 | S | Speed-up / cancel for stuck EVM transactions (replacement with same nonce). |
| T-12 | C | Batch sends (payroll-style) per chain. |

### 3.4 Dapp connectivity

| ID | Pri | Requirement |
|---|---|---|
| D-1 | M | WalletConnect v2 for session-based dapp connection on all tier-1 chains. |
| D-2 | M | EVM injected provider in the browser extension implementing EIP-1193, EIP-6963 discovery, and EIP-3326 `wallet_switchEthereumChain`. |
| D-3 | M | `personal_sign`, `eth_signTypedData_v4` (EIP-712), and `eth_sendTransaction`, each with a human-readable rendering of what is being signed. |
| D-4 | M | Origin-bound permissions: a site must be approved per account and per chain. |
| D-5 | S | EIP-5792 `wallet_sendCalls` (batch) and `wallet_getCapabilities`. |
| D-6 | S | Solana wallet-standard adapter and `signMessage`/`signTransaction`. |
| D-7 | C | EIP-7702 delegated-EOA awareness (show when an account has an authorization set). |
| D-8 | C | Plugin surface — deferred, but as a security boundary decision, not a scope cut: an unbounded plugin API is an unauditable attack surface. |

### 3.5 Swaps

| ID | Pri | Requirement |
|---|---|---|
| SW-1 | M | Quote two or more routes per swap across DEX/aggregator sources and show the best net-of-fee route. |
| SW-2 | M | Slippage control: user-set tolerance (default 0.5%, warn above 2%), plus a hard cap the app refuses to exceed silently. |
| SW-3 | M | Price-impact display, distinct from slippage, and a block on extreme impact until explicitly acknowledged. |
| SW-4 | M | Minimum-received (`amountOutMinimum`) enforced on-chain, never only in the UI. |
| SW-5 | M | Quote freshness: reject and re-quote if the user takes longer than the quote's validity window. |
| SW-6 | M | Exact-input and exact-output modes. |
| SW-7 | M | Approval handling: detect existing allowance, cap approvals to the swap amount by default, warn on unlimited. |
| SW-8 | M | Pre-sign screen shows: amount in, expected out, minimum out, slippage, price impact, route, network fees, and the router contract address. |
| SW-9 | S | MEV protection: route through a private mempool / MEV-aware RPC where available. |
| SW-10 | S | Cross-chain swaps via a bridge/aggregator integration, with the same quote discipline and an explicit bridge-risk disclosure. |
| SW-11 | S | Swap history with realised vs quoted amounts. |
| SW-12 | C | Limit orders via a limit-order DEX protocol. |
| SW-13 | C | DCA / recurring swaps. |

### 3.6 Backup and recovery

| ID | Pri | Requirement |
|---|---|---|
| B-1 | M | Reveal mnemonic only behind re-authentication and a deliberate multi-step flow, with a screenshot/blanking deterrent where the platform allows. |
| B-2 | M | Encrypted vault export/import (portable, Argon2id, version-tagged). |
| B-3 | M | Recovery verification: after onboarding, make the user re-enter specific words before they can receive funds. |
| B-4 | S | Per-chain secret QR backup (e.g. a chain-scoped export) so a single leak does not expose everything. |
| B-5 | C | Cloud backup of the *encrypted* vault to a user-chosen provider; never our servers. |

---

## 4. Non-functional requirements

### 4.1 Security (the ones that actually decide architecture)

| ID | Requirement |
|---|---|
| S-1 | Keys are generated and signed with in a single audited core library. No platform re-implements secp256k1/ed25519. |
| S-2 | The mnemonic never crosses a process boundary as plaintext more than once per unlock, and is zeroized after use. |
| S-3 | Every signature request is user-visible and decoded; blind signing is off by default and requires a per-session opt-in. |
| S-4 | No analytics or crash-report payload may contain an address, balance, mnemonic, or signed payload. |
| S-5 | Vault encryption uses Argon2id at OWASP minimum: m=47 MiB, t=1, p=1 (or m=19 MiB, t=2, p=1 on constrained devices). Parameters are stored with the vault and may be upgraded on unlock. |
| S-6 | Builds are reproducible and signed; dependency tree is pinned with a lockfile and audited in CI. |
| S-7 | Supply-chain: no postinstall scripts in production dependencies; a compromised CDN must not be able to change behaviour (no remote code execution surface). |

### 4.2 Privacy

| ID | Requirement |
|---|---|
| P-1 | Balance/history lookups do not leak the full address set to a single provider. Prefer per-chain providers and allow the user to run their own node. |
| P-2 | No phone number, email, or KYC in the default path. |
| P-3 | Address-book and contact data stay on-device. |
| P-4 | The extension must not read page content except through the declared provider injection. |

### 4.3 Performance and UX

| ID | Requirement |
|---|---|
| X-1 | Cold start to usable wallet under 3 s on a mid-range phone. |
| X-2 | Send flow is ≤4 taps from asset view to confirmation. |
| X-3 | Balances render incrementally: native first, then tokens, then NFTs — never a blank screen waiting on 12 RPCs. |
| X-4 | Full keyboard navigation and screen-reader labels on all flows. |
| X-5 | Localization-ready from day one (string externalisation, RTL-safe layout, locale-aware number/date formatting). |
| X-6 | Works offline for reading cached balances; queues nothing that would sign while offline. |
| X-7 | Fiat values clearly marked with timestamp and source; never presented as an executable price. |

---

## 5. Trust model and threat boundaries

**Who can move funds?** Only a signature produced by the core library from a key
decrypted with the user's passphrase or biometric gate. There is no server-side
key, no custodial path, and no recovery agent.

**What we are explicitly defending against**

1. Malicious dapp requesting a signature the user does not understand → decoded
   confirmation screen, origin binding, per-chain permissions.
2. Compromised RPC returning fake balances or fees → cross-check fee ceilings,
   warn on anomalous fee, pin a default provider set per chain.
3. Clipboard/screen-capture malware at mnemonic reveal → re-auth gate, no
   auto-copy of the mnemonic, delay before the words appear.
4. Phishing site impersonating the wallet → origin display in the extension,
   no auto-approve, WalletConnect session names shown.
5. Spam-token "claim" scams → hidden by default, never auto-interacted with.
6. A single compromised dependency → no remote code, pinned lockfile, signed
   builds, no postinstall.

**What we are not defending against in v1:** a fully compromised OS with
keylogging and memory access (no software wallet can), and physical coercion
(beyond the optional duress vault).

---

## 6. Decisions taken

You chose **full scope**. The earlier open questions are resolved as follows;
the architecture doc carries the consequences.

1. **Platforms.** All four surfaces from one core: extension, desktop, iOS,
   Android. Order of *completion* is a scheduling detail, not a scope cut.
2. **Custody.** Self-custody only. Passkey mode (WebAuthn PRF gating a
   software seed) is the unlock UX; there is no custodian and no MPC service.
3. **Dapps.** Full WalletConnect v2 + injected provider at launch.
4. **Swaps.** In, as a first-class feature with the SW-1..SW-13 controls above.
5. **NFTs.** Full gallery: metadata, collections, and spam filtering.
6. **Fiat on-ramp.** In scope via third-party partner integration.
7. **Monetisation.** Integrity constraint: fees must never influence route
   ranking. If a route is worse for the user, it must not win because it pays
   us more. This is a hard requirement, not a preference.

Remaining inputs I still need (these are business facts, not technical choices):

- Which jurisdictions, and any sanctioned-region handling.
- Which fiat on-ramp partner(s), since that is a contract decision.
- Confirm the fee model, so the integrity constraint above can be encoded in
  the router and tested.

---

## 7. Definition of done for v1

- All **M** requirements in §3 met on all 13 tier-1 chains, including swaps
  (SW-1..SW-8) and dapp connectivity (D-1..D-4).
- Recovery from mnemonic verified on a clean install for every tier-1 chain.
- A third-party security review of the core crypto completed with no open criticals.
- Reproducible signed builds for each shipped platform.
- Documented, tested behaviour for: wrong-chain send, insufficient fee, spam token,
  rejected signature, stale quote, slippage breach, extreme price impact, and a
  route that is only best because it pays the wallet a fee (must be rejected).
