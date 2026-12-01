import {
  WalletLockedError,
  nowSeconds,
  type CoreAdapter,
  type Network,
  type PlatformAdapter,
  type PreparedLeg,
} from "../../adapters";
import type { TrackedTransfer } from "./tracker";

export interface SubmitLegsResult {
  submitted: TrackedTransfer[];
  error?: string;
}

function makeTransferId(network: Network, txHash: string, index: number): string {
  return `${network}:${txHash}:${index}`;
}

async function submitGaslessAuthorization(
  platform: PlatformAdapter,
  relayerUrl: string,
  authPayload: unknown,
): Promise<string> {
  if (!relayerUrl.trim()) {
    throw new Error("No relayer endpoint configured");
  }
  const response = await platform.fetch(relayerUrl, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(authPayload),
  });
  const body = (await response.json().catch(() => null)) as Record<string, unknown> | null;
  if (!response.ok) {
    const msg =
      (body && typeof body.error === "string" && body.error) ||
      (body && typeof body.message === "string" && body.message) ||
      `HTTP ${response.status}`;
    throw new Error(msg);
  }
  const txid =
    (body && typeof body.txid === "string" && body.txid) ||
    (body && typeof body.txHash === "string" && body.txHash) ||
    (body && typeof body.hash === "string" && body.hash);
  if (!txid) {
    throw new Error("Relayer response did not include a transaction ID");
  }
  return txid;
}

/**
 * Signs and submits each prepared leg via the Rust core and PlatformAdapter.
 * - Gasless legs: signUsdAuthorization -> relayer POST.
 * - On-chain legs: signTransaction -> broadcastQuery -> per-network runQueries -> broadcastResult.
 * Aborts immediately with WalletLockedError if the wallet locks at any step.
 */
export async function submitPreparedLegs(
  core: CoreAdapter,
  platform: PlatformAdapter,
  legs: readonly PreparedLeg[],
  recipientDisplay: string,
  endpoints: Record<Network, string>,
  relayerUrl: string,
  now: number = nowSeconds(),
): Promise<SubmitLegsResult> {
  const submitted: TrackedTransfer[] = [];

  for (const [i, leg] of legs.entries()) {
    if (!core.isUnlocked()) {
      throw new WalletLockedError();
    }

    const usd = await core.parseUsd(leg.usd);

    if (leg.gasless) {
      const auth = await core.signUsdAuthorization(leg.authorization, now);
      if (!core.isUnlocked()) {
        throw new WalletLockedError();
      }
      try {
        const txHash = await submitGaslessAuthorization(platform, relayerUrl, auth);
        const ts = Date.now();
        submitted.push({
          v: 1,
          id: makeTransferId(leg.network, txHash, i),
          txHash,
          network: leg.network,
          token: leg.token,
          amountUsdMicros: usd.micros,
          recipient: recipientDisplay,
          gasless: true,
          status: "pending",
          createdAt: ts,
          updatedAt: ts,
        });
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        return { submitted, error: message };
      }
      continue;
    }

    const signed = await core.signTransaction(leg.chain, leg.tx);
    if (!core.isUnlocked()) {
      throw new WalletLockedError();
    }
    try {
      const query = await core.broadcastQuery(leg.network, signed.raw);
      const responses = await core.runQueries(
        [query],
        { [leg.network]: endpoints[leg.network] },
        platform.fetch,
      );
      const response = responses[0];
      if (!response) {
        throw new Error(`No broadcast response from ${leg.network}`);
      }
      const txHash = await core.broadcastResult(leg.network, response);
      const ts = Date.now();
      submitted.push({
        v: 1,
        id: makeTransferId(leg.network, txHash, i),
        txHash,
        network: leg.network,
        token: leg.token,
        amountUsdMicros: usd.micros,
        recipient: recipientDisplay,
        gasless: false,
        status: "pending",
        createdAt: ts,
        updatedAt: ts,
      });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      return { submitted, error: message };
    }
  }

  return { submitted };
}
