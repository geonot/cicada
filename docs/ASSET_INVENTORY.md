# Asset Inventory

Generated from `data/coins.json` and `data/chains.json` by `scripts/report.py` — do not edit by hand.

- Generated: `2026-11-23T17:54:11.505050+00:00`
- Source: CoinGecko `/coins/markets` (top 1,500 by market cap) joined with `/coins/list?include_platform`
- Coins fetched: **1500**
- Multi-chain tokens (deployed on more than one chain): **695**
- Distinct token platforms seen: **168**
- Combined market cap of the fetched set: **$2.20T**

## Registry coverage

The chain registry in `data/chains.json` covers **99.74%** of the market cap in the top 1,500 ($2.1956T of $2.2013T). The remaining coins sit on chains the registry does not yet model and are listed under [Known gaps](#known-gaps).

| Family | Chains in registry | Tier 1 | Tier 2 | Tier 3 | Tier 4 | Testnet |
|---|---:|---:|---:|---:|---:|---:|
| evm | 70 | 8 | 6 | 19 | 37 | 0 |
| bitcoin | 14 | 3 | 2 | 1 | 5 | 3 |
| cosmos | 6 | 0 | 0 | 2 | 4 | 0 |
| solana | 2 | 1 | 0 | 0 | 0 | 1 |
| xrpl | 2 | 1 | 0 | 0 | 0 | 1 |
| polkadot | 2 | 0 | 0 | 1 | 1 | 0 |
| cardano | 1 | 0 | 1 | 0 | 0 | 0 |
| monero | 1 | 0 | 1 | 0 | 0 | 0 |
| stellar | 1 | 0 | 1 | 0 | 0 | 0 |
| algorand | 1 | 0 | 0 | 1 | 0 | 0 |
| aptos | 1 | 0 | 0 | 1 | 0 | 0 |
| hedera | 1 | 0 | 0 | 1 | 0 | 0 |
| kaspa | 1 | 0 | 0 | 1 | 0 | 0 |
| near | 1 | 0 | 0 | 1 | 0 | 0 |
| stacks | 1 | 0 | 0 | 1 | 0 | 0 |
| starknet | 1 | 0 | 0 | 1 | 0 | 0 |
| sui | 1 | 0 | 0 | 1 | 0 | 0 |
| tezos | 1 | 0 | 0 | 1 | 0 | 0 |
| ton | 1 | 0 | 0 | 1 | 0 | 0 |
| arweave | 1 | 0 | 0 | 0 | 1 | 0 |
| canton | 1 | 0 | 0 | 0 | 1 | 0 |
| casper | 1 | 0 | 0 | 0 | 1 | 0 |
| chia | 1 | 0 | 0 | 0 | 1 | 0 |
| flow | 1 | 0 | 0 | 0 | 1 | 0 |
| hyperliquid | 1 | 0 | 0 | 0 | 1 | 0 |
| iota | 1 | 0 | 0 | 0 | 1 | 0 |
| mina | 1 | 0 | 0 | 0 | 1 | 0 |
| multiversx | 1 | 0 | 0 | 0 | 1 | 0 |
| nano | 1 | 0 | 0 | 0 | 1 | 0 |
| nem | 1 | 0 | 0 | 0 | 1 | 0 |
| radix | 1 | 0 | 0 | 0 | 1 | 0 |
| vechain | 1 | 0 | 0 | 0 | 1 | 0 |
| waves | 1 | 0 | 0 | 0 | 1 | 0 |
| zilliqa | 1 | 0 | 0 | 0 | 1 | 0 |

## Registered chains

Coin counts are how many of the top 1,500 assets touch that chain.

| Tier | CAIP-2 | Name | Native | Token standard | Assets |
|---:|---|---|---|---|---:|
| 1 | `bip122:000000000019d6689c085ae165831e93` | Bitcoin | BTC | none | 1 |
| 1 | `bip122:000000000000000000651ef99cb9fcbe` | Bitcoin Cash | BCH | CashTokens | 1 |
| 1 | `bip122:12a765e31ffd4059bada1e25190f6e98` | Litecoin | LTC | LTC-20 | 1 |
| 1 | `eip155:728126428` | Tron | TRX | TRC-20 / TRC-10 / TRC-721 | 21 |
| 1 | `eip155:1` | Ethereum | ETH | ERC-20 / ERC-721 / ERC-1155 | 735 |
| 1 | `eip155:10` | OP Mainnet | ETH | ERC-20 / ERC-721 / ERC-1155 | 58 |
| 1 | `eip155:56` | BNB Smart Chain | BNB | ERC-20 / ERC-721 / ERC-1155 | 510 |
| 1 | `eip155:137` | Polygon PoS | POL | ERC-20 / ERC-721 / ERC-1155 | 130 |
| 1 | `eip155:8453` | Base | ETH | ERC-20 / ERC-721 / ERC-1155 | 285 |
| 1 | `eip155:42161` | Arbitrum One | ETH | ERC-20 / ERC-721 / ERC-1155 | 179 |
| 1 | `eip155:43114` | Avalanche C-Chain | AVAX | ERC-20 / ERC-721 / ERC-1155 | 90 |
| 1 | `solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp` | Solana | SOL | SPL Token + Token-2022 extensions; Metaplex NFTs / cNFTs | 358 |
| 1 | `xrpl:0` | XRP Ledger | XRP | Trust lines + issued currencies | 8 |
| 2 | `bip122:1a91e3dace36e2be3bf030a65679fe82` | Dogecoin | DOGE | none | 1 |
| 2 | `bip122:00040fe8ec8471911baa1db1266ea15d` | Zcash | ZEC | none | 1 |
| 2 | `cardano:mainnet` | Cardano | ADA | native multi-asset | 11 |
| 2 | `eip155:100` | Gnosis | xDAI | ERC-20 / ERC-721 / ERC-1155 | 25 |
| 2 | `eip155:324` | zkSync Era | ETH | ERC-20 / ERC-721 / ERC-1155 | 30 |
| 2 | `eip155:5000` | Mantle | MNT | ERC-20 / ERC-721 / ERC-1155 | 26 |
| 2 | `eip155:42220` | Celo | CELO | ERC-20 / ERC-721 / ERC-1155 | 14 |
| 2 | `eip155:59144` | Linea | ETH | ERC-20 / ERC-721 / ERC-1155 | 13 |
| 2 | `eip155:534352` | Scroll | ETH | ERC-20 / ERC-721 / ERC-1155 | 8 |
| 2 | `monero:418015bb9ae982a1975da7d79277c270` | Monero | XMR | none | 1 |
| 2 | `stellar:pubnet` | Stellar | XLM | Stellar assets | 20 |
| 3 | `algorand:wGHE2Pwdvd7S12BL5FaOP20EGYesN73k` | Algorand | ALGO | ASA | 6 |
| 3 | `aptos:1` | Aptos | APT | Aptos Coin<Type> | 14 |
| 3 | `bip122:00000ffd590b1485b3caadc19b22e637` | Dash | DASH | none | 1 |
| 3 | `cosmos:cosmoshub-4` | Cosmos Hub | ATOM | Cosmos SDK bank denoms | 6 |
| 3 | `cosmos:osmosis-1` | Osmosis | OSMO | Cosmos SDK bank denoms | 28 |
| 3 | `eip155:14` | Flare | FLR | ERC-20 / ERC-721 | 1 |
| 3 | `eip155:25` | Cronos | CRO | ERC-20 / ERC-721 / ERC-1155 | 10 |
| 3 | `eip155:30` | Rootstock | RBTC | ERC-20 / ERC-721 / ERC-1155 | 4 |
| 3 | `eip155:61` | Ethereum Classic | ETC | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 3 | `eip155:130` | Unichain | ETH | ERC-20 / ERC-721 / ERC-1155 | 10 |
| 3 | `eip155:143` | Monad | MON | ERC-20 / ERC-721 / ERC-1155 | 25 |
| 3 | `eip155:146` | Sonic | S | ERC-20 / ERC-721 / ERC-1155 | 13 |
| 3 | `eip155:250` | Fantom Opera | FTM | ERC-20 / ERC-721 / ERC-1155 | 26 |
| 3 | `eip155:369` | PulseChain | PLS | PRC-20 / PRC-721 | 2 |
| 3 | `eip155:480` | World Chain | ETH | ERC-20 / ERC-721 / ERC-1155 | 5 |
| 3 | `eip155:999` | HyperEVM | HYPE | ERC-20 / ERC-721 / ERC-1155 | 49 |
| 3 | `eip155:1101` | Polygon zkEVM | ETH | ERC-20 / ERC-721 / ERC-1155 | 8 |
| 3 | `eip155:1329` | Sei EVM | SEI | ERC-20 / ERC-721 / ERC-1155 | 7 |
| 3 | `eip155:1868` | Soneium | ETH | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 3 | `eip155:2020` | Ronin | RON | ERC-20 / ERC-721 / ERC-1155 | 7 |
| 3 | `eip155:42170` | Arbitrum Nova | ETH | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 3 | `eip155:57073` | Ink | ETH | ERC-20 / ERC-721 / ERC-1155 | 10 |
| 3 | `eip155:80094` | Berachain | BERA | ERC-20 / ERC-721 / ERC-1155 | 13 |
| 3 | `eip155:81457` | Blast | ETH | ERC-20 / ERC-721 / ERC-1155 | 7 |
| 3 | `hedera:mainnet` | Hedera | HBAR | HTS tokens | 6 |
| 3 | `kaspa:mainnet` | Kaspa | KAS | KRC-20 | 1 |
| 3 | `near:mainnet` | NEAR Protocol | NEAR | NEP-141 / NEP-171 / NEP-245 | 26 |
| 3 | `polkadot:91b171bb158e2d3848fa23a9f1c25182` | Polkadot Relay Chain | DOT | assets pallet | 3 |
| 3 | `stacks:1` | Stacks | STX | SIP-010 fungible tokens / SIP-009 NFTs | 1 |
| 3 | `starknet:SN_MAIN` | Starknet | STRK | ERC-20 | 18 |
| 3 | `sui:mainnet` | Sui | SUI | Sui Coin<T> objects | 23 |
| 3 | `tezos:NetXdQprcVkpaWU` | Tezos | XTZ | FA1.2 / FA2 | 2 |
| 3 | `ton:mainnet` | The Open Network | TON | TEP-74 jettons / TEP-62 NFTs | 27 |
| 4 | `arweave:7wIU` | Arweave | AR | AO / AR.io process tokens | 1 |
| 4 | `bsv:mainnet` | Bitcoin SV | BSV | STAS / 1Sat ordinals | 1 |
| 4 | `decred:mainnet` | Decred | DCR | none | 1 |
| 4 | `ecash:mainnet` | eCash | XEC | XEC tokens | 1 |
| 4 | `bip122:000075aef83cf2853580f8ae8ce6f8` | Qtum | QTUM | QRC-20 | 1 |
| 4 | `rvn:mainnet` | Ravencoin | RVN | RVN assets | 1 |
| 4 | `canton:mainnet` | Canton Network | CC | Daml contracts on a privacy-partitioned ledger | 4 |
| 4 | `casper:casper` | Casper | CSPR | CEP-18 tokens / CEP-78 NFTs | 1 |
| 4 | `chia:ccd5bb71183532bff220ba46c268991a` | Chia | XCH | CAT | 1 |
| 4 | `cosmos:provenance-1` | Provenance Blockchain | HASH | Cosmos SDK bank denoms + scope/record modules | 3 |
| 4 | `cosmos:pacific-1` | Sei (Cosmos) | SEI | Cosmos SDK bank denoms + CW-20 | 1 |
| 4 | `cosmos:phoenix-1` | Terra | LUNA | Cosmos SDK bank denoms + CW-20 | 1 |
| 4 | `cosmos:thorchain-mainnet-v1` | THORChain | RUNE | Cosmos bank denoms | 2 |
| 4 | `eip155:19` | Songbird (Flare canary) | SGB | ERC-20 / ERC-721 | 2 |
| 4 | `eip155:42` | LUKSO | LYX | ERC-20 / ERC-721 / ERC-1155 | - |
| 4 | `eip155:50` | XDC Network | XDC | ERC-20 / ERC-721 / ERC-1155 | 7 |
| 4 | `eip155:169` | Manta Pacific | ETH | ERC-20 / ERC-721 / ERC-1155 | 6 |
| 4 | `eip155:204` | opBNB | BNB | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:288` | Boba Network | ETH | ERC-20 / ERC-721 / ERC-1155 | 5 |
| 4 | `eip155:314` | Filecoin EVM | FIL | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:361` | Theta | THETA | ERC-20 / ERC-721 / TNT-20 | 1 |
| 4 | `eip155:592` | Astar | ASTR | ERC-20 / ERC-721 / ERC-1155 | 2 |
| 4 | `eip155:888` | Wanchain | WAN | ERC-20 / ERC-721 / ERC-1155 | - |
| 4 | `eip155:964` | Bittensor EVM | TAO | ERC-20 / ERC-721 / ERC-1155 | 37 |
| 4 | `eip155:1030` | Conflux eSpace | CFX | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:1088` | Metis Andromeda | METIS | ERC-20 / ERC-721 / ERC-1155 | 6 |
| 4 | `eip155:1116` | Core | CORE | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:1135` | Lisk | ETH | ERC-20 / ERC-721 / ERC-1155 | 2 |
| 4 | `eip155:1284` | Moonbeam | GLMR | ERC-20 / ERC-721 / ERC-1155 | 6 |
| 4 | `eip155:1285` | Moonriver | MOVR | ERC-20 / ERC-721 / ERC-1155 | 5 |
| 4 | `eip155:2222` | Kava EVM | KAVA | ERC-20 / ERC-721 / ERC-1155 | 5 |
| 4 | `eip155:2741` | Abstract | ETH | ERC-20 / ERC-721 / ERC-1155 | 6 |
| 4 | `eip155:3637` | Botanix | BTC | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:4326` | MegaETH | ETH | ERC-20 / ERC-721 | 6 |
| 4 | `eip155:5330` | Superseed | ETH | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:7000` | ZetaChain | ZETA | ERC-20 / ERC-721 / ERC-1155 | - |
| 4 | `eip155:7700` | Canto | CANTO | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:8217` | Kaia | KAIA | ERC-20 / ERC-721 / ERC-1155 | 1 |
| 4 | `eip155:9745` | Plasma | XPL | ERC-20 / ERC-721 / ERC-1155 | 12 |
| 4 | `eip155:10001` | EthereumPoW | ETHW | ERC-20 / ERC-721 | 1 |
| 4 | `eip155:33139` | ApeChain | APE | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:34443` | Mode | ETH | ERC-20 / ERC-721 / ERC-1155 | - |
| 4 | `eip155:43111` | Hemi | ETH | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:60808` | BOB | ETH | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:98866` | Plume | PLUME | ERC-20 / ERC-721 / ERC-1155 | 15 |
| 4 | `eip155:167000` | Taiko | ETH | ERC-20 / ERC-721 / ERC-1155 | 3 |
| 4 | `eip155:7777777` | Zora | ETH | ERC-20 / ERC-721 / ERC-1155 | - |
| 4 | `eip155:860833102` | Neo N3 (EVM-compatible Neo X uses a separate id) | NEO | NEP-17 | 3 |
| 4 | `eip155:1313161554` | Aurora | ETH | ERC-20 / ERC-721 / ERC-1155 | 5 |
| 4 | `eip155:1666600000` | Harmony | ONE | ERC-20 / ERC-721 / ERC-1155 | 25 |
| 4 | `flow:mainnet` | Flow | FLOW | Cadence FT / NFT contracts | 1 |
| 4 | `hyperliquid:mainnet` | Hyperliquid (HyperCore) | HYPE | HyperCore spot balances | 28 |
| 4 | `iota:mainnet` | IOTA | IOTA | IOTA Move objects | 1 |
| 4 | `mina:mainnet` | Mina | MINA | zkApp token accounts | 1 |
| 4 | `multiversx:mainnet` | MultiversX | EGLD | ESDT tokens / SFT / NFT | 1 |
| 4 | `nano:mainnet` | Nano | XNO | none | 1 |
| 4 | `nem:mainnet` | NEM | XEM | NEM mosaics | - |
| 4 | `polkadot:b0a8d493285c2df73290dfb7e61f870f` | Kusama | KSM | assets pallet | - |
| 4 | `radix:mainnet` | Radix | XRD | Radix resource | 1 |
| 4 | `vechain:b1ac3413d346d43539627e6be7ec1b4a` | VeChain | VET | VIP-180 | 2 |
| 4 | `waves:087` | Waves | WAVES | Waves asset issue | - |
| 4 | `zilliqa:1` | Zilliqa | ZIL | ZRC-2 tokens / ZRC-6 NFTs | 1 |
| 9 | `bch:testnet` | Bitcoin Cash Testnet (testnet4) | tBCH | CashTokens | - |
| 9 | `bip122:000000000933ea01ad0ee984209779ba` | Bitcoin Testnet (testnet3) | tBTC | none | - |
| 9 | `bip122:4966625a4b2851d9fdee139e56211a0d` | Litecoin Testnet | tLTC | none | - |
| 9 | `solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1` | Solana Devnet | SOL | SPL Token | - |
| 9 | `xrpl:1` | XRP Ledger Testnet | tXRP | trust lines | - |

## Top 100 assets

| # | Symbol | Name | Chains | Market cap | 24h | 7d |
|---:|---|---|---:|---:|---:|---:|
| 1 | **BTC** | Bitcoin | native | $1.24T | +1.14% | -3.57% |
| 2 | **ETH** | Ethereum | native | $212.91B | +1.79% | -2.96% |
| 3 | **USDT** | Tether | 11 chains | $174.71B | +0.03% | +0.00% |
| 4 | **BNB** | BNB | 1 chain | $73.68B | +0.63% | -3.83% |
| 5 | **USDC** | USDC | 36 chains | $68.91B | +0.02% | +0.01% |
| 6 | **XRP** | XRP | native | $60.86B | +3.32% | +1.94% |
| 7 | **SOL** | Solana | native | $43.52B | +4.54% | +5.08% |
| 8 | **TRX** | TRON | native | $29.60B | +2.22% | +2.14% |
| 9 | **FIGR_HELOC** | Figure Heloc | 1 chain | $28.53B | - | -1.25% |
| 10 | **HYPE** | Hyperliquid | 1 chain | $15.55B | +4.09% | -1.10% |
| 11 | **ZEC** | Zcash | native | $13.96B | +2.98% | -3.85% |
| 12 | **XMR** | Monero | native | $9.50B | +3.00% | +1.18% |
| 13 | **DOGE** | Dogecoin | native | $8.98B | +4.03% | -1.09% |
| 14 | **LEO** | LEO Token | 2 chains | $8.44B | +0.15% | -0.25% |
| 15 | **WBT** | WhiteBIT Coin | 2 chains | $6.96B | +0.54% | -4.73% |
| 16 | **LINK** | Chainlink | 89 chains | $6.95B | +3.14% | +1.18% |
| 17 | **USDS** | USDS | 4 chains | $6.41B | +0.00% | +0.02% |
| 18 | **ADA** | Cardano | native | $5.64B | +4.07% | +0.58% |
| 19 | **USDE** | Ethena USDe | 30 chains | $4.85B | +0.05% | +0.04% |
| 20 | **XLM** | Stellar | 1 chain | $4.66B | +3.56% | -2.84% |
| 21 | **DAI** | Dai | 1 chain | $4.36B | -0.02% | +0.03% |
| 22 | **BCH** | Bitcoin Cash | native | $4.07B | +2.57% | +0.19% |
| 23 | **NEAR** | NEAR Protocol | native | $4.01B | +1.82% | -1.03% |
| 24 | **LTC** | Litecoin | native | $3.26B | +4.84% | -4.42% |
| 25 | **CC** | Canton | native | $3.13B | +8.72% | -1.85% |
| 26 | **AVAX** | Avalanche | native | $3.07B | +3.31% | -2.22% |
| 27 | **UNI** | Uniswap | 16 chains | $3.00B | +4.87% | -1.66% |
| 28 | **XAUT** | Tether Gold | 1 chain | $2.95B | +2.61% | -4.81% |
| 29 | **GRAM** | Gram (prev. Toncoin) | 3 chains | $2.88B | +2.57% | -2.99% |
| 30 | **USD1** | USD1 | 9 chains | $2.85B | +0.04% | +0.12% |
| 31 | **SUI** | Sui | 1 chain | $2.85B | +4.88% | -2.22% |
| 32 | **RLUSD** | Ripple USD | 2 chains | $2.82B | -0.00% | +0.01% |
| 33 | **USDG** | Global Dollar | 7 chains | $2.63B | +0.01% | +0.02% |
| 34 | **HBAR** | Hedera | native | $2.39B | +5.21% | -5.13% |
| 35 | **RAIN** | Rain | 1 chain | $2.37B | +3.24% | -55.32% |
| 36 | **USDY** | Ondo US Dollar Yield | 14 chains | $2.36B | +0.00% | +0.16% |
| 37 | **QNT** | Quant | 2 chains | $2.36B | +14.11% | +4.07% |
| 38 | **PYUSD** | PayPal USD | 8 chains | $2.32B | +0.02% | +0.02% |
| 39 | **TAO** | Bittensor | native | $2.27B | +2.17% | +4.16% |
| 40 | **SHIB** | Shiba Inu | 1 chain | $2.17B | +2.53% | -3.27% |
| 41 | **CRO** | Cronos | 1 chain | $2.14B | +1.41% | -3.68% |
| 42 | **EURSAFO** | Spiko Amundi Overnight Swap Fund (EUR) | 7 chains | $2.04B | -0.73% | -0.99% |
| 43 | **USYC** | Circle USYC | 3 chains | $2.02B | -0.00% | +0.07% |
| 44 | **M** | MemeCore | 1 chain | $1.82B | +5.48% | -6.97% |
| 45 | **OKB** | OKB | 3 chains | $1.77B | +1.95% | -0.20% |
| 46 | **USDF** | Falcon USD | 3 chains | $1.71B | -0.07% | +0.01% |
| 47 | **PAXG** | PAX Gold | 3 chains | $1.63B | +2.64% | -4.87% |
| 48 | **U** | United Stables | 4 chains | $1.62B | -0.03% | +0.08% |
| 49 | **BUIDL** | BlackRock USD Institutional Digital Liquidity Fund | 9 chains | $1.55B | +0.00% | +0.00% |
| 50 | **AAVE** | Aave | 15 chains | $1.53B | +0.67% | -7.17% |
| 51 | **USDD** | USDD | 3 chains | $1.47B | +0.04% | +0.09% |
| 52 | **PEPE** | Pepe | 4 chains | $1.47B | +2.72% | -5.74% |
| 53 | **ONDO** | Ondo | 1 chain | $1.44B | +3.93% | -1.83% |
| 54 | **ENA** | Ethena | 19 chains | $1.41B | +2.85% | -8.89% |
| 55 | **WLFI** | World Liberty Financial | 3 chains | $1.35B | -1.93% | -6.10% |
| 56 | **MNT** | Mantle | 2 chains | $1.34B | +3.65% | +11.21% |
| 57 | **HTX** | HTX DAO | 3 chains | $1.32B | +1.55% | +0.87% |
| 58 | **BFUSD** | BFUSD | native | $1.32B | +0.04% | -0.02% |
| 59 | **ASTER** | Aster | 1 chain | $1.31B | +1.19% | -6.84% |
| 60 | **VVV** | Venice Token | 1 chain | $1.24B | -0.78% | +25.89% |
| 61 | **DOT** | Polkadot | native | $1.18B | +3.85% | -3.90% |
| 62 | **JST** | JUST | 1 chain | $1.17B | +0.67% | +2.09% |
| 63 | **ICP** | Internet Computer | 3 chains | $1.17B | +6.59% | -14.51% |
| 64 | **MORPHO** | Morpho | 4 chains | $1.15B | +3.20% | -4.81% |
| 65 | **BTW** | Bitway | 2 chains | $1.13B | +6.32% | +72.04% |
| 66 | **BGB** | Bitget Token | 2 chains | $1.10B | +1.12% | -2.76% |
| 67 | **PIEVERSE** | Pieverse | 2 chains | $1.01B | -0.33% | +80.46% |
| 68 | **OUSD** | Open USD | 4 chains | $981.9M | -0.02% | +0.03% |
| 69 | **SKY** | Sky | 2 chains | $959.3M | -1.89% | -20.73% |
| 70 | **USDGO** | USDGO | 3 chains | $943.0M | -0.01% | +0.03% |
| 71 | **ETC** | Ethereum Classic | native | $939.2M | +5.87% | +2.57% |
| 72 | **PUMP** | Pump.fun | 1 chain | $919.9M | +1.53% | -6.37% |
| 73 | **WLD** | Worldcoin | 3 chains | $919.7M | +3.02% | -6.33% |
| 74 | **PEARL** | Pearl | 1 chain | $909.1M | +16.44% | +41.76% |
| 75 | **KCS** | KuCoin | native | $852.0M | +3.47% | -1.01% |
| 76 | **POL** | POL (ex-MATIC) | 2 chains | $828.0M | +2.76% | -0.50% |
| 77 | **JUP** | Jupiter | 2 chains | $812.3M | +9.60% | +0.62% |
| 78 | **NIGHT** | Midnight | 2 chains | $804.1M | -2.45% | +9.06% |
| 79 | **ARB** | Arbitrum | 3 chains | $800.0M | -0.52% | -12.26% |
| 80 | **ALGO** | Algorand | native | $771.8M | +13.78% | +9.98% |
| 81 | **KAS** | Kaspa | native | $766.5M | +7.28% | +7.29% |
| 82 | **RENDER** | Render | 2 chains | $742.1M | -0.55% | -1.70% |
| 83 | **GT** | Gate | 1 chain | $717.6M | +0.01% | -7.81% |
| 84 | **GHO** | GHO | 8 chains | $698.0M | +0.03% | +0.03% |
| 85 | **ATOM** | Cosmos Hub | 10 chains | $686.9M | +8.01% | -4.39% |
| 86 | **USTB** | Invesco Short Duration US Government Securities Fund | 3 chains | $679.5M | +0.01% | +0.07% |
| 87 | **INJ** | Injective | 7 chains | $663.7M | +7.49% | +1.14% |
| 88 | **PI** | Pi Network | native | $650.1M | +6.18% | -5.58% |
| 89 | **LIT** | Lighter | 2 chains | $647.6M | +11.51% | +0.83% |
| 90 | **NEXO** | NEXO | 5 chains | $630.8M | -0.53% | -4.32% |
| 91 | **JAAA** | Janus Henderson Anemoy AAA CLO Fund | 6 chains | $587.3M | +0.04% | +0.13% |
| 92 | **BDX** | Beldex | 1 chain | $543.0M | -3.13% | -3.38% |
| 93 | **USD0** | Usual USD | 4 chains | $537.3M | -0.01% | -0.06% |
| 94 | **XDC** | XDC Network | native | $526.2M | +0.42% | -9.83% |
| 95 | **ETHFI** | Ether.fi | 4 chains | $502.7M | +0.19% | +8.27% |
| 96 | **EURC** | EURC | 10 chains | $499.9M | -0.62% | -1.04% |
| 97 | **CAKE** | PancakeSwap | 10 chains | $499.8M | +4.03% | +1.81% |
| 98 | **STX** | Stacks | native | $499.5M | +2.79% | +2.37% |
| 99 | **TUSD** | TrueUSD | 5 chains | $493.8M | +0.02% | +0.01% |
| 100 | **ZRO** | LayerZero | 7 chains | $492.9M | +4.57% | -15.41% |

## Platform concentration

The 25 platforms carrying the most assets. Anything in the top handful is non-negotiable launch scope; the long tail can be enabled by feature flag.

| Platform | Assets | Examples |
|---|---:|---|
| `ethereum` | 734 | USDT (Tether), BNB (BNB), USDC (USDC) |
| `binance-smart-chain` | 510 | LINK (Chainlink), USDE (Ethena USDe), UNI (Uniswap) |
| `solana` | 357 | USDT (Tether), USDC (USDC), LINK (Chainlink) |
| `base` | 285 | USDC (USDC), LINK (Chainlink), USDS (USDS) |
| `arbitrum-one` | 179 | USDC (USDC), LINK (Chainlink), USDS (USDS) |
| `polygon-pos` | 130 | USDC (USDC), LINK (Chainlink), UNI (Uniswap) |
| `avalanche` | 89 | USDT (Tether), USDC (USDC), LINK (Chainlink) |
| `optimistic-ethereum` | 58 | USDC (USDC), LINK (Chainlink), USDE (Ethena USDe) |
| `robinhood` | 58 | LINK (Chainlink), USDE (Ethena USDe), UNI (Uniswap) |
| `hyperevm` | 49 | USDC (USDC), LINK (Chainlink), USDE (Ethena USDe) |
| `energi` | 47 | LINK (Chainlink), QNT (Quant), AAVE (Aave) |
| `bittensor` | 36 | LINK (Chainlink), SN51 (lium), SN64 (Chutes) |
| `zksync` | 30 | USDC (USDC), LINK (Chainlink), USDE (Ethena USDe) |
| `hyperliquid` | 28 | USDC (USDC), HYPE (Hyperliquid), USDE (Ethena USDe) |
| `osmosis` | 28 | LINK (Chainlink), USDY (Ondo US Dollar Yield), ATOM (Cosmos Hub) |
| `the-open-network` | 27 | USDT (Tether), USDE (Ethena USDe), GRAM (Gram (prev. Toncoin)) |
| `mantle` | 26 | LINK (Chainlink), USDE (Ethena USDe), USD1 (USD1) |
| `fantom` | 26 | LINK (Chainlink), AAVE (Aave), NEXO (NEXO) |
| `near-protocol` | 25 | USDT (Tether), USDC (USDC), LINK (Chainlink) |
| `xdai` | 25 | LINK (Chainlink), UNI (Uniswap), GHO (GHO) |
| `monad` | 24 | USDC (USDC), LINK (Chainlink), USDE (Ethena USDe) |
| `harmony-shard-0` | 24 | LINK (Chainlink), AAVE (Aave), FRAX (Legacy Frax Dollar) |
| `sui` | 23 | USDC (USDC), SUI (Sui), USDY (Ondo US Dollar Yield) |
| `tron` | 20 | USDT (Tether), WBT (WhiteBIT Coin), USD1 (USD1) |
| `stellar` | 20 | USDC (USDC), XLM (Stellar), USDY (Ondo US Dollar Yield) |

## Known gaps

115 assets ($5.75B, 0.26% of tracked market cap) live on chains not yet in the registry:

| Chain | Assets | Group market cap | Largest example |
|---|---:|---:|---|
| `bfusd` | 1 | $1.32B | BFUSD (BFUSD) |
| `kucoin-shares` | 1 | $852.0M | KCS (KuCoin) |
| `pi-network` | 1 | $650.1M | PI (Pi Network) |
| `robinhood` | 22 | $360.6M | PONS (Pons) |
| `ozone-chain` | 1 | $227.4M | OZO (Ozone Chain) |
| `gusd` | 1 | $149.4M | GUSD (GUSD) |
| `vaulta` | 1 | $114.1M | A (Vaulta) |
| `mimblewimblecoin` | 1 | $94.9M | MWC (MimbleWimbleCoin) |
| `ordinals` | 3 | $79.3M | USTBL (USTBL) |
| `pharos-network` | 1 | $76.6M | PROS (Pharos) |
| `zano` | 2 | $72.6M | ZANO (Zano) |
| `ontology` | 3 | $70.9M | ONT (Ontology) |
| `hydration` | 3 | $70.4M | KSM (Kusama) |
| `quantum-resistant-ledger` | 1 | $67.8M | QRL (Quantum Resistant Ledger) |
| `wemix-token` | 1 | $56.3M | WEMIX (WEMIX) |
| `ritual` | 1 | $53.4M | RITUAL (Ritual) |
| `digibyte` | 1 | $49.9M | DGB (DigiByte) |
| `theta-fuel` | 1 | $49.6M | TFUEL (Theta Fuel) |
| `aleo` | 1 | $48.0M | ALEO (ALEO) |
| `qubic-network` | 1 | $46.3M | QUBIC (Qubic) |
| `nexpace` | 1 | $43.3M | NXPC (Nexpace) |
| `babylon` | 1 | $41.9M | BABY (Babylon) |
| `aria-chain` | 1 | $41.3M | ARIAX (ARIA NETWORK) |
| `nervos-network` | 1 | $39.9M | CKB (Nervos Network) |
| `splendor` | 1 | $36.7M | SPLD (Splendor) |
| `tempo` | 1 | $36.7M | PATHUSD (pathUSD) |
| `concordium` | 1 | $36.4M | CCD (Concordium) |
| `hydradx` | 1 | $34.7M | HDX (Hydration) |
| `polymesh` | 1 | $34.1M | POLYX (Polymesh) |
| `abey` | 1 | $33.7M | ABEY (Abey) |
| `pay-coin` | 1 | $30.5M | PCI (Paycoin) |
| `story-2` | 1 | $30.0M | DATA (Data Network) |
| `siacoin` | 1 | $29.7M | SC (Siacoin) |
| `bitkub-coin` | 1 | $28.2M | KUB (KUB Coin) |
| `geode-chain` | 1 | $27.8M | GEODE (Geode Chain) |
| `fractal-bitcoin` | 1 | $26.2M | FB (Fractal Bitcoin) |
| `pirate-chain` | 1 | $25.8M | ARRR (Pirate Chain) |
| `ark` | 1 | $25.6M | ARK (ARK) |
| `steem` | 1 | $25.2M | STEEM (Steem) |
| `tcy` | 1 | $24.6M | TCY (THORChain Yield) |
| `verge` | 1 | $24.4M | XVG (Verge) |
| `klay-token` | 1 | $22.9M | BORA (BORA) |
| `zelcash` | 1 | $22.7M | FLUX (Flux) |
| `electroneum` | 1 | $21.7M | ETN (Electroneum) |
| `xphere` | 1 | $21.1M | XP (Xphere) |
| `epic-cash` | 1 | $19.3M | EPIC (Epic Private Internet Cash) |
| `metal-l2` | 1 | $19.2M | MTL (Metal DAO) |
| `hive` | 1 | $19.0M | HIVE (Hive) |
| `somnia` | 1 | $19.0M | SOMI (Somnia) |
| `ardor` | 1 | $18.3M | ARDR (Ardor) |
| `bityuan` | 1 | $16.6M | BTY (Bityuan) |
| `verus-coin` | 1 | $16.6M | VRSC (Verus) |
| `stratis` | 1 | $16.3M | STRAX (Xertra) |
| `playnance` | 1 | $16.2M | GCOIN (Playnance) |
| `ao-computer` | 1 | $16.0M | AO (ao Computer) |
| `ergo` | 1 | $15.7M | ERG (Ergo) |
| `zcoin` | 1 | $15.0M | FIRO (Firo) |
| `qie` | 1 | $14.2M | QIE (QIE Blockchain) |
| `tx` | 1 | $14.0M | TX (tx) |
| `mantra` | 1 | $12.4M | MANTRA (MANTRA) |
| `abelian` | 1 | $11.8M | ABEL (Abelian) |
| `tensorcash` | 1 | $11.5M | TSC (TensorCash) |
| `constellation-labs` | 1 | $11.5M | DAG (Constellation) |
| `zenchain-2` | 1 | $11.2M | ZTC (ZenChain) |
| `uchain-2` | 1 | $10.9M | UCN (UCHAIN) |
| `atomone` | 1 | $10.6M | ATONE (AtomOne) |
| `gno-land` | 1 | $10.3M | GNOT (Gno.land) |
| `apertum` | 1 | $10.2M | APTM (Apertum) |
| `hippo-protocol` | 1 | $9.7M | HP (Hippo Protocol) |
| `xeffy` | 1 | $9.6M | XEF (Xeffy) |
| `etherlink` | 1 | $9.2M | XU3O8 (Uranium) |
| `grx-chain` | 1 | $8.9M | GRX (GRX Chain) |
| `fogo` | 1 | $8.4M | FOGO (Fogo) |
| `verona` | 1 | $8.3M | VERONA (Verona) |
| `quai-network` | 1 | $8.2M | QUAI (Quai Network) |
| `proton-loan` | 1 | $7.9M | LOAN (Loan Protocol) |
| `achain` | 1 | $7.6M | ACT (Achain) |
| `deso` | 1 | $6.8M | DESO (Decentralized Social) |
| `redbelly-network-token` | 1 | $6.8M | RBNT (Redbelly Network) |
| `bxn` | 1 | $6.8M | BXN (BXN) |
| `pepecoin-network` | 1 | $6.5M | PEP (Pepecoin) |
| `ahatoken` | 1 | $6.1M | AHT (AhaToken) |
| `evernode` | 1 | $5.8M | EVR (Evernode) |
| `nexacoin` | 1 | $5.7M | NEXA (Nexa) |
| `supra` | 1 | $5.6M | SUPRA (Supra) |
| `saga` | 1 | $5.6M | SAGA (Saga) |
| `internet-computer` | 1 | $5.6M | OGY (ORIGYN) |

> Note: remaining ids fall into three buckets, and none are silently aliased to a real chain: (1) **exchange / fund tokens** with no chain of their own (e.g. `bfusd`, `kucoin-shares`, `gusd`) — the wallet should hold these only where they exist as a contract on a registered chain; (2) **tokenised-equity venues** (`robinhood`) which are not crypto networks; (3) **long-tail L1s** below the market-cap floor (e.g. `nervos-network`, `digibyte`, `zano`) that are phase-2 candidates, not launch scope.