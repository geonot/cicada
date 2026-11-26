# Dollars

Cicada presents one number: a USD balance. Behind it are stablecoins held at par across several
chains. Other crypto sits beside the balance and can be swapped into it. The main action is
sending dollars to another person.

Everything below `crates/core/src/dollars/` works offline and does not trust the caller. Where it
gets its data from the network, this document says so.

## What counts as a dollar

`data/stablecoins.json` is the only source. `scripts/verify_stablecoins.py` regenerates it by
reading each contract from its own chain, and nothing in it is typed by hand. For EVM tokens the
script reads the name, decimals and version, recomputes the EIP-712 domain separator, and checks
it against the one the contract reports. It also probes for EIP-3009 support.

| Network | Tokens | Gasless (EIP-3009) |
|---|---|---|
| Base, Arbitrum, Optimism, Polygon, Avalanche | USDC | yes |
| Arbitrum | USD₮0 | yes (domain name is `USD₮0`, version 1) |
| Ethereum | USDC, PYUSD | yes (PYUSD domain version 1) |
| Ethereum | USDT | no |
| Polygon | USDT0 | no |
| BSC | USDC, USDT | no (18 decimals) |
| Solana | USDC, USDT, PYUSD (Token-2022) | no (normal SPL transfer) |
| Tron | USDT | no |

Every stablecoin counts as exactly $1.00. A depeg is a business decision, not something the
signer should guess at, so the core never prices these tokens.

## Money

`Usd` holds an exact number of micro-dollars, capped at $1 trillion. `Usd::parse` accepts
`$1,234.56` and `12.5` and rejects anything ambiguous: misplaced commas, more than six decimals,
exponents, signs, whitespace and leading zeros. `display()` always truncates, never rounds up.
Converting token units to dollars also truncates, so an 18-decimal BSC balance is never shown as
more than it is. Converting dollars back to token units refuses any amount the token cannot
represent.

## Balance

`dollar_balance(holdings)` takes `[{token, units, frozen?}]` from the indexer. It returns the
spendable total, the frozen total, and one row per token. Holdings that are not dollars never
enter this function. `frozen` marks a balance the issuer has blacklisted (the USDC top storage
bit, proven in `docs/NETWORK.md`). It is reported separately and never spent.

Recipients can publish one rail `{"network":"evm","address":...}`, which expands to every EVM
network, so senders rarely need to cross chains.

## Sending to a peer

`plan_send(holdings, rails, amount, gasNetworks)` returns an ordered list of legs:

1. It only uses holdings on a network where the recipient has a rail, and only tokens that rail
   accepts.
2. Gasless tokens are always usable. Other tokens are only usable on a network listed in
   `gasNetworks`, meaning the user holds that network's gas token.
3. It prefers a single leg if one holding covers the whole amount. After that it prefers gasless
   legs, then the cheapest network (Base → Arbitrum → Optimism → Polygon → Solana → Avalanche →
   Tron → BSC → Ethereum), then the largest holding.
4. The legs add up to exactly the requested amount.
5. Errors tell "you don't have enough" apart from "you have enough, but not where this recipient
   can receive it". The second case is where the app offers a swap or bridge.

Each leg comes back as a request the app can send straight to the signer:

- `{"method":"eip3009", token, to, amount}`: pass it to `sign_usd_authorization`, then to the relayer.
- `{"method":"transfer", chain:"eth", tx:{chainId, token:{standard:"erc20",...}}}`: add the nonce
  and fees, then call `sign_transaction`.
- `{"method":"transfer", chain:"sol", tx:{to, mint, amount, decimals, createAccount, tokenProgram?}}`:
  add `recentBlockhash`.
- `{"method":"transfer", chain:"trx", tx:{to, token, amount}}`: add the reference block, the
  timestamps and `feeLimit`.

## Gasless

`sign_usd_authorization({token, to, amount, validAfter?, validBefore?, nonce?}, now)` signs an
EIP-3009 `TransferWithAuthorization`. The rules:

- The EIP-712 domain always comes from the registry. A caller cannot substitute one.
- The nonce is a random 32-byte value unless the caller supplies one.
- The authorization window is at most 24 hours, defaulting to 10 minutes. It cannot start more
  than a day ahead and cannot already be expired.
- The recipient cannot be the sender, the zero address, or the token contract.

The result is `{typedData, signature, v, r, s}`.

### Relayer contract (service, not built)

The relayer receives the signed authorization. It calls
`transferWithAuthorization(from, to, value, validAfter, validBefore, nonce, v, r, s)` on the token
and pays the gas. By default it charges no fee. The relayer cannot change the amount or the
recipient, because both are signed. Anyone can submit the authorization, so several relayers can
race, and the worst one can do is decline or delay; the 10-minute window bounds that delay.

If a fee is ever charged, it must not be a separate authorization: the relayer could take the fee
and drop the payment. The atomic `receiveWithAuthorization` splitter design is in
`docs/NETWORK.md` §3.2.

## Requesting money

`create_pay_request({rails, amount?, name?, memo?, id?, expires?})` produces
`cicada:pay?r=<base64url canonical JSON>&s=<signature>`. The recipient signs it with their EVM key,
so swapping in a different address invalidates it. `read_pay_request(uri, now)` does the
following:

- recovers the signer
- rejects altered, non-canonical, expired or oversized requests (over 4 KiB, the QR limit)
- re-validates every rail
- returns ready interop links: an EIP-681 link for each EVM rail, and a Solana Pay link whose
  output is byte-identical to `@solana/pay`

The signer address doubles as the recipient's stable identity. A contact book or username service
can map a handle to it and fetch the latest signed rails.

## What still needs services

| Need | Where it goes | What the core already guarantees |
|---|---|---|
| Holdings per token | `services/indexer` | balance maths, exact totals |
| Handle → signed rails | username/contact service | rails are signed and verified |
| Relaying gasless legs | `services/relayer` | amount and recipient fixed by signature |
| Gas for non-gasless legs, fees, nonce, blockhash | RPC | fee ceilings, signing review |
| Moving dollars to the recipient's network | swap/bridge service | swap guards in `swap.rs` |
| Cash in / cash out | on/off-ramp partner | — |
