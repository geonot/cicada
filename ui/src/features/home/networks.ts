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

export function isNetwork(value: string): value is Network {
  return (NETWORKS as readonly string[]).includes(value);
}

export function networkLabelKey(network: Network): MessageKey {
  return `network.${network}` as MessageKey;
}

export function usdMicrosToNumber(micros: Decimal): number {
  const n = Number(micros);
  return Number.isFinite(n) ? n / 1_000_000 : 0;
}

export function formatNativeBalance(
  network: Network,
  rawUnits: Decimal,
  formatNumber?: (value: number, options?: Intl.NumberFormatOptions) => string,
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
  // Preserve up to 6 significant fractional digits for readability
  const maxFrac = whole > 0n ? 4 : 6;
  const numeric = Number(`${whole.toString()}.${fracFull}`);
  if (formatNumber && Number.isFinite(numeric)) {
    const formatted = formatNumber(numeric, {
      minimumFractionDigits: 0,
      maximumFractionDigits: maxFrac,
    });
    if (numeric > 0 && formatted === formatNumber(0)) {
      return `<${formatNumber(10 ** -maxFrac, { maximumFractionDigits: maxFrac })} ${meta.symbol}`;
    }
    return `${formatted} ${meta.symbol}`;
  }
  const trimmed = fracFull.slice(0, maxFrac).replace(/0+$/, "");
  if (!trimmed) {
    return whole === 0n ? `<0.${"0".repeat(maxFrac - 1)}1 ${meta.symbol}` : `${whole.toString()} ${meta.symbol}`;
  }
  return `${whole.toString()}.${trimmed} ${meta.symbol}`;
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
