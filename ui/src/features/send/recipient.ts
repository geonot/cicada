import {
  nowSeconds,
  type ChainId,
  type CoreAdapter,
  type PayRequest,
  type Rail,
} from "../../adapters";
import type { MessageKey } from "../../i18n";

export type RecipientNetworkFilter = "auto" | "evm" | "solana" | "tron";

export type DollarRailGroup = "evm" | "solana" | "tron";

export interface ResolvedAddressRecipient {
  kind: "address";
  /** Full normalized address displayed on Confirm screen. */
  display: string;
  address: string;
  networkGroup: DollarRailGroup;
  rails: Rail[];
}

export interface ResolvedPayRequestRecipient {
  kind: "pay_request";
  /** Recipient name (if provided) or primary rail address. */
  display: string;
  uri: string;
  payRequest: PayRequest;
  rails: Rail[];
}

export type ResolvedRecipient = ResolvedAddressRecipient | ResolvedPayRequestRecipient;

export type ResolveRecipientResult =
  | { ok: true; recipient: ResolvedRecipient }
  | {
      ok: false;
      errorKey: MessageKey;
      errorParams?: Record<string, string>;
      code: "recipient_required" | "invalid_address" | "wrong_network" | "unsupported_chain" | "invalid_pay_request";
    };

const DOLLAR_CHAINS: readonly { chain: ChainId; group: DollarRailGroup }[] = [
  { chain: "eth", group: "evm" },
  { chain: "sol", group: "solana" },
  { chain: "trx", group: "tron" },
];

const NON_DOLLAR_CHAINS: readonly ChainId[] = [
  "btc",
  "bch",
  "ltc",
  "doge",
  "xrp",
  "xlm",
  "sui",
  "apt",
  "near",
  "ton",
];

const GROUP_TO_CHAIN: Record<DollarRailGroup, ChainId> = {
  evm: "eth",
  solana: "sol",
  tron: "trx",
};

export function chainLabelKey(chainOrGroup: ChainId | DollarRailGroup): MessageKey {
  if (chainOrGroup === "eth" || chainOrGroup === "evm") return "chain.evm";
  if (chainOrGroup === "sol" || chainOrGroup === "solana") return "chain.solana";
  if (chainOrGroup === "trx" || chainOrGroup === "tron") return "chain.tron";
  return `chain.${chainOrGroup}` as MessageKey;
}

function railMatchesGroup(rail: Rail, group: DollarRailGroup): boolean {
  if (group === "solana") return rail.network === "solana";
  if (group === "tron") return rail.network === "tron";
  return rail.network !== "solana" && rail.network !== "tron";
}

function groupForRail(rail: Rail): DollarRailGroup {
  if (rail.network === "solana") return "solana";
  if (rail.network === "tron") return "tron";
  return "evm";
}

function looksLikeNearAddress(address: string): boolean {
  return (
    address.endsWith(".near") ||
    address.endsWith(".testnet") ||
    /^[0-9a-f]{64}$/.test(address)
  );
}

async function detectAnyChain(
  core: CoreAdapter,
  address: string,
  excludeChain?: ChainId,
): Promise<{ chain: ChainId; normalized: string } | null> {
  const candidates: ChainId[] = [
    ...DOLLAR_CHAINS.map((c) => c.chain),
    ...NON_DOLLAR_CHAINS,
  ].filter((c) => c !== excludeChain);

  for (const chain of candidates) {
    if (chain === "near" && !looksLikeNearAddress(address)) {
      continue;
    }
    try {
      const validated = await core.validateAddress(chain, address);
      return { chain, normalized: validated.normalized };
    } catch {
      // Try next candidate chain.
    }
  }
  return null;
}

/**
 * Validates a recipient input (address or `cicada:pay` URI) through the Rust core.
 * Surfaces explicit wrong-network and unsupported-chain diagnostics.
 */
export async function resolveRecipient(
  core: CoreAdapter,
  rawInput: string,
  expectedNetwork: RecipientNetworkFilter,
  t: (key: MessageKey) => string,
  now: number = nowSeconds(),
): Promise<ResolveRecipientResult> {
  const trimmed = rawInput.trim();
  if (!trimmed) {
    return {
      ok: false,
      code: "recipient_required",
      errorKey: "send.error.recipientRequired",
    };
  }

  if (trimmed.startsWith("cicada:")) {
    let payRequest: PayRequest;
    try {
      payRequest = await core.readPayRequest(trimmed, now);
    } catch {
      return {
        ok: false,
        code: "invalid_pay_request",
        errorKey: "send.error.invalidPayRequest",
      };
    }

    const rails =
      expectedNetwork === "auto"
        ? payRequest.rails
        : payRequest.rails.filter((r) => railMatchesGroup(r, expectedNetwork));

    if (expectedNetwork !== "auto" && rails.length === 0) {
      const detectedGroup = payRequest.rails[0] ? groupForRail(payRequest.rails[0]) : null;
      return {
        ok: false,
        code: "wrong_network",
        errorKey: "send.error.wrongNetwork",
        errorParams: {
          detected: detectedGroup ? t(chainLabelKey(detectedGroup)) : "unknown",
          expected: t(chainLabelKey(expectedNetwork)),
        },
      };
    }

    const primaryAddress = rails[0]?.address ?? payRequest.rails[0]?.address ?? trimmed;
    const display = payRequest.name ? `${payRequest.name} (${primaryAddress})` : primaryAddress;
    return {
      ok: true,
      recipient: {
        kind: "pay_request",
        display,
        uri: trimmed,
        payRequest,
        rails,
      },
    };
  }

  if (expectedNetwork !== "auto") {
    const expectedChain = GROUP_TO_CHAIN[expectedNetwork];
    try {
      const validated = await core.validateAddress(expectedChain, trimmed);
      return {
        ok: true,
        recipient: {
          kind: "address",
          display: validated.normalized,
          address: validated.normalized,
          networkGroup: expectedNetwork,
          rails: [{ network: expectedNetwork, address: validated.normalized }],
        },
      };
    } catch {
      const other = await detectAnyChain(core, trimmed, expectedChain);
      if (other) {
        return {
          ok: false,
          code: "wrong_network",
          errorKey: "send.error.wrongNetwork",
          errorParams: {
            detected: t(chainLabelKey(other.chain)),
            expected: t(chainLabelKey(expectedNetwork)),
          },
        };
      }
      return {
        ok: false,
        code: "invalid_address",
        errorKey: "send.error.invalidAddress",
      };
    }
  }

  // Auto-detect across dollar-capable rails first.
  for (const { chain, group } of DOLLAR_CHAINS) {
    try {
      const validated = await core.validateAddress(chain, trimmed);
      return {
        ok: true,
        recipient: {
          kind: "address",
          display: validated.normalized,
          address: validated.normalized,
          networkGroup: group,
          rails: [{ network: group, address: validated.normalized }],
        },
      };
    } catch {
      // Try next dollar chain.
    }
  }

  // Detect non-dollar chains so the user gets a clear wrong-network message.
  for (const chain of NON_DOLLAR_CHAINS) {
    if (chain === "near" && !looksLikeNearAddress(trimmed)) {
      continue;
    }
    try {
      await core.validateAddress(chain, trimmed);
      return {
        ok: false,
        code: "unsupported_chain",
        errorKey: "send.error.unsupportedChain",
        errorParams: {
          detected: t(chainLabelKey(chain)),
        },
      };
    } catch {
      // Continue checking.
    }
  }

  return {
    ok: false,
    code: "invalid_address",
    errorKey: "send.error.invalidAddress",
  };
}
