function fnv1aHex(input: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x811c9dc5;
  for (let i = 0; i < input.length; i += 1) {
    const c = input.charCodeAt(i);
    h1 ^= c;
    h1 = Math.imul(h1, 0x01000193);
    h2 ^= c ^ (i & 0xff);
    h2 = Math.imul(h2, 0x01000193);
  }
  return `${(h1 >>> 0).toString(16).padStart(8, "0")}${(h2 >>> 0).toString(16).padStart(8, "0")}`;
}

/**
 * Computes a stable, non-secret wallet fingerprint from its primary derived address
 * so per-wallet preferences (like backup verification and balance cache) are isolated
 * without storing raw addresses in preference keys.
 */
export async function walletFingerprint(primaryAddress: string): Promise<string> {
  const normalized = primaryAddress.trim().toLowerCase();
  if (typeof globalThis.crypto !== "undefined" && typeof globalThis.crypto.subtle?.digest === "function") {
    try {
      const data = new TextEncoder().encode(`cicada-wallet-id:${normalized}`);
      const digest = await globalThis.crypto.subtle.digest("SHA-256", data);
      const bytes = new Uint8Array(digest).slice(0, 12);
      return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    } catch {
      // Fall through to deterministic non-crypto hash if subtle is restricted.
    }
  }
  return fnv1aHex(normalized);
}
