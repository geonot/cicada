# Cicada — Architecture and Stack Decision

Status: recommendation for review. Every version number and platform constraint
below was checked against a live registry, node, or vendor doc during research;
where a number is my judgement rather than a measured fact, it says so.

---

## 1. The decision in one page

**Build four surfaces from two codebases and one crypto core.**

| Surface | Shell | Why |
|---|---|---|
| Browser extension | Manifest V3 extension (Chrome/Edge 88+, Firefox 109+, Safari 15.4+) | Dapp connectivity is the reason a wallet exists in a browser; no substitute |
| Desktop (macOS/Win/Linux) | Tauri v2 | Native webview, no bundled Chromium to patch, signed installers |
| iOS | Tauri v2 mobile | Same UI, native shell, App Store distributable |
| Android | Tauri v2 mobile | Same UI, native shell, Play Store distributable |

**One core, in Rust**, compiled twice:

- `core/` → static library → **UniFFI** bindings for Tauri's Rust side (desktop + iOS + Android)
- `core/` → `wasm32-unknown-unknown` → consumed by the **extension** service worker

**One UI**, in React + TypeScript, shared by the Tauri app and the extension popup.
Platform differences live behind a thin adapter interface (storage, biometrics,
clipboard, deep links, provider injection).

### What I am explicitly *not* recommending

| Rejected | Why |
|---|---|
| **Electron** | Bundles its own Chromium (~100 MB+ per app). For a wallet that is a patch burden you own and a large attack surface you cannot justify, plus no mobile path. |
| **Three separate native apps** (Swift + Kotlin + Rust) | Best platform integration, but 3× the UI work and a real drift risk between what three teams think a "sign" means. Only correct with a large per-platform team. |
| **React Native only** | Fine for a mobile BTC wallet (Blue Wallet proves it), but this product needs desktop *and* a browser extension, which RN does not give you. |
| **Web-only PWA** | Cannot hold keys safely at rest, cannot be a WalletConnect/injected provider, iOS cripples it. |
| **Plugin/snap system in v1** | Unbounded attack surface. Defer. |

---

## 2. Why the stack question is really a crypto question

The 1,500-asset dataset collapses to **34 signing families** across 124 chains.
That is the entire cost of "supporting all the chains" — not the number of chains.

| Family | Curve | Assets covered | Chains |
|---|---|---:|---|
| secp256k1 / ECDSA | secp256k1 | **95.3%** by mcap | EVM (70), BTC-family (14), XRP, Cosmos (6), Tezos, Stacks, VeChain |
| ed25519 | ed25519 | **3.7%** | Solana, Stellar, Sui, Aptos, NEAR, TON, Cardano, Algorand, MultiversX, Waves, Nano, NEM, XRPL (alt) |
| others | mixed | **1.0%** | Monero (0.4%), plus BLS12-381 (Chia), Pallas (Mina), STARK (Starknet), RSA (Arweave) — all <0.1% each |
| sr25519 | sr25519 | small | Polkadot, Kusama |
| Monero | Ed25519 (CryptoNote) | small | Monero |
| others | BLS12-381 (Chia), Pallas (Mina), STARK (Starknet), RSA-4096 (Arweave), blake2b (Kaspa)… | <1% | 1 each |

**Consequence:** two curve implementations (secp256k1 + ed25519) carry almost the
whole product. Everything else is incremental. This is why the core should be
written **once** — the marginal cost of chain #60 is a derivation path and an
address encoder, not a new crypto stack.

This is the single strongest argument for a shared Rust core over
per-platform reimplementation: a derivation bug on one platform means funds
restored on another platform land on a different address. That is the failure
mode you cannot recover from.

---

## 3. Core design (Rust)

### 3.1 Crate layout

```
crates/core/src/
  lib.rs          Chain (13), curve, SLIP-44, BIP-44/84/86 paths
  seed.rs         BIP-39 (variable-length seed, zeroizing)
  derivation.rs   BIP-32 secp256k1, SLIP-0010 ed25519 (hardened only, strict paths)
  address.rs      encode/decode per chain, incl. bech32m taproot and script -> address
  hash.rs num.rs  digests, BIP-340 tagged hash; strict JSON number parsing
  rlp.rs          RLP for EVM
  vault.rs        Argon2id + XChaCha20-Poly1305, header authenticated as AAD
  swap.rs         quote safety guards (no networking)
  wallet.rs       Wallet: the only type the bindings wrap
  validate.rs     per-chain address validation + normalisation (T-2), XRPL X-addresses
  review.rs       decoded EVM tx / EIP-712 / personal_sign review with risk flags (D-3, S-3, SW-7)
  accounts.rs     imported private keys and watch-only addresses/xpubs (K-6, K-9), sealed in the vault
  dollars/        USD balance over verified stablecoins, peer-send planner, EIP-3009 gasless, signed pay requests (docs/DOLLARS.md)
  signing/
    utxo.rs       BTC/LTC P2WPKH, BTC P2TR key path, DOGE legacy, BCH FORKID; fee-rate guards
    taproot.rs    BIP-341 TapTweak + BIP-340 Schnorr
    psbt.rs       BIP-174 v0 parse/sign/finalize/extract
    evm.rs eip712.rs   EIP-155/1559 tx, EIP-191, EIP-712
    solana.rs     SOL transfer, SPL Token / Token-2022 TransferChecked + ATA create
    ton.rs        wallet v4r2, BOC ser/de, TON transfer, TEP-74 jetton transfer
    tron.rs xrp.rs stellar.rs near.rs aptos.rs sui.rs
crates/ffi/       UniFFI proc-macro surface (WalletSession)
crates/wasm/      wasm-bindgen surface (WasmWallet)
fuzz/             cargo-fuzz targets: parsers, vault, requests
```

### 3.2 Dependencies actually used

| Crate | Version | Role |
|---|---|---|
| `k256` | 0.13 (`ecdsa`, `schnorr`) | secp256k1 ECDSA (RFC 6979, low-s) and BIP-340. Pure Rust: no C toolchain for iOS/Android/WASM. |
| `ed25519-dalek` | 2 | Solana, Stellar, Sui, Aptos, NEAR, TON. |
| `bip32` / `bip39` | 0.5 / 2 | secp256k1 derivation; mnemonic wordlist and checksum. |
| `argon2`, `chacha20poly1305` | 0.5 / 0.10 | vault KDF and AEAD. |
| `bech32`, `bs58` | 0.11 / 0.5 | segwit v0/v1 and base58 encodings. |
| `sha2`, `sha3`, `blake2`, `ripemd`, `hmac` | — | the digests each chain needs. |
| `zeroize`, `serde_json`, `thiserror` | — | memory wipe, request JSON, errors. |
| `uniffi` / `wasm-bindgen` | — | binding generation only (in `crates/ffi`, `crates/wasm`). |

The original plan named `alloy`, `bitcoin`, and `bdk_chain`. The transaction encoders, including
the PSBT handling, were written in-tree instead, keeping the dependency tree and the WASM bundle
small. The trade-off is covered by three checks. Every encoder is compared byte-for-byte with the
official SDK's output (`scripts/fixtures`, `npm run build` regenerates `crates/core/testdata`).
Each one has rejection tests for malformed or unsafe requests, and every parser is fuzzed.
Coin selection and fee estimation are still out of scope. The caller supplies the inputs and the
fee, and the core validates them.

### 3.3 The crypto boundary

Tauri links `cicada_core::Wallet` directly. UniFFI (`WalletSession`) serves native hosts and
wasm-bindgen (`WasmWallet`) serves the extension. All three expose the same surface:

```
generate(words) | restore(phrase, passphrase) | open(vault, passphrase)  -> Wallet
seal(passphrase)                                     -> vault bytes
address(chain, account, index) | taproot_address(account, change, index)
sign_transaction(chain, tx_json, account, index)     -> {raw, id, signature?, vsize?}
sign_psbt(psbt_bytes)                                -> {psbt, signed_inputs, fee, outputs[{address, value, change}], tx?}
personal_sign(message, ...) | sign_typed_data(json, ...) -> r||s||v
validate_address(chain, s)                           -> {normalized, kind, tag?}
review_evm_transaction | review_typed_data | review_personal_message -> {action, details, flags}
evm_replacement(tx, cancel, fees?)                   -> replacement tx (same nonce, fees +10%)
import_private_key | add_watch_only | accounts | remove_account | account_address | sign_with_account
```

No private key crosses the boundary in either direction. Requests are JSON, and unknown fields,
lossy or ambiguous numbers, and out-of-range values are rejected rather than coerced. Digests
(EIP-712, sighashes) are always computed in Rust and never accepted from the caller.

Guards enforced in the core, not the UI:

- **UTXO** — inputs = outputs + fee exactly; dust limits; fee < amount sent; fee ≥ 1 sat/vB and
  ≤ a per-chain cap computed from the real signed vsize; DOGE needs `prevTx` because legacy
  sighashes do not commit to amounts.
- **PSBT** — signs only inputs whose BIP-32/taproot derivation matches this wallet's fingerprint,
  pubkey *and* the prevout script. Segwit v0 inputs need the full previous transaction (the
  input-amount fee attack); witness and full UTXOs must agree and hash to the txid. Only
  SIGHASH_ALL / DEFAULT. Change is reported per output so the UI can show what actually leaves.
- **Account chains** — refuse sends to program/system ids and self-sends where meaningless.
  Solana SPL tokens only use SPL Token or Token-2022, and TON jetton `forwardTonAmount` must be
  less than the attached TON amount.
- **EVM** — gas limit 21k..30M; chainId 0 refused; max network fee above 10 native units refused
  unless the request sets `allowHighFee`. Token transfers (`token: {standard, ...}`) build their own
  calldata and may not also send value. Replacements keep the nonce and raise every fee field ≥10%.
- **XRPL** — issued currencies and TrustSet, X-address destinations whose embedded tag may not
  conflict with `destinationTag`; testnet X-addresses refused.
- **Imported / watch-only** — uncompressed or wrong-network WIF refused; keypair formats must match
  their public half; xprv refused for watch-only; watch-only accounts can never sign.
- **Vault** — the header (including KDF params) is AEAD-authenticated. Params are bounded
  (m ≤ 256 MiB, t ≤ 16, p ≤ 8) before Argon2 runs, so an imported blob cannot stall the device.

---

## 4. Platform-specific constraints that shaped the design

These are the findings that changed the architecture, not background reading.

### 4.1 Vault encryption

Argon2id, at OWASP's stated minimums (verified from the OWASP Password Storage
cheat sheet): `m=47104 KiB, t=1, p=1`, or `m=19456, t=2, p=1` on constrained
devices. Parameters are stored in the vault header so they can be raised on a
future unlock without breaking old vaults.

### 4.2 The mobile hardware-key problem — most important finding

**Neither Apple's Secure Enclave nor Android StrongBox can hold a secp256k1 key.**
They support **P-256** (StrongBox explicitly lists `ECDSA, ECDH P-256`). Bitcoin,
Ethereum, XRP, and every EVM chain use secp256k1. So the headline "keys in the
secure element" story is *false* for essentially every chain we support.

Two viable designs:

1. **Passkey-gated software key (recommended).** The seed lives encrypted in
   software. A WebAuthn credential with the **PRF extension** derives a
   hardware-bound key that wraps the seed's encryption key. The seed never
   decrypts without a biometric/device-presence check performed by the secure
   element. Hardware-backed *gate*, software *key*. Works for every chain.
   (WebAuthn PRF is usable at both registration and authentication — confirmed
   from MDN.)
2. **P-256 smart-account signer (EVM only).** A passkey signs for an
   ERC-4337/7702 smart account, so the key genuinely lives in the enclave — but
   only on EVM, and it is an account contract rather than an EOA. Great for a
   mainstream "no seed phrase" mode; does nothing for BTC.

Recommendation: implement (1) as the universal mobile unlock, and offer (2) as an
optional EVM "passkey account" mode later.

### 4.3 Browser extension: Manifest V3 realities

Verified from MDN browser-compat-data and Chrome's extension docs:

- MV3 **service workers are supported in Chrome 88+, Safari 15.4+, and are *not*
  supported in Firefox** (`background.service_worker: false`). Firefox needs
  `background.scripts` (MV2-style) — so the extension needs a build variant, not
  a different codebase.
- Chrome **terminates an idle service worker after 30 seconds**. Every "wallet is
  now doing something in the background" assumption must survive a restart. This
  is why secrets must never live in service-worker global scope, and why the vault
  is unlocked per-interaction on the extension (a popup-scoped session), not held
  open in the worker.
- WASM is permitted under MV3 but requires `'wasm-unsafe-eval'` in the
  `extension_pages` CSP. Because that CSP line is a real (if small) loosening, the
  extension build sets it explicitly and nothing else in the extension may use
  `eval` or remote code.
- `background.type: "module"` needs Chrome 92+/Firefox 112+/Safari 16.4+ — fine for
  a modern-only target.
- **Manifest V3 baseline** (from MDN compat data, MV3-only `action` /
  `host_permissions` keys): Chrome 88, Firefox 109, Safari 15.4. Use those as the
  build's minimum targets.

**Fallback if WASM in MV3 proves painful:** `@noble/curves` 2.4.0 and
`@noble/hashes` 2.4.0 are pure TypeScript with **zero WASM files** (verified by
inspecting the published tarball). Switching the extension to noble would mean a
second implementation of the crypto — acceptable *only* if CI runs the same
BIP-32/39/44, SLIP-0010, EIP-55 and per-chain address test vectors against both.
I would still start with the shared WASM core.

### 4.4 Dapp connectivity standards worth adopting at launch

Confirmed status from the EIP/ERC repositories:

| Standard | Status | Use |
|---|---|---|
| EIP-1193 + EIP-6963 | Final | Provider injection and multi-wallet discovery (no more `window.ethereum` fights) |
| EIP-712 | Final | Typed-data signing, rendered human-readably |
| EIP-5792 | Final | `wallet_sendCalls` batched calls |
| EIP-7702 | Final (Core) | Display when an EOA has delegated code; do not sign authorizations blindly |
| ERC-4337 / 1271 / 6492 | Final | Smart-account and counterfactual signature validation when we add passkey mode |
| ERC-7579 | **Draft** | Modular smart accounts — do not build on it yet |
| CAIP-2 / CAIP-25 | Final / **Review** | Chain ids (we already key everything on CAIP-2); session scoping is still a draft, so pin a version |

CAIP-25 being only in Review is why the WalletConnect integration should treat
session/namespace negotiation as a versioned, replaceable adapter.

---

## 5. Data and RPC strategy

The wallet must not depend on a single provider seeing every address.

```
             ┌── per-chain RPC pool (user-overridable)
 UI ── data ─┤
             ├── indexer (history, NFTs, token discovery)
             └── price feed (CoinGecko)  ← attribution required
```

- **Chain metadata** comes from `data/chains.json`, keyed by CAIP-2. This is the
  single source of truth for the app, the backend, and any WalletConnect session.
- **Balances**: native first via RPC, tokens via multicall (EVM), program accounts
  (Solana), trust lines (XRPL). Render incrementally — never block the screen on 12
  RPCs.
- **History / NFTs / token discovery** need an indexer per ecosystem. This is the
  largest ongoing operational cost and the most under-estimated part of a wallet.
  Budget for it explicitly; do not try to derive NFT collections from raw RPC.
- **Prices**: CoinGecko. Note the licensing requirement — commercial plans require
  the visible attribution "Data provided by CoinGecko" with a link. Build the
  attribution into the UI from day one rather than retrofitting it.
- **Privacy**: default to per-chain providers and allow a custom node per chain.
  Never send the full account set to one endpoint in one request.

---

## 6. Repository layout

What exists today (verified on disk) vs. what is planned:

```
cicada/
  Cargo.toml            workspace root
  crates/core/          BUILT — see §3.1
    testdata/           SDK-generated fixtures: bip39, evm, eip712, utxo, account, psbt
    tests/vectors.rs    spec vectors + fixture equality + rejection suites
  crates/ffi/           BUILT — UniFFI surface + end-to-end tests
  crates/wasm/          BUILT — wasm-bindgen surface
  fuzz/                 BUILT — parsers, vault, requests targets
  data/                 BUILT — coins.json, chains.json, cg_platform_map.json (generated)
  scripts/              BUILT — registry scripts; fixtures/ (Node, official SDKs)
  docs/                 BUILT — REQUIREMENTS.md, ARCHITECTURE.md, ASSET_INVENTORY.md
  bindings/             BUILT — generated Swift, Kotlin, Python, Ruby, wasm (see bindings/README.md)
  ui/                   PLANNED — React + TS, adapters/ for platform differences
  apps/
    extension/          PLANNED — MV3 variants (chrome/edge/firefox/safari)
    desktop/            PLANNED — Tauri v2
    mobile/             PLANNED — Tauri v2 (iOS, Android)
  services/
    indexer/            PLANNED — history, NFTs, token discovery
    swap/               PLANNED — quote aggregation across DEX sources
```

`bindings/` is generated output. If a human has to edit it, the core API is wrong.

### 6.1 Swap layer: what is built and where the rest goes

`crates/core/src/swap.rs` owns *safety*, not transaction building:

- `Route` / `QuoteRequest` / `SwapPlan` / `Warning` types
- `amount_out_minimum()` — the on-chain `amountOutMinimum`, floor-rounded
- `price_impact_bps()` — impact, kept distinct from slippage
- `rank_routes()` — ranks on net user output only
- `build_plan()` — refuses stale quotes, extreme impact, slippage above the cap

Deliberately **not** in the core: HTTP clients, DEX SDKs, contract ABIs for
routers. Those belong in `services/swap/` (quoting) so a provider outage or a
compromised third-party SDK cannot touch key material. The core consumes plain
numbers and returns a validated plan.

The fee-integrity rule (fees never influence ranking) is encoded as a test, so a
future "make swaps more profitable" change fails CI rather than shipping.

### 6.2 Test coverage today

108 tests (65 core unit, 34 vector/fixture, 7 FFI end-to-end, 2 CLI), all passing; `cargo clippy`,
`cargo fmt` and `cargo deny` clean; MSRV 1.87. The WASM bundle is additionally run in Node against the same fixtures, because
native tests do not catch 32-bit `usize` bugs.

| Area | Reference it must match |
|---|---|
| BIP-39 / BIP-32 / SLIP-0010 | official vectors |
| Addresses (13 chains + BIP-86) | exact strings, cross-checked against an independent implementation |
| EVM tx, ERC-20/721/1155 calldata, EIP-191, EIP-712 | ethers v6 |
| XRPL issued currency, TrustSet, X-address | xrpl.js, ripple-address-codec |
| Imported keys, xpub/ypub/zpub watch-only | each chain's SDK, bitcoinjs bip32 |
| BTC/LTC/DOGE/BCH incl. P2TR, vsize | bitcoinjs-lib, bitcore-lib-cash |
| PSBT sign/finalize/extract | bitcoinjs-lib `Psbt` |
| SOL + SPL, NEAR, APT, XLM, XRP, TRX (+TRC-20), SUI, TON (+jettons) | each chain's official SDK |
| Vault | roundtrip, every-byte tamper, KDF bounds, version |
| Swaps | fee-integrity invariant, min-out math, impact blocks, staleness |

Not yet in the core: coin selection and fee estimation (the caller supplies these), taproot
script-path spends, PSBT v2, EVM transaction types other than legacy and 1559.

---

## 7. Build and release

- **Reproducible builds** for every shipped artifact; the core is the same source
  for all four surfaces, so a signature over the core hash covers all of them.
- **Extension**: separate manifests per browser, but one bundle. Code review is
  stricter for extensions — keep the permission list minimal (`storage`,
  plus host permissions per chain rather than `<all_urls>`).
- **Desktop/mobile**: Tauri signed installers; notarisation for macOS, Play App
  Signing for Android, App Store provisioning for iOS.
- **CI**: cargo audit + npm audit + lockfile pinning + no postinstall scripts in
  production deps. Run the shared crypto test vectors on every platform build.

---

## 8. Risks, and what would change this decision

| Risk | Mitigation | Would change the decision if… |
|---|---|---|
| Rust learning curve slows feature work | UI is TS; only core contributors need Rust | the team is TS-only and cannot staff a Rust owner → fall back to a noble-based TS core, accept weaker zeroization |
| WASM in MV3 is rejected or slow | noble fallback with shared test vectors | store review rejects `wasm-unsafe-eval` → switch the extension to noble |
| Indexer cost/complexity | Start with one provider per ecosystem; cache aggressively | multi-ecosystem indexing dominates → consider a hosted indexer vendor |
| Tauri mobile maturity | Tauri v2 is stable and supports iOS/Android | a blocking native API gap appears → that platform moves to native shell calling the same UniFFI core (core is unaffected) |
| Hardware-key story overstated | Passkey-PRF gate (§4.2) is the honest design | product insists on enclave-resident keys → EVM-only passkey smart accounts |

The one thing that does **not** change: the Rust core. Every fallback above keeps
the core or swaps it wholesale — nothing encourages a per-platform crypto
reimplementation, because divergent derivation is how wallets lose user funds.

---

## 9. Recommended first milestone (vertical slice)

Prove the architecture on the narrowest slice that exercises every hard part:

1. Rust core: BIP-39/32/84, secp256k1 + ed25519, Ethereum + Bitcoin address
   derivation, sign an EIP-1559 tx and a PSBT. Test vectors in CI.
2. Argon2id vault + UniFFI bindings + WASM build.
3. Tauri desktop app that can create a wallet, show an ETH and BTC balance, and
   send on a testnet.
4. MV3 extension that shares the same core via WASM and does `eth_requestAccounts`
   + one signature through EIP-6963.

If that slice ships, the remaining 122 chains and 33 families are repetition of a
known pattern. If it does not, better to find out before building the long tail.
