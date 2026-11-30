# Client API (API_VERSION 1)

Every client (iOS, Android, desktop, extension, web) talks to the same Rust core. The core does no
I/O: it builds requests, parses responses, plans and signs. A client supplies only key storage, an
HTTP transport and UI.

| Host | Package | Entry |
|---|---|---|
| Browser, MV3 extension, Node | `packages/wasm` (`@cicada/wallet`) | `initialize()`, `Wallet`, free functions; typed in `index.d.ts` |
| Swift, Kotlin, Python, Ruby | `crates/ffi` via UniFFI (`bindings/`) | `WalletSession`, free functions in snake_case |
| Tauri | `cicada_core` directly | `Wallet`, `dollars::{api,rpc}` |

The FFI layer passes structured data as JSON strings; `@cicada/wallet` parses them for you. Field
names below are the JSON names and are identical on every host.

`crates/cli` (`cicada`) is the reference client: `init`, `restore`, `address`, `balance`, `request`,
`send` in ~450 lines, using only the public core API plus a 60-line HTTP transport
(`crates/cli/src/transport.rs`). Port that file and `send()` to get a working client on a new host.

## Versioning

`apiVersion()` / `api_version()` returns `API_VERSION` from `crates/core/src/lib.rs`. It changes only
when a function signature, JSON field or error code changes incompatibly. `@cicada/wallet` refuses to
initialise against a wasm build with a different value. `version()` / `core_version()` is the crate
version and changes on every release.

## Errors

Every failure carries a stable `code` and a human `message`. Branch on `code`, show `message`.

| code | meaning |
|---|---|
| `mnemonic` | recovery phrase is invalid |
| `derivation_path` | malformed derivation path |
| `invalid_private_key` | imported key is not a valid scalar |
| `invalid_address` | address fails checksum, network or length |
| `invalid_input` | anything else the caller supplied is wrong (amount, field, range, expiry) |
| `vault_corrupt` | vault bytes are truncated or tampered |
| `vault_version` | vault was written by a newer format |
| `bad_passphrase` | wrong vault passphrase |
| `rejected` | a policy check or the network refused (swap guard, gas cap, RPC error, broadcast refusal) |
| `crypto` | internal cryptographic failure; report it |
| `invalid_json` | a JSON argument did not parse |
| `unknown_chain` | chain id not in `supportedChains()` |

JS: thrown `Error` with `name === "CicadaError"` and `.code`; use `isCicadaError(e)`.
UniFFI: `FfiError.Core { code, message }`, `FfiError.UnknownChain { id }`, `FfiError.BadPassphrase`;
`FfiError::code()` exists in Rust. `errorCodes()` lists them all.

## Numbers

Token units, wei, lamports and micro-dollars are decimal strings. Dollar amounts are strings with up
to 6 decimals (`"12.5"`, `"$1,234.56"`). A `Usd` object is
`{ "micros": "12500000", "exact": "12.50", "display": "$12.50" }`: show `display`, compute with
`micros`. Times are Unix seconds. Nothing is rounded up: conversions from 18-decimal tokens truncate.

## Wallet lifecycle

```
generate(words) | restore(phrase, passphrase) | open(vault, passphrase) | openWithKey(vault, key32)
  -> seal(passphrase, profile?) -> bytes    passphrase-protected vault (v2, Argon2id + XChaCha20-Poly1305)
  -> sealWithKey(key32)         -> bytes    hardware/passkey-PRF wrapped vault (v3, HKDF-SHA256 + XChaCha20-Poly1305)
```

`profile` is `"owasp"` (46 MiB, t=1, p=1; desktop default in FFI) or `"mobile"` (19 MiB, t=2, p=1;
default in WASM / mobile). In FFI, `seal` uses `"owasp"` and `seal_with_profile(passphrase, profile)`
selects a profile. After `open`, `kdfParams()` / `kdf_params()` reports the vault's KDF parameters;
if `needsRekey(params, targetProfile)` returns `true`, re-seal with the stronger profile and replace
the stored bytes.

For biometric/passkey unlock, pass the 32-byte WebAuthn PRF output (or hardware keystore key) to
`sealWithKey` / `openWithKey`. A client can store both a v3 key-wrapped blob for daily unlock and a
v2 passphrase blob for recovery; v2 and v3 blobs reject cross-method opening with `vault_version`.

Call `seal` again after `importPrivateKey`, `addWatchOnly` or `removeAccount`. No private key ever
crosses the boundary in either direction except into `importPrivateKey`.

## The send flow

The user sees one dollar balance and sends dollars. Five steps, two of them HTTP.

```
addresses = { evm: address("eth"), solana: address("sol"), tron: address("trx") }

1 balance   qs = holdingsQueries(addresses)            -> Query[]
            rs = POST each query                        -> RpcResponse[]
            h  = holdingsFromResponses(rs)              -> { holdings, native, gasNetworks, failed }
            dollarBalance(h.holdings)                   -> { total, frozen, rows }

2 recipient readPayRequest(uri) -> { rails, amount?, ... }   or rails the user typed

3 plan      plan = planSend(h.holdings, rails, amount, h.gasNetworks) -> Leg[]
            (or diagnoseSend(...) -> { ok: true, legs } | { ok: false, reason, needsGas, ... })

4 prepare   qs = prepareQueries(plan, addresses)
            rs = POST each query
            legs = prepareSend(plan, addresses, rs, now) -> PreparedLeg[]
            (rejects with code "rejected" if native balance < cumulative maxFee on a network)
            show each leg's usd and maxFee; get confirmation

5 sign+send gasless leg:  signUsdAuthorization(leg.authorization, now) -> hand to the relayer
            other legs:   s = signTransaction(leg.chain, leg.tx)
                          q = broadcastQuery(leg.network, s.raw); POST q
                          broadcastResult(leg.network, response) -> txid

6 track     q = statusQuery(network, txid); POST q
            statusResult(network, response) -> { state: "pending" | "confirmed" | "failed", block?, error? }
```

### Query

```json
{ "id": "bal:base:usdc", "network": "base", "path": "", "body": { "jsonrpc": "2.0", "id": "bal:base:usdc", "method": "eth_call", "params": [] } }
```

POST `body` to `endpoint[network] + path`. Queries whose body has `jsonrpc` may be batched per URL;
Tron broadcast (`path: "/wallet/broadcasthex"`) may not. Return each response with `id` set to the
query's `id` (JSON-RPC does this already). A missing or failed response becomes
`{ "id": ..., "error": { "message": ... } }`. `runQueries(queries, endpoints, fetch?)` in
`@cicada/wallet` does all of this; native clients reimplement its ~30 lines.

Endpoints needed: one JSON-RPC URL per EVM network, a Solana RPC URL, and a Tron full node base URL
(its `/jsonrpc` serves the EVM-compatible reads).

### Holdings

`holdingsFromResponses` never fails on a single bad response: it lists it in `failed` with a code and
keeps the rest. Show the balance with a "some networks unavailable" note when `failed` is non-empty.
`native` holds native-coin balances per network; `gasNetworks` are those with a non-zero balance and
are what `planSend` may pay gas on. Solana accounts frozen by the issuer come back `frozen: true` and
are excluded from the spendable total.

RPC balances are what the node says. For a balance a malicious node cannot fake, use
`proveDollarBalance` (see `docs/NETWORK.md`).

### Leg (from planSend)

```json
{ "token": "base:usdc", "network": "base", "usd": "1.00", "gasless": true, "method": "eip3009", "to": "0x…", "amount": "1.00" }
{ "token": "bsc:usdt", "network": "bsc", "usd": "3.00", "gasless": false, "method": "transfer", "chain": "eth", "tx": { … } }
```

Gasless legs are preferred, then cheaper networks, then larger holdings. One leg when a single holding
covers the amount; otherwise the fewest that do. Errors explain the shortfall and whether funds exist
but cannot reach the recipient.

### PreparedLeg (from prepareSend)

Transfer legs gain a signable `tx` and a `maxFee`:

| network | filled | maxFee |
|---|---|---|
| EVM | `type 2`, `nonce` (pending count, +1 per extra leg on the same network), `gas` = estimate +20% capped at 250k, `maxFeePerGas` = 2×base + tip | `wei`, gas × maxFeePerGas |
| Solana | `recentBlockhash`, 80k compute units, median recent priority fee capped at 2M µlamports | `lamports`; excludes ATA rent when the recipient lacks a token account |
| Tron | `refBlockBytes`/`refBlockHash` from the latest block (hash checked against its number), 10-minute expiry, 40 TRX fee limit | `sun`, the fee limit |

An estimate above 250k gas fails with `rejected`: a stablecoin transfer never needs that, so the token
or node is misbehaving. Gasless legs gain `authorization`, the exact argument for
`signUsdAuthorization`.

Prepared legs go stale (blockhash ~1 min, Tron 10 min, EVM fees drift). Prepare right before
confirmation and re-prepare if the user waits.

## Other surfaces

| purpose | functions |
|---|---|
| any chain | `address`, `signTransaction(chain, tx)`; request shapes in `crates/core/testdata/{evm,utxo,account}.json` |
| Bitcoin | `taprootAddress`, `signPsbt` |
| dapps | `reviewEvmTransaction`, `reviewTypedData`, `reviewPersonalMessage` (show every flag), `signTypedData`, `personalSign`, `evmReplacement` |
| accounts | `importPrivateKey`, `addWatchOnly`, `accounts`, `accountAddress`, `signWithAccount`, `removeAccount` |
| dollars | `dollarTokens`, `parseUsd`, `validateAddress`, `createPayRequest`, `readPayRequest` |

## Compatibility rules

- unknown JSON fields are rejected, not ignored, on every input
- new optional output fields may appear without an API_VERSION bump; clients must ignore them
- new error codes may appear; treat unknown codes like `invalid_input`
