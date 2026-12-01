import {
  nowSeconds,
  type Addresses,
  type CoreAdapter,
  type Decimal,
  type Json,
  type Network,
  type Plan,
  type PlatformAdapter,
  type PreparedLeg,
  type Query,
  type RpcResponse,
} from "../../adapters";
import { addMicrosDecimal, estimateNativeFeeUsdMicros, sumMicros } from "./amounts";

export interface PreparedLegSummary {
  leg: PreparedLeg;
  feeUsdMicros: bigint;
  nativeFeeUnits: Decimal;
}

export interface PreparedQuoteSummary {
  legs: PreparedLegSummary[];
  networks: Network[];
  allGasless: boolean;
  amountUsdMicros: Decimal;
  totalFeeUsdMicros: Decimal;
  totalUsdMicros: Decimal;
  nativeFeesByNetwork: Partial<Record<Network, Decimal>>;
}

function stableTxSignature(tx: Json): Record<string, unknown> {
  if (!tx || typeof tx !== "object" || Array.isArray(tx)) {
    return {};
  }
  const obj = tx as Record<string, Json>;
  // Capture route, recipient, amount, and fee-bearing parameters (excluding volatile wall-clock timestamps).
  return {
    to: obj.to ?? null,
    amount: obj.amount ?? null,
    token: obj.token ?? null,
    mint: obj.mint ?? null,
    nonce: obj.nonce ?? null,
    gas: obj.gas ?? null,
    maxFeePerGas: obj.maxFeePerGas ?? null,
    maxPriorityFeePerGas: obj.maxPriorityFeePerGas ?? null,
    computeUnitLimit: obj.computeUnitLimit ?? null,
    computeUnitPrice: obj.computeUnitPrice ?? null,
    feeLimit: obj.feeLimit ?? null,
  };
}

/**
 * Deterministic canonical signature of a prepared plan used to detect any fee, nonce,
 * or route change between Confirm and Sign (forcing re-confirmation).
 */
export function quoteSignature(legs: readonly PreparedLeg[]): string {
  const canonical = legs.map((leg) => {
    if (leg.gasless) {
      return {
        token: leg.token,
        network: leg.network,
        usd: leg.usd,
        gasless: true,
        to: leg.authorization.to,
        amount: leg.authorization.amount,
      };
    }
    return {
      token: leg.token,
      network: leg.network,
      usd: leg.usd,
      gasless: false,
      chain: leg.chain,
      maxFee: leg.maxFee,
      tx: stableTxSignature(leg.tx),
    };
  });
  return JSON.stringify(canonical);
}

/**
 * Summarizes prepared legs using exact BigInt arithmetic (never JS floats).
 */
export function summarizePreparedLegs(amountUsdMicros: Decimal, legs: readonly PreparedLeg[]): PreparedQuoteSummary {
  const networkSet = new Set<Network>();
  const nativeTotals = new Map<Network, bigint>();
  const feeMicrosList: bigint[] = [];
  const legSummaries: PreparedLegSummary[] = [];

  for (const leg of legs) {
    networkSet.add(leg.network);
    if (leg.gasless) {
      legSummaries.push({
        leg,
        feeUsdMicros: 0n,
        nativeFeeUnits: "0",
      });
    } else {
      const feeUnits = /^\d+$/.test(leg.maxFee.amount) ? BigInt(leg.maxFee.amount) : 0n;
      const prev = nativeTotals.get(leg.network) ?? 0n;
      nativeTotals.set(leg.network, prev + feeUnits);

      const feeUsdMicros = estimateNativeFeeUsdMicros(leg.network, leg.maxFee.amount);
      feeMicrosList.push(feeUsdMicros);
      legSummaries.push({
        leg,
        feeUsdMicros,
        nativeFeeUnits: leg.maxFee.amount,
      });
    }
  }

  const totalFeeMicrosBig = sumMicros(feeMicrosList);
  const nativeFeesByNetwork: Partial<Record<Network, Decimal>> = {};
  for (const [net, total] of nativeTotals.entries()) {
    nativeFeesByNetwork[net] = total.toString();
  }

  return {
    legs: legSummaries,
    networks: Array.from(networkSet),
    allGasless: legs.length > 0 && legs.every((l) => l.gasless),
    amountUsdMicros,
    totalFeeUsdMicros: totalFeeMicrosBig.toString(),
    totalUsdMicros: addMicrosDecimal(amountUsdMicros, totalFeeMicrosBig),
    nativeFeesByNetwork,
  };
}

function groupQueriesByNetwork(queries: readonly Query[]): Map<Network, Query[]> {
  const grouped = new Map<Network, Query[]>();
  for (const q of queries) {
    const existing = grouped.get(q.network);
    if (existing) {
      existing.push(q);
    } else {
      grouped.set(q.network, [q]);
    }
  }
  return grouped;
}

/**
 * Executes prepareQueries per-network (P-1 host isolation) and prepares executable legs via the core.
 */
export async function preparePlanLegs(
  core: CoreAdapter,
  platform: PlatformAdapter,
  plan: Plan,
  addresses: Addresses,
  endpoints: Record<Network, string>,
  now: number = nowSeconds(),
): Promise<PreparedLeg[]> {
  const queries = await core.prepareQueries(plan, addresses);
  let responses: RpcResponse[] = [];

  if (queries.length > 0) {
    const grouped = groupQueriesByNetwork(queries);
    const perNetwork = await Promise.all(
      Array.from(grouped.entries()).map(async ([network, netQueries]) => {
        const singleEndpoint: Partial<Record<Network, string>> = {
          [network]: endpoints[network],
        };
        return core.runQueries(netQueries, singleEndpoint, platform.fetch);
      }),
    );
    responses = perNetwork.flat();
  }

  return core.prepareSend(plan, addresses, responses, now);
}
