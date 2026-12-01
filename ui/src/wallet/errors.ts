import { isCicadaError, isWalletLockedError, type ErrorCode } from "../adapters";
import type { I18n, MessageKey } from "../i18n";

const CORE_ERROR_KEYS: Record<ErrorCode, MessageKey> = {
  mnemonic: "errors.mnemonic",
  derivation_path: "errors.derivation_path",
  invalid_private_key: "errors.invalid_private_key",
  invalid_address: "errors.invalid_address",
  invalid_input: "errors.invalid_input",
  vault_corrupt: "errors.vault_corrupt",
  vault_version: "errors.vault_version",
  bad_passphrase: "errors.bad_passphrase",
  rejected: "errors.rejected",
  crypto: "errors.crypto",
  invalid_json: "errors.invalid_json",
  unknown_chain: "errors.unknown_chain",
};

export interface FormattedError {
  code: string;
  message: string;
}

export function formatCoreError(error: unknown, t: I18n["t"]): FormattedError {
  if (isCicadaError(error)) {
    // Per docs/CLIENT_API.md compatibility rule: treat unknown codes like invalid_input.
    const key = CORE_ERROR_KEYS[error.code] ?? "errors.invalid_input";
    return { code: error.code, message: t(key) };
  }
  if (isWalletLockedError(error)) {
    return { code: "wallet_locked", message: t("errors.wallet_locked") };
  }
  if (error instanceof Error && error.message) {
    return { code: "generic", message: error.message };
  }
  return { code: "generic", message: t("errors.generic") };
}
