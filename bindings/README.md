# Bindings

Generated output. Never edit by hand; if a binding needs a change, the core API is wrong.

| Host | Crate | Object |
|---|---|---|
| Swift, Kotlin, Python, Ruby | `crates/ffi` (UniFFI) | `WalletSession` |
| MV3 extension service worker | `crates/wasm` (wasm-bindgen) | `WasmWallet` |
| Tauri desktop/mobile | none — links `cicada_core::Wallet` directly | `Wallet` |

All three wrap the same `cicada_core::Wallet`, so they share one surface:

| Operation | UniFFI | WASM |
|---|---|---|
| new / restore / unlock | `generate(words)`, `restore(phrase, passphrase)`, `open(vault, passphrase)` | same |
| lock | `seal(passphrase) -> bytes` (Argon2id OWASP) | `seal` (Argon2id mobile) |
| backup | `export_mnemonic()` | `mnemonic()` |
| address | `address(chain_id, account, index)` | same |
| any chain tx | `sign_transaction(chain_id, tx_json, account, index) -> {raw, id, signature?, vsize?}` | `signTransaction` |
| taproot address | `taproot_address(account, change, index)` (BIP-86) | `taprootAddress` |
| PSBT | `sign_psbt(bytes) -> {psbt, signed_inputs, fee, outputs, transaction?}` | `signPsbt` (fee as string, `outputsJson`) |
| validate address | `validate_address(chain_id, address) -> {normalized, kind, tag?}` (free function) | `validateAddress` -> JSON |
| review before signing | `review_evm_transaction(tx_json, account, index)`, free `review_typed_data(json, expected_chain_id?, now)`, `review_personal_message(bytes)` -> `{action, details, flags}` JSON | `reviewEvmTransaction`, `reviewTypedData`, `reviewPersonalMessage` |
| speed-up / cancel | `evm_replacement(tx_json, cancel, fees_json?, account, index) -> tx_json` | `evmReplacement` |
| imported / watch-only | `import_private_key(chain, key, label)`, `add_watch_only(chain, address_or_xpub, label)`, `accounts()`, `remove_account(id)`, `account_address(id, change, index)`, `sign_with_account(id, tx_json)` | camelCase; accounts as JSON |

| dollars | free `dollar_tokens()`, `parse_usd(s)`, `dollar_balance(holdings_json)`, `plan_send(holdings, rails, amount, gas_networks)`, `read_pay_request(uri, now)`; session `sign_usd_authorization(req_json, now, account, index)`, `create_pay_request(spec_json, account, index)` | `dollarTokens`, `parseUsd`, `dollarBalance`, `planSend`, `readPayRequest`, `signUsdAuthorization`, `createPayRequest` |

| chain access (sans-IO) | free `holdings_queries(addresses_json)`, `holdings_from_responses(responses_json)`, `prepare_queries(plan_json, addresses_json)`, `prepare_send(plan_json, addresses_json, responses_json, now)`, `broadcast_query(network, raw)`, `broadcast_result(network, response_json) -> txid` | `holdingsQueries`, `holdingsFromResponses`, `prepareQueries`, `prepareSend`, `broadcastQuery`, `broadcastResult` |
| contract | `api_version()`, `core_version()`, `error_codes()`; errors carry `code` | `apiVersion()`, `version()`, `errorCodes()`; thrown `CicadaError` with `.code` |

The full client contract, including the send flow and every error code, is `docs/CLIENT_API.md`.
JS apps should use `packages/wasm` (`@cicada/wallet`), which parses JSON and types everything.

| balance proof | free `prove_dollar_balance(token, holder, header_json, proof_json, trusted_block_hash?)` -> JSON `{units, usd, blacklisted, implementation, block, blockHash, headerTrusted}` | `proveDollarBalance` |

The dollar model is described in `docs/DOLLARS.md`. The proof model is in `docs/NETWORK.md`.
Without `trusted_block_hash`, a proof only shows that the balance is consistent with a header
the node chose (`headerTrusted: false`). Show such a balance as unconfirmed until a light client
or a quorum supplies the trusted hash.

Imported and watch-only accounts live inside the sealed vault, so call `seal` after changing them.
`WalletSession` is internally locked; `WasmWallet` methods that add or remove accounts take `&mut self`.
Review flags are the contract with the UI: `unlimited-approval`, `approval-for-all`, `blind-signing`,
`permit`, `expired`, `long-expiry`, `chain-mismatch`, `transfer-from-other`, `zero-address-recipient`,
`contract-deployment` and the others in `crates/core/src/review.rs`. Any flag present should be shown
to the user before signing.
| EIP-191 | `personal_sign(message, account, index) -> r‖s‖v` | `personalSign` |
| EIP-712 | `sign_typed_data(typed_json, account, index) -> r‖s‖v` | `signTypedData` |
| chains | `supported_chains()` | `supportedChains()` |

Transactions and typed data cross the boundary as JSON. EVM takes the `eth_sendTransaction` params
object, typed data the `eth_signTypedData_v4` payload; every other chain takes a small transfer object
(see `crates/core/testdata/{utxo,account}.json` for one working example per chain). `id` is the hash
explorers index; Sui returns the serialized signature separately because it is submitted alongside
the transaction bytes. Numbers may be JSON numbers,
decimal strings or `0x` hex; anything lossy, negative, out of range or ambiguous is rejected
rather than coerced. The typed-data hash is computed in Rust, never trusted from the caller.

No raw private key crosses either boundary in either direction. The vault stores the BIP-39
passphrase alongside the phrase, so a passphrase wallet reopens to the same addresses.

## Regenerate

```sh
sh scripts/bindings.sh
```

CI regenerates and fails on any diff, so commit the output with the Rust change.

`profile.release` must not set `strip = true`: it removes the UniFFI metadata bindgen reads.
Strip the packaged app instead.

## Browser notes

MV3 service workers die after ~30 s idle: keep the sealed vault in `chrome.storage`, `open` per
interaction, and call `.free()` when done. `getrandom` uses `crypto.getRandomValues` via its `js`
feature; without it the first `generate` panics in the browser and never in `cargo test`.
