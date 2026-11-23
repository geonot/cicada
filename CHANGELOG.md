# Changelog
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
