# Bindings

Two FFI surfaces over the same `cicada-core`, for different hosts.

```
                    ┌──────────────────────┐
                    │   crates/core        │  one implementation of
                    │  keys · addresses ·  │  every key/address/signing
                    │  signing · vault     │  operation
                    └──────────┬───────────┘
                               │
             ┌─────────────────┴─────────────────┐
             │                                   │
   ┌─────────▼──────────┐            ┌───────────▼──────────┐
   │   crates/ffi       │            │   crates/wasm        │
   │   UniFFI           │            │   wasm-bindgen       │
   └─────────┬──────────┘            └───────────┬──────────┘
             │                                   │
   ┌─────────┴──────────┐                    ┌───▼─────────────┐
   │ Swift  (iOS/macOS) │                    │ MV3 extension   │
   │ Kotlin (Android)   │                    │ service worker  │
   │ Python (tooling)   │                    │                 │
   └────────────────────┘                    └─────────────────┘
```

The Tauri desktop/iOS/Android apps do **not** go through either: they link
`cicada-core` directly as a Rust dependency and call it in-process. The FFI
surfaces exist for hosts that cannot link Rust.

---

## crates/ffi — UniFFI

Build:

```sh
cargo build -p cicada-ffi --release
```

That produces `libcicada_ffi.{so,dylib,dll}` plus a static lib for iOS.

Generate host bindings with the crate's own bindgen binary (no external CLI
version to drift out of sync):

```sh
cargo run -p cicada-ffi --bin uniffi-bindgen -- \
    generate --library target/release/libcicada_ffi.so \
    --language kotlin --out-dir bindings/kotlin
```

Swap `--language` for `swift`, `python` or `ruby`.

### API surface

| Call | Purpose |
|---|---|
| `supported_chains() -> [ChainInfo]` | Enumerate derivable chains |
| `create_wallet(word_count) -> WalletSession` | New mnemonic (12/15/18/21/24) |
| `restore_wallet(phrase, passphrase) -> WalletSession` | Restore from seed |
| `session.address(chain, account, index)` | Derive an address |
| `session.export_mnemonic()` | Explicit backup only |
| `sign_eip1559(...)` / `sign_legacy(...)` | EVM transactions |
| `personal_sign(session, message, ...)` | EIP-191 |
| `seal_session(session, passphrase) -> bytes` | Encrypt to a vault blob |
| `open_vault(blob, passphrase) -> WalletSession` | Unlock a vault blob |

### Rules the surface enforces

- **No raw private key crosses the boundary, in either direction.** Keys are
  derived inside the core from the held seed. There is deliberately no
  `import_private_key`, because a host-language string holding a key is a key
  that cannot be reliably zeroized.
- `export_mnemonic` is the single exception and exists because a wallet with no
  backup path is not a wallet. Gate it behind re-authentication in the UI.
- Unknown chain ids are an **error**, never a default. A silent fallback to
  Ethereum is a wrong-chain send, which is unrecoverable.
- Integers arrive as decimal strings, not `u64`/`u128`: Kotlin's `Long` is
  signed 64-bit and JS numbers lose precision above 2^53, so wei values must
  travel as strings.

### Verified

`crates/ffi/tests/ffi_e2e.rs` calls the real exported functions and asserts the
same addresses the core tests assert — ETH, BTC, LTC, TRX, XRP, DOGE, SOL — plus
vault round-trip, wrong-passphrase rejection, and the EIP-1559 signing path.
8 tests, all passing. The generated Python module was also loaded and executed
against `libcicada_ffi.so`, producing identical addresses.

---

## crates/wasm — wasm-bindgen

Build:

```sh
cargo build -p cicada-wasm --target wasm32-unknown-unknown --release
```

Then run the bindgen CLI **matching the `wasm-bindgen` crate version**:

```sh
wasm-bindgen --target web \
    --out-dir apps/extension/pkg \
    target/wasm32-unknown-unknown/release/cicada_wasm.wasm
```

### Why this is not just "the same API in JS"

Two browser realities drove the design:

1. **MV3 service workers are terminated after ~30 s idle** (Chrome). A session
   must never be assumed to persist in worker global scope. The `WasmWallet`
   object is therefore cheap to rebuild: the JS side keeps the *sealed* vault
   and re-opens it per interaction, rather than holding an unlocked wallet in
   memory across an idle gap.
2. **`getrandom` cannot find entropy on `wasm32-unknown-unknown`.** It is wired
   to `crypto.getRandomValues` via the `js` feature in `Cargo.toml`. Without
   that the crate panics the first time a mnemonic is generated — a failure
   that only appears in the browser, never in `cargo test`.

### Loading in the service worker

```js
import init, { WasmWallet, supported_chain_ids } from './pkg/cicada_wasm.js';

await init();                       // instantiate the module once per worker

// Unlock per interaction, not once per session:
const vault = await getSealedVault();          // Uint8Array from chrome.storage
const wallet = WasmWallet.open(vault, passphrase);

const address = wallet.address('eth', 0, 0);
const rawTx   = wallet.sign_eip1559(
  1, '0', '1000000000', '20000000000', '21000',
  '0x3535...3535', '0', '', 0, 0,
);
wallet.free();                     // free the WASM object explicitly
```

`wasm-bindgen` objects are not garbage-collected by JS; call `.free()`.

### Verified

The wasm32 build compiles, and the export table was parsed from the binary —
all wallet methods present (`wasmwallet_create`, `_restore`, `_address`,
`_seal`, `_open`, `_personal_sign`, `_sign_digest`, `_sign_eip1559`,
`_sign_legacy`, plus `supported_chain_ids` and `version`). Names are
hash-mangled by wasm-bindgen, which is expected.

---

## Tauri (desktop, iOS, Android) — no binding layer

Tauri apps are Rust, so they use `cicada-core` directly:

```rust
use cicada_core::{Chain, derivation, address};

#[tauri::command]
fn derive_address(account: u32, chain_id: String) -> Result<String, String> {
    let c = Chain::from_id(&chain_id).ok_or("unknown chain")?;
    let key = derivation::derive_secp(&seed, &c.address_path(account, 0))
        .map_err(|e| e.to_string())?;
    Ok(address::ethereum(&key))
}
```

Described in `docs/ARCHITECTURE.md` §3.3.

---

## Regenerating everything

```sh
cargo build -p cicada-ffi --release
for lang in kotlin swift python ruby; do
  cargo run -p cicada-ffi --bin uniffi-bindgen -- \
    generate --library target/release/libcicada_ffi.so \
    --language $lang --out-dir bindings/$lang
done

cargo build -p cicada-wasm --target wasm32-unknown-unknown --release
```

`bindings/` is generated output. If a human has to edit it, the core API is
wrong.
