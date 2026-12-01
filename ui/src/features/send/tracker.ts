import { useCallback, useEffect, useRef, useState } from "react";
import {
  useCore,
  usePlatform,
  type CoreAdapter,
  type Decimal,
  type Network,
  type PlatformAdapter,
  type PrefsStorage,
  type TokenId,
  type TxStatus,
} from "../../adapters";
import { isNetwork } from "../home/networks";

export const DEFAULT_POLL_INTERVAL_MS = 2_000;
const MAX_STORED_TRANSFERS = 50;

/**
 * Strictly non-secret transfer record cached in PlatformAdapter.prefs, keyed by wallet fingerprint.
 * Never store private keys, mnemonics, passphrases, or raw signed transactions here.
 */
export interface TrackedTransfer {
  v: 1;
  id: string;
  txHash: string;
  network: Network;
  token: TokenId;
  /** Exact USD amount in integer micros (never JS float). */
  amountUsdMicros: Decimal;
  recipient: string;
  gasless: boolean;
  status: TxStatus["state"];
  block?: number;
  error?: string;
  createdAt: number;
  updatedAt: number;
}

export function txHistoryPrefKey(walletId: string): string {
  return `txHistory:${walletId}`;
}

function isValidTransfer(value: unknown): value is TrackedTransfer {
  if (!value || typeof value !== "object") return false;
  const v = value as Partial<TrackedTransfer>;
  if (v.v !== 1) return false;
  if (typeof v.id !== "string" || !v.id) return false;
  if (typeof v.txHash !== "string" || !v.txHash) return false;
  if (typeof v.network !== "string" || !isNetwork(v.network)) return false;
  if (typeof v.token !== "string" || !v.token) return false;
  if (typeof v.amountUsdMicros !== "string" || !/^\d+$/.test(v.amountUsdMicros)) return false;
  if (typeof v.recipient !== "string") return false;
  if (typeof v.gasless !== "boolean") return false;
  if (v.status !== "pending" && v.status !== "confirmed" && v.status !== "failed") return false;
  if (typeof v.createdAt !== "number" || !Number.isFinite(v.createdAt)) return false;
  if (typeof v.updatedAt !== "number" || !Number.isFinite(v.updatedAt)) return false;
  return true;
}

export async function readTrackedTransfers(prefs: PrefsStorage, walletId: string): Promise<TrackedTransfer[]> {
  const raw = await prefs.get(txHistoryPrefKey(walletId));
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isValidTransfer).slice(0, MAX_STORED_TRANSFERS);
  } catch {
    return [];
  }
}

export async function writeTrackedTransfers(
  prefs: PrefsStorage,
  walletId: string,
  transfers: readonly TrackedTransfer[],
): Promise<void> {
  const sanitized: TrackedTransfer[] = transfers.slice(0, MAX_STORED_TRANSFERS).map((item) => ({
    v: 1,
    id: item.id,
    txHash: item.txHash,
    network: item.network,
    token: item.token,
    amountUsdMicros: item.amountUsdMicros,
    recipient: item.recipient,
    gasless: item.gasless,
    status: item.status,
    ...(item.block !== undefined ? { block: item.block } : {}),
    ...(item.error !== undefined ? { error: item.error } : {}),
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
  }));
  await prefs.set(txHistoryPrefKey(walletId), JSON.stringify(sanitized));
}

export function mergeTrackedTransfers(
  existing: readonly TrackedTransfer[],
  incoming: readonly TrackedTransfer[],
): TrackedTransfer[] {
  const byId = new Map<string, TrackedTransfer>();
  for (const item of existing) {
    byId.set(item.id, item);
  }
  for (const item of incoming) {
    byId.set(item.id, item);
  }
  return Array.from(byId.values())
    .sort((a, b) => b.createdAt - a.createdAt)
    .slice(0, MAX_STORED_TRANSFERS);
}

/**
 * Polls a single transaction's status via the core's statusQuery / statusResult against ONLY its network endpoint (P-1).
 */
export async function pollSingleTransferStatus(
  core: CoreAdapter,
  platform: PlatformAdapter,
  transfer: TrackedTransfer,
  endpoints: Record<Network, string>,
): Promise<TrackedTransfer> {
  const query = await core.statusQuery(transfer.network, transfer.txHash);
  const responses = await core.runQueries(
    [query],
    { [transfer.network]: endpoints[transfer.network] },
    platform.fetch,
  );
  const response = responses[0];
  if (!response) {
    return transfer;
  }
  const nextStatus = await core.statusResult(transfer.network, response);
  return {
    ...transfer,
    status: nextStatus.state,
    ...(nextStatus.block !== undefined ? { block: nextStatus.block } : {}),
    ...(nextStatus.error !== undefined ? { error: nextStatus.error } : {}),
    updatedAt: Date.now(),
  };
}

export interface TransferTrackerState {
  transfers: TrackedTransfer[];
  isPolling: boolean;
  recordTransfers(items: readonly TrackedTransfer[]): Promise<void>;
  pollPending(targetIds?: readonly string[]): Promise<TrackedTransfer[]>;
}

interface WalletTransfersRecord {
  walletId: string | null;
  transfers: TrackedTransfer[];
}

export function useTransferTracker(
  walletId: string | null,
  endpoints: Record<Network, string>,
  pollIntervalMs: number = DEFAULT_POLL_INTERVAL_MS,
): TransferTrackerState {
  const core = useCore();
  const platform = usePlatform();

  const [record, setRecord] = useState<WalletTransfersRecord>({ walletId, transfers: [] });
  const [isPolling, setIsPolling] = useState(false);

  const transfersRef = useRef<TrackedTransfer[]>([]);
  const endpointsRef = useRef<Record<Network, string>>(endpoints);
  const walletIdRef = useRef<string | null>(walletId);
  const pollingRef = useRef(false);

  useEffect(() => {
    endpointsRef.current = endpoints;
  }, [endpoints]);

  useEffect(() => {
    walletIdRef.current = walletId;
  }, [walletId]);

  const pollPending = useCallback(
    async (targetIds?: readonly string[]): Promise<TrackedTransfer[]> => {
      const activeWalletId = walletIdRef.current;
      if (!activeWalletId || pollingRef.current) {
        return transfersRef.current;
      }
      if (typeof globalThis.navigator !== "undefined" && globalThis.navigator.onLine === false) {
        return transfersRef.current;
      }

      const current = transfersRef.current;
      const pending = current.filter(
        (tx) => tx.status === "pending" && (!targetIds || targetIds.includes(tx.id)),
      );
      if (pending.length === 0) {
        return current;
      }

      pollingRef.current = true;
      setIsPolling(true);
      try {
        const updates = await Promise.all(
          pending.map(async (tx) => {
            try {
              return await pollSingleTransferStatus(core, platform, tx, endpointsRef.current);
            } catch {
              return tx;
            }
          }),
        );

        if (walletIdRef.current !== activeWalletId) {
          return [];
        }

        const merged = mergeTrackedTransfers(transfersRef.current, updates);
        transfersRef.current = merged;
        setRecord({ walletId: activeWalletId, transfers: merged });
        await writeTrackedTransfers(platform.prefs, activeWalletId, merged);
        return merged;
      } finally {
        pollingRef.current = false;
        setIsPolling(false);
      }
    },
    [core, platform],
  );

  // Hydrate persisted transfers for the active wallet on mount / wallet change.
  useEffect(() => {
    let active = true;
    transfersRef.current = [];

    if (!walletId) {
      return;
    }

    const activeWalletId = walletId;

    async function hydrate() {
      const stored = await readTrackedTransfers(platform.prefs, activeWalletId);
      if (!active || walletIdRef.current !== activeWalletId) return;
      transfersRef.current = stored;
      setRecord({ walletId: activeWalletId, transfers: stored });
      if (stored.some((tx) => tx.status === "pending")) {
        void pollPending();
      }
    }

    void hydrate();
    return () => {
      active = false;
    };
  }, [platform.prefs, pollPending, walletId]);

  const activeTransfers = record.walletId === walletId ? record.transfers : [];
  const hasPending = activeTransfers.some((tx) => tx.status === "pending");

  // Periodic polling while any tracked transfer is pending.
  useEffect(() => {
    if (!walletId || !hasPending || pollIntervalMs <= 0) {
      return;
    }
    const timer = setInterval(() => {
      void pollPending();
    }, pollIntervalMs);
    return () => clearInterval(timer);
  }, [hasPending, pollIntervalMs, pollPending, walletId]);

  const recordTransfers = useCallback(
    async (items: readonly TrackedTransfer[]) => {
      const activeWalletId = walletIdRef.current;
      if (!activeWalletId || items.length === 0) return;
      const merged = mergeTrackedTransfers(transfersRef.current, items);
      transfersRef.current = merged;
      setRecord({ walletId: activeWalletId, transfers: merged });
      await writeTrackedTransfers(platform.prefs, activeWalletId, merged);
    },
    [platform.prefs],
  );

  return {
    transfers: activeTransfers,
    isPolling,
    recordTransfers,
    pollPending,
  };
}
