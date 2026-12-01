import { useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import { formatCoreError, useWallet } from "../../wallet";

interface UnlockError {
  code: string;
  message: string;
}

export function UnlockScreen() {
  const { unlock } = useWallet();
  const { t } = useI18n();

  const [passphrase, setPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<UnlockError | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await unlock(passphrase);
      setPassphrase("");
    } catch (err) {
      setError(formatCoreError(err, t));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="card" aria-labelledby="unlock-heading">
      <h2 id="unlock-heading" className="card-title">
        {t("unlock.title")}
      </h2>
      <p className="card-subtitle">{t("unlock.subtitle")}</p>

      <form onSubmit={(e) => void handleSubmit(e)} className="form-stack" noValidate>
        <div className="field">
          <label htmlFor="unlock-passphrase" className="field-label">
            {t("unlock.passphraseLabel")}
          </label>
          <input
            id="unlock-passphrase"
            type="password"
            className="input"
            autoComplete="current-password"
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            disabled={busy}
          />
        </div>

        {error && (
          <p className="alert-error" role="alert" data-error-code={error.code}>
            {error.message}
          </p>
        )}

        <button type="submit" className="btn btn-primary" disabled={busy || passphrase.length === 0}>
          {busy ? t("common.loading") : t("unlock.submit")}
        </button>
      </form>
    </section>
  );
}
