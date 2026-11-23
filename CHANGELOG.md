# Changelog
- **[9]** (2026-11-23 18:23) Baseline: asset registry, chain registry, requirements/architecture docs, and verified Rust crypto core

- data/: 1500 top assets (coins.json/csv), 124-chain CAIP-2 registry, CoinGecko platform map
- scripts/: CoinGecko fetcher, registry builder, report generator
- docs/: REQUIREMENTS (full feature scope incl. swaps), ARCHITECTURE (Rust core + Tauri + MV3), generated asset inventory
- crates/core: BIP-39/32, SLIP-0010, 12 chain address encoders, Argon2id vault, swap guards. 37 tests pass, clippy clean.
