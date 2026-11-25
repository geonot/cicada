# Changelog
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
