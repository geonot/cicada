import type { CoreAdapter, Decimal, Network, Usd } from "../../adapters";
import type { MessageKey } from "../../i18n";
import { NATIVE_COIN_META } from "../home/networks";

/**
 * Reference native coin USD prices expressed as exact BigInt USD micros per 1 whole native unit
 * (1 USD = 1_000_000 micros). Used purely for exact BigInt fee USD estimates — never JS float.
 */
export const NATIVE_USD_MICROS_PER_COIN: Record<Network, bigint> = {
  ethereum: 3_000_000_000n, // $3,000.00 / ETH
  base: 3_000_000_000n, // $3,000.00 / ETH
  arbitrum: 3_000_000_000n, // $3,000.00 / ETH
  optimism: 3_000_000_000n, // $3,000.00 / ETH
  polygon: 500_000n, // $0.50 / POL
  avalanche: 30_000_000n, // $30.00 / AVAX
  bsc: 600_000_000n, // $600.00 / BNB
  solana: 150_000_000n, // $150.00 / SOL
  tron: 150_000n, // $0.15 / TRX
};

/**
 * Strict decimal pattern for user-entered USD strings:
 * - optional leading `$`
 * - non-negative integer (plain digits or 3-digit comma groups, no leading zero on multi-digit ints)
 * - optional decimal point followed by 1..6 ASCII digits
 * Explicitly rejects negatives, exponents (`1e2`), NaN/Infinity, expressions (`0.1+0.2`), trailing `.`, and >6 decimals.
 */
const STRICT_USD_PATTERN = /^\$?(?:0|[1-9]\d{0,12}|[1-9]\d{0,2}(?:,\d{3})+)(?:\.\d{1,6})?$/;

export type AmountParseResult =
  | { ok: true; usd: Usd }
  | { ok: false; errorKey: MessageKey };

/**
 * Validates raw USD text without ever touching JS floating point, then parses through the Rust core.
 */
export async function parseStrictUsdAmount(core: CoreAdapter, raw: string): Promise<AmountParseResult> {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { ok: false, errorKey: "send.error.amountRequired" };
  }
  if (!STRICT_USD_PATTERN.test(trimmed)) {
    return { ok: false, errorKey: "send.error.amountInvalid" };
  }
  try {
    const usd = await core.parseUsd(trimmed);
    if (BigInt(usd.micros) <= 0n) {
      return { ok: false, errorKey: "send.error.amountZero" };
    }
    return { ok: true, usd };
  } catch {
    return { ok: false, errorKey: "send.error.amountInvalid" };
  }
}

/**
 * Converts a native base-unit fee amount into estimated USD micros using exact BigInt ceiling division.
 * Never uses JS floating-point arithmetic.
 */
export function estimateNativeFeeUsdMicros(network: Network, rawUnits: Decimal): bigint {
  if (!/^\d+$/.test(rawUnits)) {
    return 0n;
  }
  const units = BigInt(rawUnits);
  if (units <= 0n) {
    return 0n;
  }
  const decimals = NATIVE_COIN_META[network].decimals;
  const divisor = 10n ** BigInt(decimals);
  const priceMicros = NATIVE_USD_MICROS_PER_COIN[network];
  // Ceiling division so any non-zero fee never silently truncates to 0 micros.
  return (units * priceMicros + (divisor - 1n)) / divisor;
}

export function sumMicros(values: readonly bigint[]): bigint {
  let total = 0n;
  for (const v of values) {
    total += v;
  }
  return total;
}

export function addMicrosDecimal(baseMicros: Decimal, extraMicros: bigint): Decimal {
  return (BigInt(baseMicros) + extraMicros).toString();
}
