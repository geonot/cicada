import type { Balance, Decimal, Holding, Network, PrefsStorage, TokenId } from "../../adapters";

export interface CachedBalanceSnapshot {
  v: 1;
  /** Epoch milliseconds when this non-secret snapshot was captured. */
  updatedAt: number;
  /** Aggregated USD balance and token breakdown (non-secret). */
  balance: Balance;
  /** Raw token holdings in base units (non-secret; includes frozen flag). */
  holdings?: Holding[];
  /** USD unit price per held token symbol/id at snapshot time (non-secret; dollar tokens at par). */
  prices: Partial<Record<TokenId, string>>;
  /** Native gas coin balances per network in base units (non-secret). */
  native: Partial<Record<Network, Decimal>>;
  /** Networks with non-zero native gas balances. */
  gasNetworks: Network[];
}

export function balanceCachePrefKey(walletId: string): string {
  return `balanceCache:${walletId}`;
}

function isValidSnapshot(value: unknown): value is CachedBalanceSnapshot {
  if (!value || typeof value !== "object") return false;
  const v = value as Partial<CachedBalanceSnapshot>;
  if (v.v !== 1) return false;
  if (typeof v.updatedAt !== "number" || !Number.isFinite(v.updatedAt)) return false;
  if (!v.balance || typeof v.balance !== "object") return false;
  if (!v.balance.total || typeof v.balance.total.micros !== "string") return false;
  if (!v.balance.frozen || typeof v.balance.frozen.micros !== "string") return false;
  if (!Array.isArray(v.balance.rows)) return false;
  if (!v.native || typeof v.native !== "object") return false;
  if (!Array.isArray(v.gasNetworks)) return false;
  return true;
}

export async function readBalanceCache(
  prefs: PrefsStorage,
  walletId: string,
): Promise<CachedBalanceSnapshot | null> {
  const raw = await prefs.get(balanceCachePrefKey(walletId));
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isValidSnapshot(parsed)) return null;
    return {
      ...parsed,
      prices: parsed.prices && typeof parsed.prices === "object" ? parsed.prices : {},
    };
  } catch {
    return null;
  }
}

export async function writeBalanceCache(
  prefs: PrefsStorage,
  walletId: string,
  snapshot: CachedBalanceSnapshot,
): Promise<void> {
  // Store strictly non-secret balance/price data and timestamp via PlatformAdapter.prefs.
  const sanitized: CachedBalanceSnapshot = {
    v: 1,
    updatedAt: snapshot.updatedAt,
    balance: snapshot.balance,
    holdings: snapshot.holdings,
    prices: snapshot.prices,
    native: snapshot.native,
    gasNetworks: snapshot.gasNetworks,
  };
  await prefs.set(balanceCachePrefKey(walletId), JSON.stringify(sanitized));
}

export async function clearBalanceCache(prefs: PrefsStorage, walletId: string): Promise<void> {
  await prefs.delete(balanceCachePrefKey(walletId));
}
