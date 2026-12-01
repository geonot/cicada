import type { Decimal, Network, PrefsStorage } from "../../adapters";
import type { MessageKey } from "../../i18n";

export const NETWORKS: readonly Network[] = [
  "ethereum",
  "base",
  "arbitrum",
  "optimism",
  "polygon",
  "avalanche",
  "bsc",
  "solana",
  "tron",
] as const;

export const DEFAULT_ENDPOINTS: Record<Network, string> = {
  ethereum: "https://ethereum-rpc.publicnode.com",
  base: "https://mainnet.base.org",
  arbitrum: "https://arb1.arbitrum.io/rpc",
  optimism: "https://mainnet.optimism.io",
  polygon: "https://polygon-bor-rpc.publicnode.com",
  avalanche: "https://api.avax.network/ext/bc/C/rpc",
  bsc: "https://bsc-dataseed.bnbchain.org",
  solana: "https://api.mainnet-beta.solana.com",
  tron: "https://api.trongrid.io",
};

export interface NativeCoinMeta {
  symbol: string;
  decimals: number;
  unit: "wei" | "lamports" | "sun";
}

export const NATIVE_COIN_META: Record<Network, NativeCoinMeta> = {
  ethereum: { symbol: "ETH", decimals: 18, unit: "wei" },
  base: { symbol: "ETH", decimals: 18, unit: "wei" },
  arbitrum: { symbol: "ETH", decimals: 18, unit: "wei" },
  optimism: { symbol: "ETH", decimals: 18, unit: "wei" },
  polygon: { symbol: "POL", decimals: 18, unit: "wei" },
  avalanche: { symbol: "AVAX", decimals: 18, unit: "wei" },
  bsc: { symbol: "BNB", decimals: 18, unit: "wei" },
  solana: { symbol: "SOL", decimals: 9, unit: "lamports" },
  tron: { symbol: "TRX", decimals: 6, unit: "sun" },
};

export const ENDPOINTS_PREF_KEY = "rpcEndpoints";
export const RELAYER_PREF_KEY = "relayerUrl";
export const DEFAULT_RELAYER_URL = "https://relayer.cicada.cash/v1/relay";

export function isNetwork(value: string): value is Network {
  return (NETWORKS as readonly string[]).includes(value);
}

export function networkLabelKey(network: Network): MessageKey {
  return `network.${network}` as MessageKey;
}

/**
 * Formats a base-unit native balance using exact BigInt arithmetic (never JS float).
 */
export function formatNativeBalance(
  network: Network,
  rawUnits: Decimal,
  formatDecimal?: (value: string, options?: Intl.NumberFormatOptions) => string,
): string {
  const meta = NATIVE_COIN_META[network];
  if (!/^\d+$/.test(rawUnits)) {
    return `0 ${meta.symbol}`;
  }
  const units = BigInt(rawUnits);
  if (units === 0n) {
    return `0 ${meta.symbol}`;
  }
  const divisor = 10n ** BigInt(meta.decimals);
  const whole = units / divisor;
  const remainder = units % divisor;
  const fracFull = remainder.toString().padStart(meta.decimals, "0");
  const maxFrac = whole > 0n ? 4 : 6;
  const truncated = fracFull.slice(0, maxFrac);
  const trimmed = truncated.replace(/0+$/, "");

  if (whole === 0n && trimmed.length === 0) {
    const smallest = `0.${"0".repeat(maxFrac - 1)}1`;
    const renderedSmallest = formatDecimal
      ? formatDecimal(smallest, { minimumFractionDigits: maxFrac, maximumFractionDigits: maxFrac })
      : smallest;
    return `<${renderedSmallest} ${meta.symbol}`;
  }

  const decimalStr = trimmed.length > 0 ? `${whole.toString()}.${trimmed}` : whole.toString();
  if (formatDecimal) {
    const formatted = formatDecimal(decimalStr, {
      minimumFractionDigits: 0,
      maximumFractionDigits: maxFrac,
    });
    return `${formatted} ${meta.symbol}`;
  }
  return `${decimalStr} ${meta.symbol}`;
}

export async function loadRelayerUrl(prefs: PrefsStorage): Promise<string> {
  const raw = await prefs.get(RELAYER_PREF_KEY);
  if (raw && validateEndpointUrl(raw)) {
    return raw.trim();
  }
  return DEFAULT_RELAYER_URL;
}

export async function saveRelayerUrl(prefs: PrefsStorage, url: string): Promise<string> {
  const trimmed = url.trim();
  if (!trimmed || trimmed === DEFAULT_RELAYER_URL || !validateEndpointUrl(trimmed)) {
    await prefs.delete(RELAYER_PREF_KEY);
    return DEFAULT_RELAYER_URL;
  }
  await prefs.set(RELAYER_PREF_KEY, trimmed);
  return trimmed;
}

export function validateEndpointUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return false;
  }
  if (parsed.protocol === "https:") {
    return Boolean(parsed.hostname);
  }
  if (parsed.protocol === "http:") {
    return parsed.hostname === "localhost" || parsed.hostname === "127.0.0.1" || parsed.hostname === "[::1]";
  }
  return false;
}

export async function loadEndpoints(prefs: PrefsStorage): Promise<Record<Network, string>> {
  const merged: Record<Network, string> = { ...DEFAULT_ENDPOINTS };
  const raw = await prefs.get(ENDPOINTS_PREF_KEY);
  if (!raw) return merged;
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object") return merged;
    for (const net of NETWORKS) {
      const candidate = (parsed as Record<string, unknown>)[net];
      if (typeof candidate === "string" && validateEndpointUrl(candidate)) {
        merged[net] = candidate.trim();
      }
    }
  } catch {
    // Ignore malformed stored preferences and fall back to defaults.
  }
  return merged;
}

export async function saveEndpoints(
  prefs: PrefsStorage,
  next: Partial<Record<Network, string>>,
): Promise<Record<Network, string>> {
  const overrides: Partial<Record<Network, string>> = {};
  const merged: Record<Network, string> = { ...DEFAULT_ENDPOINTS };
  for (const net of NETWORKS) {
    const candidate = next[net]?.trim();
    if (candidate && candidate !== DEFAULT_ENDPOINTS[net] && validateEndpointUrl(candidate)) {
      overrides[net] = candidate;
      merged[net] = candidate;
    }
  }
  if (Object.keys(overrides).length === 0) {
    await prefs.delete(ENDPOINTS_PREF_KEY);
  } else {
    await prefs.set(ENDPOINTS_PREF_KEY, JSON.stringify(overrides));
  }
  return merged;
}

export function extractFailedNetworks(failed: readonly { id: string }[]): Network[] {
  const seen = new Set<Network>();
  for (const item of failed) {
    const parts = item.id.split(":");
    const net = parts[1];
    if (net && isNetwork(net)) {
      seen.add(net);
    }
  }
  return NETWORKS.filter((n) => seen.has(n));
}
