import { useState, type FormEvent } from "react";
import type { MnemonicWordCount } from "../../adapters";
import { useI18n } from "../../i18n";
import { formatCoreError, MIN_VAULT_PASSPHRASE_LENGTH, useWallet } from "../../wallet";

type Step = "welcome" | "create" | "restore";

interface FieldError {
  code: string;
  message: string;
}

export function OnboardingScreen() {
  const { createWallet, restoreWallet } = useWallet();
  const { t } = useI18n();

  const [step, setStep] = useState<Step>("welcome");
  const [wordCount, setWordCount] = useState<MnemonicWordCount>(12);
  const [phrase, setPhrase] = useState("");
  const [bip39Passphrase, setBip39Passphrase] = useState("");
  const [vaultPassphrase, setVaultPassphrase] = useState("");
  const [confirmPassphrase, setConfirmPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<FieldError | null>(null);

  function goTo(next: Step) {
    setStep(next);
    setError(null);
    setVaultPassphrase("");
    setConfirmPassphrase("");
    if (next === "welcome") {
      setPhrase("");
      setBip39Passphrase("");
    }
  }

  function validateVaultPassphrase(): FieldError | null {
    if (vaultPassphrase.length < MIN_VAULT_PASSPHRASE_LENGTH) {
      return {
        code: "passphrase_too_short",
        message: t("onboarding.vaultPassphrase.tooShort", { min: MIN_VAULT_PASSPHRASE_LENGTH }),
      };
    }
    if (vaultPassphrase !== confirmPassphrase) {
      return {
        code: "passphrase_mismatch",
        message: t("onboarding.vaultPassphrase.mismatch"),
      };
    }
    return null;
  }

  async function handleCreate(event: FormEvent) {
    event.preventDefault();
    const validationError = validateVaultPassphrase();
    if (validationError) {
      setError(validationError);
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await createWallet(wordCount, vaultPassphrase);
    } catch (err) {
      setError(formatCoreError(err, t));
    } finally {
      setBusy(false);
    }
  }

  async function handleRestore(event: FormEvent) {
    event.preventDefault();
    if (phrase.trim().length === 0) {
      setError({ code: "phrase_required", message: t("onboarding.restore.phraseRequired") });
      return;
    }
    const validationError = validateVaultPassphrase();
    if (validationError) {
      setError(validationError);
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await restoreWallet(phrase, bip39Passphrase, vaultPassphrase);
    } catch (err) {
      setError(formatCoreError(err, t));
    } finally {
      setBusy(false);
    }
  }

  if (step === "welcome") {
    return (
      <section className="card" aria-labelledby="welcome-heading">
        <h2 id="welcome-heading" className="card-title">
          {t("onboarding.welcome.title")}
        </h2>
        <p className="card-subtitle">{t("onboarding.welcome.subtitle")}</p>
        <div className="button-stack">
          <button type="button" className="btn btn-primary" onClick={() => goTo("create")}>
            {t("onboarding.welcome.create")}
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => goTo("restore")}>
            {t("onboarding.welcome.restore")}
          </button>
        </div>
      </section>
    );
  }

  if (step === "create") {
    return (
      <section className="card" aria-labelledby="create-heading">
        <h2 id="create-heading" className="card-title">
          {t("onboarding.create.title")}
        </h2>
        <form onSubmit={(e) => void handleCreate(e)} className="form-stack" noValidate>
          <fieldset className="fieldset">
            <legend className="field-label">{t("onboarding.create.wordsLabel")}</legend>
            <div className="segmented-group" role="radiogroup" aria-label={t("onboarding.create.wordsLabel")}>
              <label className={`segmented-option${wordCount === 12 ? " is-selected" : ""}`}>
                <input
                  type="radio"
                  name="wordCount"
                  value={12}
                  checked={wordCount === 12}
                  onChange={() => setWordCount(12)}
                />
                <span>{t("onboarding.create.words12")}</span>
              </label>
              <label className={`segmented-option${wordCount === 24 ? " is-selected" : ""}`}>
                <input
                  type="radio"
                  name="wordCount"
                  value={24}
                  checked={wordCount === 24}
                  onChange={() => setWordCount(24)}
                />
                <span>{t("onboarding.create.words24")}</span>
              </label>
            </div>
          </fieldset>

          <div className="field">
            <label htmlFor="create-vault-passphrase" className="field-label">
              {t("onboarding.vaultPassphrase.label")}
            </label>
            <input
              id="create-vault-passphrase"
              type="password"
              className="input"
              autoComplete="new-password"
              value={vaultPassphrase}
              onChange={(e) => setVaultPassphrase(e.target.value)}
              disabled={busy}
            />
            <p className="field-hint">
              {t("onboarding.vaultPassphrase.hint", { min: MIN_VAULT_PASSPHRASE_LENGTH })}
            </p>
          </div>

          <div className="field">
            <label htmlFor="create-confirm-passphrase" className="field-label">
              {t("onboarding.vaultPassphrase.confirmLabel")}
            </label>
            <input
              id="create-confirm-passphrase"
              type="password"
              className="input"
              autoComplete="new-password"
              value={confirmPassphrase}
              onChange={(e) => setConfirmPassphrase(e.target.value)}
              disabled={busy}
            />
          </div>

          {error && (
            <p className="alert-error" role="alert" data-error-code={error.code}>
              {error.message}
            </p>
          )}

          <div className="button-row">
            <button type="button" className="btn btn-secondary" onClick={() => goTo("welcome")} disabled={busy}>
              {t("common.back")}
            </button>
            <button type="submit" className="btn btn-primary" disabled={busy}>
              {busy ? t("common.loading") : t("onboarding.create.submit")}
            </button>
          </div>
        </form>
      </section>
    );
  }

  return (
    <section className="card" aria-labelledby="restore-heading">
      <h2 id="restore-heading" className="card-title">
        {t("onboarding.restore.title")}
      </h2>
      <form onSubmit={(e) => void handleRestore(e)} className="form-stack" noValidate>
        <div className="field">
          <label htmlFor="restore-phrase" className="field-label">
            {t("onboarding.restore.phraseLabel")}
          </label>
          <textarea
            id="restore-phrase"
            className="input textarea"
            rows={3}
            autoComplete="off"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            placeholder={t("onboarding.restore.phrasePlaceholder")}
            value={phrase}
            onChange={(e) => setPhrase(e.target.value)}
            disabled={busy}
          />
        </div>

        <div className="field">
          <label htmlFor="restore-bip39-passphrase" className="field-label">
            {t("onboarding.restore.bip39PassphraseLabel")}
          </label>
          <input
            id="restore-bip39-passphrase"
            type="password"
            className="input"
            autoComplete="off"
            value={bip39Passphrase}
            onChange={(e) => setBip39Passphrase(e.target.value)}
            disabled={busy}
          />
          <p className="field-hint">{t("onboarding.restore.bip39PassphraseHint")}</p>
        </div>

        <div className="field">
          <label htmlFor="restore-vault-passphrase" className="field-label">
            {t("onboarding.vaultPassphrase.label")}
          </label>
          <input
            id="restore-vault-passphrase"
            type="password"
            className="input"
            autoComplete="new-password"
            value={vaultPassphrase}
            onChange={(e) => setVaultPassphrase(e.target.value)}
            disabled={busy}
          />
          <p className="field-hint">
            {t("onboarding.vaultPassphrase.hint", { min: MIN_VAULT_PASSPHRASE_LENGTH })}
          </p>
        </div>

        <div className="field">
          <label htmlFor="restore-confirm-passphrase" className="field-label">
            {t("onboarding.vaultPassphrase.confirmLabel")}
          </label>
          <input
            id="restore-confirm-passphrase"
            type="password"
            className="input"
            autoComplete="new-password"
            value={confirmPassphrase}
            onChange={(e) => setConfirmPassphrase(e.target.value)}
            disabled={busy}
          />
        </div>

        {error && (
          <p className="alert-error" role="alert" data-error-code={error.code}>
            {error.message}
          </p>
        )}

        <div className="button-row">
          <button type="button" className="btn btn-secondary" onClick={() => goTo("welcome")} disabled={busy}>
            {t("common.back")}
          </button>
          <button type="submit" className="btn btn-primary" disabled={busy}>
            {busy ? t("common.loading") : t("onboarding.restore.submit")}
          </button>
        </div>
      </form>
    </section>
  );
}
