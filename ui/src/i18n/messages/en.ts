export const en = {
  "app.name": "Cicada",
  "app.tagline": "Self-custody dollars across chains",
  "app.status.initializing": "Initializing wallet core…",
  "app.status.ready": "Core ready",
  "app.status.error": "Core initialization failed: {message}",
  "app.status.vaultPresent": "Sealed vault found on this device",
  "app.status.noVault": "No wallet on this device yet",
  "app.meta.version": "Core v{version} (API v{apiVersion})",
  "app.meta.platform": "Platform: {platform}",
  "errors.generic": "Something went wrong",
  "errors.wallet_locked": "Wallet is locked",
  "errors.mnemonic": "Recovery phrase is invalid",
  "errors.derivation_path": "Invalid derivation path",
  "errors.invalid_private_key": "Invalid private key",
  "errors.invalid_address": "Invalid address",
  "errors.invalid_input": "Invalid input",
  "errors.vault_corrupt": "Vault data is corrupted",
  "errors.vault_version": "Vault format is not supported by this version",
  "errors.bad_passphrase": "Incorrect passphrase",
  "errors.rejected": "Request was rejected",
  "errors.crypto": "Cryptographic operation failed",
  "errors.invalid_json": "Malformed request data",
  "errors.unknown_chain": "Unsupported chain",
} as const;

export type MessageKey = keyof typeof en;
export type MessageCatalog = Record<MessageKey, string>;
