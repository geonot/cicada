# Changelog
- **[64]** (2026-12-01 23:14) task 20-4: Send dollars: recipient, amount, plan, confirm, sign, submit, track — Implemented Send dollars flow (recipient validation & paste/QR via Platf
- **[63]** (2026-12-01 22:37) task 20-3: Home: one USD balance with incremental load and offline cache — Implemented Home one-USD balance with per-network incremental loading (P
- **[62]** (2026-12-01 22:27) Route WalletProvider prefs through PlatformAdapter.prefs and scope backupVerified per wallet fingerprint
- **[61]** (2026-12-01 22:20) task 20-2: Onboarding: create/restore, backup verification, unlock — Implemented wallet onboarding (12/24-word create, restore with optional 
- **[60]** (2026-12-01 22:13) task 20-1: Scaffold ui/ (Vite+React+TS) and the CoreAdapter interface — Scaffolded ui/ (Vite 8, React 19, TypeScript strict, Vitest 5, ESLint 10
- **[55]** (2026-11-30 04:43) Readiness pass: MSRV 1.85 -> 1.87 (k256 0.14 deps need it; 1.85 no longer built), resolver falls back to MSRV-compatible versions, deny ignores RUSTSEC-2026-0620 (dalek AVX-512, nightly-only), clippy is_multiple_of fixes, build scripts executable, regenerated wasm binding
- **[54]** (2026-11-26 17:13) crates/cli: `cicada` reference client (init/restore/address/balance/request/send) over the sans-IO core and a 60-line ureq transport; verified live against public RPCs; deny allows ISC/CDLA-Permissive-2.0 for rustls
- **[52]** (2026-11-26 16:53) docs/CLIENT_API.md (versioning, error codes, sans-IO send flow, field contracts); bindings README covers chain access; Swift XCFramework + SwiftPM and Android library build scripts; CI apple/android packaging jobs
- **[51]** (2026-11-26 16:52) cargo-deny passes: ffi/wasm publish=false, unused licences pruned, RUSTSEC-2026-0387 ignored pending k256 0.14 upgrade (task 18-1)
- **[50]** (2026-11-26 16:50) Packaging + CI: @cicada/wallet npm package (typed JS wrapper, index.d.ts, runQueries transport, Node smoke test), scripts/bindings.sh, GitHub Actions (fmt/clippy/test, MSRV, wasm+smoke+tsc, bindings and fixture drift, cargo-deny), regenerated bindings
- **[49]** (2026-11-26 16:38) Sans-IO chain access (dollars::rpc): holdings queries/parsing, send preparation with nonce/fee/blockhash and caps, broadcast payloads; exposed via FFI + WASM
- **[48]** (2026-11-26 16:28) Machine-readable error codes (core Error::code, FFI Core{code}, WASM CicadaError.code), API_VERSION, errorCodes()
- **[44]** (2026-11-26 15:58) Second pass on network design: verified CCTP V2 deployments/domains, proof availability per chain, Tron/Solana unprovable, L2 header trust corrected, relayer fee made atomic, source-agnostic Shine design (docs/NETWORK.md, DOLLARS.md)
- **[43]** (2026-11-26 15:53) Dollars: frozen (USDC-blacklisted) holdings excluded from balance and sends; single "evm" rail expands to every EVM network; prove_balance proves blacklist bit and proxy implementation
- **[42]** (2026-11-26 12:30) Investigation: own chain vs public rails, proof-carrying Shine nodes; scripts/prove_balance.py verifies USDC balances from untrusted RPC via eth_getProof (docs/NETWORK.md)
- **[23]** (2026-11-26 09:51) Solana SPL token transfers (TransferChecked + idempotent ATA create, Token/Token-2022) verified byte-identical against @solana/spl-token; fuzz harness for parsers and signing requests; wasm rebuilt
- **[21]** (2026-11-26 02:17) Transaction signing for all 13 chains, byte-identical to official SDKs; single sign_transaction(chain, json) across core/FFI/WASM; reproducible fixture pipeline; wasm32 BOC panic fixed
- **[21]** (2026-11-26) Transaction signing for all 13 chains, each byte-identical to its official SDK

`Wallet::sign_transaction(chain, json, account, index) -> Signed { raw, id, signature }` is the
one signing entry point for every chain; FFI and WASM expose it unchanged.

- UTXO (`signing/utxo.rs`, replaces `bitcoin.rs`): BTC/LTC P2WPKH with witness serialization,
  DOGE legacy, BCH BIP143+FORKID. Destinations decode from bech32 v0/v1, base58check and
  cashaddr; wrong-network, unknown witness versions, dust, duplicate inputs, fee >= amount and
  inputs != outputs + fee are rejected. DOGE inputs must carry `prevTx`, which is hashed against
  `txid` and checked to pay this key at the claimed value, because a legacy signature does not
  commit to the amount
- SOL (compute budget optional), NEAR, Aptos, Stellar (memo text/id, createAccount), XRP
  (destination tag), Tron (TRX and TRC-20 with mandatory fee limit), Sui (multi-coin gas),
  TON (v4r2, state init on seqno 0, comment tails, full BOC serializer/parser with CRC32C)
- every request object rejects unknown fields; amounts must be positive and in range; self-sends
  are refused where the chain charges for them
- vectors: `scripts/fixtures` (bitcoinjs-lib, bitcore-lib-cash, @solana/web3.js, near-js, aptos
  ts-sdk, stellar-sdk, xrpl, tronweb, @mysten/sui, @ton/ton, ethers). `npm run build` there
  regenerates `crates/core/testdata` byte-identically

Bugs found while doing it:
- Tron addresses must hash the uncompressed key; tronweb's `computeAddress` on a compressed key
  yields a different, valid-looking address. The fixture was wrong, the core was right
- the BOC serializer indexed `usize::to_be_bytes()[8 - w..]`, which panics on wasm32 where usize
  is 4 bytes. Native tests passed; the WASM bundle crashed on every TON transaction until run in Node
- BOC parsing could overflow `count * offset` on hostile input; now checked

- **[17]** (2026-11-26 00:29) Core refactor: single Wallet type over FFI/WASM, JSON-RPC tx + EIP-712 signing verified against ethers, vault keeps BIP-39 passphrase and authenticates header, swap min-out from net output without overflow, EIP-55 parsing, strict SLIP-0010 paths
- **[17]** (2026-11-26) Core refactor: one `Wallet` type, JSON-RPC signing, vault and parsing fixes

Defects fixed:
- vault dropped the BIP-39 passphrase: `open` always reseeded with "", so a
  passphrase wallet reopened to different (empty) addresses. The vault now
  stores phrase + passphrase (format v2)
- vault header (KDF params, salt, nonce) was unauthenticated; it is now AEAD
  associated data, and hostile KDF params (e.g. 4 TiB m_cost) are refused
  before Argon2 allocates
- swap `amount_out_minimum` was computed from gross output, not net of fees,
  so slippage protection overstated what the user would receive; `amount *
  (10000 - bps)` saturated on large amounts, silently capping min-out
- EIP-712 only accepted a hand-built `Value` tree with no integer range checks,
  no fixed-size arrays (`T[n]`), and silently truncated over-long `bytesN`;
  replaced by a JSON `eth_signTypedData_v4` encoder with exact range checks
- EVM tx signing: legacy and 1559 only, no access lists, `value` capped at
  u128, `to: None` impossible through FFI; replaced by one `Transaction` that
  parses the JSON-RPC object, rejects conflicting/mixed-type fields and
  `maxPriorityFeePerGas > maxFeePerGas`
- `parse_ethereum` ignored EIP-55: a mistyped mixed-case address was accepted
- SLIP-0010 path parser accepted `m//0'` and leading-zero / `+` indices
- intermediate SLIP-0010 secrets and the bip39 seed copy were not zeroized

Shape: per-chain `match` duplicated in FFI and WASM is now `address::encode`;
FFI/WASM are thin wrappers over `cicada_core::Wallet`; one `Chain::path`; one
hash module; base32/base64/bech-style regrouping is one function. Vectors now
come from external fixtures (`testdata/evm.json`, `eip712.json`, generated by
ethers v6) plus SEP-0005 Stellar, Sui SDK and BIP-32/SLIP-0010 vector-1 depths.
Every chain is pinned to an exact address. Rust: ~1,780 fewer lines, 55 tests.

- **[15]** (2026-11-25 22:30) task 12: TON v4r2 address encoder — replaces the NEAR alias, plus a real NEAR derivation bug found behind it. Vectors cross-checked against @ton/ton and an independent Python implementation; wasm artifact rebuilt and exercised.
- **[15]** (2026-11-25) TON v4r2 address encoder (replaces NEAR alias); fix NEAR derivation

- crates/core/src/address.rs: real TON encoder — v4r2 contract account id from
  BOC cell hashing (data cell + state init, code hash `feb5ff68…`), then the
  36-byte user-friendly form with CRC16-XModem. Exposes `ton` (non-bounceable
  `UQ…`), `ton_bounceable` (`EQ…`) and `ton_raw` (`0:<hex>`)
- crates/ffi, crates/wasm: TON now routes to `address::ton` instead of the NEAR
  encoder. The wasm surface had no TON arm at all and returned "no encoder"
- crates/core/src/lib.rs: NEAR was missing from the `address_path` arm for
  chains without a receive index, so it fell through to `m/44'/397'/0'/0/0` and
  every NEAR call failed with "SLIP-0010 requires hardened segments". The TON
  placeholder masked this because nothing had ever called `address("near")`

Vectors for the TON encoder are independent of this crate: a from-scratch
Python SLIP-0010 + cell-hash implementation and the reference `@ton/ton`
`WalletContractV4` agree on all three (phrase, account) pairs, plus the
bounceable and testnet forms. Two pitfalls pinned by that work:
- the v4r2 `wallet_id` is 698983191 + workchain, not a seed-derived value
- the data cell's final byte is 0x40 (dict terminator at bit 321), not 0x80:
  a 321-bit cell pads to 41 bytes, so `bitsToPaddedBuffer` writes `0x40`

TON-native wallets use PBKDF2 with salt `TON default seed`, not BIP-39/SLIP-0010,
so a BIP-39 seed matches Ledger's TON app rather than a Tonkeeper phrase.
Documented on `address::ton`.

- **[12]** (2026-11-23 18:59) Bindings: UniFFI (Swift/Kotlin/Python/Ruby) + wasm-bindgen for MV3 extension

- crates/ffi: UniFFI surface, no raw private keys cross the boundary; chain ids
  are strings; unknown chains error rather than defaulting to Ethereum
- crates/ffi/tests/ffi_e2e.rs: 8 tests calling real exported functions,
  asserting the same addresses the core tests assert (incl. Solana, verified
  against an independent SLIP-0010 implementation)
- crates/wasm: wasm-bindgen surface for the MV3 service worker, with getrandom
  wired to crypto.getRandomValues (js feature)
- bindings/: generated python/kt/swift/rb/wasm outputs + README documenting both
  surfaces and the Tauri direct-link path

Defects found and fixed by running the bindings, not just compiling them:
- wasm `chain_id: u64` mapped to JS BigInt, so sign_eip1559(1,...) threw
  "Cannot convert 1 to a BigInt"; all numeric args are now decimal strings
- supported_chain_ids() returned hand-built JSON; JS got a string, not an array
- phrase held as plain String in both FFI surfaces -> not zeroized; now Zeroizing
- strip=true removed UniFFI metadata, breaking bindgen on release artifacts
- uniffi/cli was a hard dependency, pulling the whole codegen toolchain into
  every library build (4min -> 18s release link); now behind a `cli` feature
- address_path() dropped the hardened marker on the coin-type segment
  (m/44'/60/0' instead of m/44'/60'/0'), which derives a different key

76 tests pass workspace-wide; clippy clean; Python + WASM bindings executed
end to end against real artifacts.
- **[10]** (2026-11-23 18:30) Signing: RLP, EIP-155/1559, EIP-712, EIP-191, BIP-143

- rlp.rs: canonical RLP encoder (spec examples tested)
- signing/mod.rs: low-S ECDSA type, DER encoder with ASN.1 integer padding
- signing/evm.rs: legacy EIP-155 + typed EIP-1559 tx signing, personal_sign
  - EIP-155 official vector reproduced byte-for-byte
- signing/eip712.rs: full typed-data pipeline (encodeType/typeHash/structHash/domainSeparator)
  - EIP-712 Example.js reproduced exactly (typeHash, structHash, domainSeparator, signHash, r, s, v)
- signing/bitcoin.rs: BIP-143 preimage, sighash, P2WPKH signature, varint, scriptCode
  - BIP-143 P2WPKH vectors reproduced exactly

61 tests pass, clippy clean. Fixed a real EIP-712 bug: address is right-aligned
(left-padded) in 32 bytes while bytesN is left-aligned — using one pad for both
silently changed every hash involving an address.
- **[9]** (2026-11-23 18:23) Baseline: asset registry, chain registry, requirements/architecture docs, and verified Rust crypto core

- data/: 1500 top assets (coins.json/csv), 124-chain CAIP-2 registry, CoinGecko platform map
- scripts/: CoinGecko fetcher, registry builder, report generator
- docs/: REQUIREMENTS (full feature scope incl. swaps), ARCHITECTURE (Rust core + Tauri + MV3), generated asset inventory
- crates/core: BIP-39/32, SLIP-0010, 12 chain address encoders, Argon2id vault, swap guards. 37 tests pass, clippy clean.
