import { useCallback, useEffect, useRef, useState } from "react";
import {
  useCore,
  usePlatform,
  type Balance,
  type Decimal,
  type Network,
  type Query,
  type RpcResponse,
  type TokenId,
} from "../../adapters";
import { readBalanceCache, writeBalanceCache, type CachedBalanceSnapshot } from "./cache";
import {
  DEFAULT_ENDPOINTS,
  NETWORKS,
  extractFailedNetworks,
  loadEndpoints,
  saveEndpoints,
} from "./networks";

export interface DollarBalanceState {
  /** Latest displayed balance, or null when no valid/cached balance is available yet. */
  balance: Balance | null;
  /** Native gas coin balances per network (in base units). */
  native: Partial<Record<Network, Decimal>>;
  /** Networks with non-zero native gas balance. */
  gasNetworks: Network[];
  /** Networks that failed during the most recent fetch attempt. */
  failedNetworks: Network[];
  /** Timestamp (epoch ms) of the currently displayed balance, or null if not yet settled/cached. */
  updatedAt: number | null;
  /** True while network requests are in flight. */
  isLoading: boolean;
  /** Number of networks settled so far in the current load. */
  loadedNetworks: number;
  /** Total number of networks queried in the current load. */
  totalNetworks: number;
  /** True when the browser/platform reports offline. */
  isOffline: boolean;
  /** True when the displayed balance comes from cache or a prior good snapshot after a failed refresh. */
  isStale: boolean;
  /** True when the most recent fetch attempt failed to refresh the balance. */
  refreshError: boolean;
  /** Active per-network RPC endpoints (defaults merged with user overrides). */
  endpoints: Record<Network, string>;
  /** Whether any endpoint differs from its default. */
  hasCustomEndpoints: boolean;
  /** Trigger an explicit balance refresh. */
  refresh(): Promise<void>;
  /** Save custom RPC endpoints via PlatformAdapter.prefs and refresh. */
  updateEndpoints(next: Partial<Record<Network, string>>): Promise<void>;
  /** Reset all RPC endpoints back to defaults and refresh. */
  resetEndpoints(): Promise<void>;
}

interface WalletBalanceRecord {
  walletId: string | null;
  balance: Balance | null;
  native: Partial<Record<Network, Decimal>>;
  gasNetworks: Network[];
  failedNetworks: Network[];
  updatedAt: number | null;
  isLoading: boolean;
  loadedNetworks: number;
  totalNetworks: number;
  isStale: boolean;
  refreshError: boolean;
}

function emptyRecord(walletId: string | null, isLoading: boolean): WalletBalanceRecord {
  return {
    walletId,
    balance: null,
    native: {},
    gasNetworks: [],
    failedNetworks: [],
    updatedAt: null,
    isLoading,
    loadedNetworks: 0,
    totalNetworks: 0,
    isStale: false,
    refreshError: false,
  };
}

function readNavigatorOffline(): boolean {
  if (typeof globalThis.navigator === "undefined") return false;
  return globalThis.navigator.onLine === false;
}

function hasPositiveSpendableBalance(balance: Balance): boolean {
  try {
    return BigInt(balance.total.micros) > 0n;
  } catch {
    return false;
  }
}

function hasPositiveBalance(balance: Balance): boolean {
  try {
    return BigInt(balance.total.micros) > 0n || BigInt(balance.frozen.micros) > 0n;
  } catch {
    return false;
  }
}

function buildDollarPrices(balance: Balance): Partial<Record<TokenId, string>> {
  const prices: Partial<Record<TokenId, string>> = {};
  for (const row of balance.rows) {
    prices[row.token] = "1.00";
  }
  return prices;
}

function responseSucceeded(resp: RpcResponse): boolean {
  return resp.error === undefined && resp.result !== undefined;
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

function isCustomEndpointMap(endpoints: Record<Network, string>): boolean {
  return NETWORKS.some((net) => endpoints[net] !== DEFAULT_ENDPOINTS[net]);
}

export function useDollarBalance(walletId: string | null): DollarBalanceState {
  const core = useCore();
  const platform = usePlatform();

  const [isOffline, setIsOffline] = useState<boolean>(() => readNavigatorOffline());
  const [record, setRecord] = useState<WalletBalanceRecord>(() =>
    emptyRecord(walletId, walletId !== null && !readNavigatorOffline()),
  );
  const [endpoints, setEndpoints] = useState<Record<Network, string>>(() => ({ ...DEFAULT_ENDPOINTS }));

  const runIdRef = useRef<number>(0);
  const lastGoodRef = useRef<CachedBalanceSnapshot | null>(null);
  const endpointsRef = useRef<Record<Network, string>>(endpoints);

  const patchRecord = useCallback(
    (activeWalletId: string, updater: (prev: WalletBalanceRecord) => WalletBalanceRecord) => {
      setRecord((prev) => {
        const base = prev.walletId === activeWalletId ? prev : emptyRecord(activeWalletId, false);
        return updater(base);
      });
    },
    [],
  );

  const fetchIncremental = useCallback(
    async (activeWalletId: string, activeEndpoints: Record<Network, string>, runId: number) => {
      const isStaleRun = () => runIdRef.current !== runId;

      if (readNavigatorOffline()) {
        if (isStaleRun()) return;
        setIsOffline(true);
        patchRecord(activeWalletId, (prev) => ({
          ...prev,
          isLoading: false,
          isStale: lastGoodRef.current !== null,
        }));
        return;
      }

      setIsOffline(false);
      patchRecord(activeWalletId, (prev) => ({
        ...prev,
        isLoading: true,
        refreshError: false,
      }));

      try {
        const [evm, solana, tron] = await Promise.all([
          core.address("eth"),
          core.address("sol"),
          core.address("trx"),
        ]);
        if (isStaleRun()) return;

        const queries = await core.holdingsQueries({ evm, solana, tron });
        if (isStaleRun()) return;

        const grouped = groupQueriesByNetwork(queries);
        const total = grouped.size;
        patchRecord(activeWalletId, (prev) => ({
          ...prev,
          loadedNetworks: 0,
          totalNetworks: total,
        }));

        const responsesById = new Map<string, RpcResponse>();
        let settledCount = 0;
        let succeededNetworkCount = 0;
        const hadPriorGood = lastGoodRef.current !== null;

        // P-1: Each network queries ONLY its own endpoint; never send all addresses to one host.
        const tasks = Array.from(grouped.entries()).map(async ([network, netQueries]) => {
          const singleEndpoint: Partial<Record<Network, string>> = {
            [network]: activeEndpoints[network],
          };
          let netResponses: RpcResponse[];
          try {
            netResponses = await core.runQueries(netQueries, singleEndpoint, platform.fetch);
          } catch (err) {
            const message = err instanceof Error ? err.message : String(err);
            netResponses = netQueries.map((q) => ({
              id: q.id,
              error: { message },
            }));
          }

          if (isStaleRun()) return;

          const anyOk = netResponses.some(responseSucceeded);
          if (anyOk) {
            succeededNetworkCount += 1;
          }
          for (const resp of netResponses) {
            responsesById.set(resp.id, resp);
          }
          settledCount += 1;
          const currentSettled = settledCount;
          patchRecord(activeWalletId, (prev) => ({
            ...prev,
            loadedNetworks: currentSettled,
          }));

          // X-3: On cold load, render partial total as soon as positive spendable holdings arrive
          // (never flashing $0.00 while other networks are still pending).
          if (!hadPriorGood && succeededNetworkCount > 0 && currentSettled < total) {
            try {
              const partialHoldings = await core.holdingsFromResponses(Array.from(responsesById.values()));
              if (isStaleRun()) return;
              const partialBalance = await core.dollarBalance(partialHoldings.holdings);
              if (isStaleRun()) return;

              if (hasPositiveSpendableBalance(partialBalance)) {
                const partialFailed = extractFailedNetworks(partialHoldings.failed);
                patchRecord(activeWalletId, (prev) => ({
                  ...prev,
                  balance: partialBalance,
                  native: partialHoldings.native,
                  gasNetworks: partialHoldings.gasNetworks,
                  failedNetworks: partialFailed,
                  isStale: false,
                }));
              }
            } catch {
              // Wait for subsequent responses or final aggregation.
            }
          }
        });

        await Promise.all(tasks);
        if (isStaleRun()) return;

        const allResponses = Array.from(responsesById.values());
        const finalHoldings = await core.holdingsFromResponses(allResponses);
        if (isStaleRun()) return;

        const failedNets = extractFailedNetworks(finalHoldings.failed);

        // If every network failed, keep the last good value (never show 0) and flag stale/error.
        if (succeededNetworkCount === 0) {
          patchRecord(activeWalletId, (prev) => ({
            ...prev,
            failedNetworks: failedNets,
            refreshError: true,
            isStale: lastGoodRef.current !== null,
            isLoading: false,
          }));
          return;
        }

        const finalBalance = await core.dollarBalance(finalHoldings.holdings);
        if (isStaleRun()) return;

        // If a prior good snapshot had holdings on a network that failed now and live total dropped to 0,
        // keep the last good value instead of flashing 0.
        const prior = lastGoodRef.current;
        if (
          prior &&
          !hasPositiveBalance(finalBalance) &&
          hasPositiveBalance(prior.balance) &&
          failedNets.length > 0 &&
          prior.balance.rows.some((row) => failedNets.includes(row.network))
        ) {
          patchRecord(activeWalletId, (prev) => ({
            ...prev,
            failedNetworks: failedNets,
            refreshError: true,
            isStale: true,
            isLoading: false,
          }));
          return;
        }

        const now = Date.now();
        const snapshot: CachedBalanceSnapshot = {
          v: 1,
          updatedAt: now,
          balance: finalBalance,
          prices: buildDollarPrices(finalBalance),
          native: finalHoldings.native,
          gasNetworks: finalHoldings.gasNetworks,
        };

        lastGoodRef.current = snapshot;
        patchRecord(activeWalletId, (prev) => ({
          ...prev,
          balance: finalBalance,
          native: finalHoldings.native,
          gasNetworks: finalHoldings.gasNetworks,
          failedNetworks: failedNets,
          updatedAt: now,
          isStale: false,
          refreshError: false,
          isLoading: false,
        }));

        await writeBalanceCache(platform.prefs, activeWalletId, snapshot);
      } catch {
        if (isStaleRun()) return;
        patchRecord(activeWalletId, (prev) => ({
          ...prev,
          refreshError: true,
          isStale: lastGoodRef.current !== null,
          isLoading: false,
        }));
      }
    },
    [core, patchRecord, platform],
  );

  // Hydrate from wallet-scoped PlatformAdapter.prefs cache, then fetch incrementally if online.
  useEffect(() => {
    const runId = ++runIdRef.current;
    lastGoodRef.current = null;

    if (!walletId) {
      return;
    }

    const activeWalletId = walletId;

    async function hydrateAndFetch() {
      const [storedEndpoints, cached] = await Promise.all([
        loadEndpoints(platform.prefs),
        readBalanceCache(platform.prefs, activeWalletId),
      ]);
      if (runIdRef.current !== runId) return;

      setEndpoints(storedEndpoints);
      endpointsRef.current = storedEndpoints;

      const offline = readNavigatorOffline();
      setIsOffline(offline);

      if (cached) {
        lastGoodRef.current = cached;
        setRecord({
          walletId: activeWalletId,
          balance: cached.balance,
          native: cached.native,
          gasNetworks: cached.gasNetworks,
          failedNetworks: [],
          updatedAt: cached.updatedAt,
          isLoading: !offline,
          loadedNetworks: 0,
          totalNetworks: 0,
          isStale: true,
          refreshError: false,
        });
      } else {
        setRecord(emptyRecord(activeWalletId, !offline));
      }

      if (offline) {
        return;
      }

      await fetchIncremental(activeWalletId, storedEndpoints, runId);
    }

    void hydrateAndFetch();

    return () => {
      if (runIdRef.current === runId) {
        runIdRef.current += 1;
      }
    };
  }, [fetchIncremental, platform.prefs, walletId]);

  // Listen to browser online/offline transitions
  useEffect(() => {
    const onOffline = () => {
      setIsOffline(true);
      if (walletId && lastGoodRef.current !== null) {
        patchRecord(walletId, (prev) => ({ ...prev, isStale: true }));
      }
    };
    const onOnline = () => {
      setIsOffline(false);
      if (walletId) {
        const runId = ++runIdRef.current;
        void fetchIncremental(walletId, endpointsRef.current, runId);
      }
    };

    window.addEventListener("offline", onOffline);
    window.addEventListener("online", onOnline);
    return () => {
      window.removeEventListener("offline", onOffline);
      window.removeEventListener("online", onOnline);
    };
  }, [fetchIncremental, patchRecord, walletId]);

  const refresh = useCallback(async () => {
    if (!walletId) return;
    const runId = ++runIdRef.current;
    await fetchIncremental(walletId, endpointsRef.current, runId);
  }, [fetchIncremental, walletId]);

  const updateEndpoints = useCallback(
    async (next: Partial<Record<Network, string>>) => {
      const saved = await saveEndpoints(platform.prefs, next);
      setEndpoints(saved);
      endpointsRef.current = saved;
      if (walletId && !readNavigatorOffline()) {
        const runId = ++runIdRef.current;
        await fetchIncremental(walletId, saved, runId);
      }
    },
    [fetchIncremental, platform.prefs, walletId],
  );

  const resetEndpoints = useCallback(async () => {
    const saved = await saveEndpoints(platform.prefs, {});
    setEndpoints(saved);
    endpointsRef.current = saved;
    if (walletId && !readNavigatorOffline()) {
      const runId = ++runIdRef.current;
      await fetchIncremental(walletId, saved, runId);
    }
  }, [fetchIncremental, platform.prefs, walletId]);

  // Scope strictly to the active walletId so a wallet switch never renders another wallet's data.
  const active =
    record.walletId === walletId ? record : emptyRecord(walletId, walletId !== null && !isOffline);

  return {
    balance: active.balance,
    native: active.native,
    gasNetworks: active.gasNetworks,
    failedNetworks: active.failedNetworks,
    updatedAt: active.updatedAt,
    isLoading: active.isLoading,
    loadedNetworks: active.loadedNetworks,
    totalNetworks: active.totalNetworks,
    isOffline,
    isStale: active.isStale,
    refreshError: active.refreshError,
    endpoints,
    hasCustomEndpoints: isCustomEndpointMap(endpoints),
    refresh,
    updateEndpoints,
    resetEndpoints,
  };
}
