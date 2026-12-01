import { useState } from "react";
import { useCore, usePlatform } from "../../adapters";
import { useI18n } from "../../i18n";
import { formatCoreError, useWallet } from "../../wallet";
import { BackupFlow } from "../onboarding";

const AUTO_LOCK_OPTIONS = [
  { ms: 60_000, labelKey: "home.autoLock.1m" as const },
  { ms: 5 * 60_000, labelKey: "home.autoLock.5m" as const },
  { ms: 15 * 60_000, labelKey: "home.autoLock.15m" as const },
];

export function HomeShell() {
  const core = useCore();
  const platform = usePlatform();
  const { backupVerified, autoLockMs, setAutoLockMs, lock, coreVersion, coreApiVersion } = useWallet();
  const { t, formatUsd } = useI18n();

  const [showBackup, setShowBackup] = useState(false);
  const [receiveAddress, setReceiveAddress] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleReceive() {
    if (!backupVerified) return;
    setError(null);
    try {
      const address = await core.address("eth");
      setReceiveAddress(address);
    } catch (err) {
      setError(formatCoreError(err, t).message);
    }
  }

  if (showBackup) {
    return <BackupFlow requireVerification={!backupVerified} onClose={() => setShowBackup(false)} />;
  }

  return (
    <section className="home-stack">
      <div className="toolbar">
        <label className="auto-lock-control">
          <span>{t("home.autoLockLabel")}</span>
          <select
            className="select"
            aria-label={t("home.autoLockLabel")}
            value={autoLockMs}
            onChange={(e) => setAutoLockMs(Number(e.target.value))}
          >
            {AUTO_LOCK_OPTIONS.map((opt) => (
              <option key={opt.ms} value={opt.ms}>
                {t(opt.labelKey)}
              </option>
            ))}
          </select>
        </label>

        <button type="button" className="btn btn-secondary" onClick={() => void lock()}>
          {t("home.lock")}
        </button>
      </div>

      {!backupVerified && (
        <div className="banner-warning" role="region" aria-label={t("home.backupBanner.title")}>
          <p className="banner-title">{t("home.backupBanner.title")}</p>
          <p className="banner-body">{t("home.backupBanner.body")}</p>
          <button type="button" className="btn btn-primary" onClick={() => setShowBackup(true)}>
            {t("home.backupBanner.cta")}
          </button>
        </div>
      )}

      <div className="card">
        <p className="balance-label">{t("home.balanceLabel")}</p>
        <p className="balance-amount">{formatUsd(0)}</p>

        <div className="button-row">
          <button
            type="button"
            className="btn btn-primary"
            disabled={!backupVerified}
            aria-describedby={!backupVerified ? "receive-locked-hint" : undefined}
            onClick={() => void handleReceive()}
          >
            {t("home.receive")}
          </button>

          {backupVerified && (
            <button type="button" className="btn btn-secondary" onClick={() => setShowBackup(true)}>
              {t("home.viewBackup")}
            </button>
          )}
        </div>

        {!backupVerified && (
          <p id="receive-locked-hint" className="field-hint">
            {t("home.receiveLockedHint")}
          </p>
        )}

        {backupVerified && <p className="status-ok">{t("home.backupVerified")}</p>}

        {receiveAddress && (
          <div className="address-box">
            <p className="field-label">{t("home.receiveReady")}</p>
            <code className="address-value">{receiveAddress}</code>
          </div>
        )}

        {error && (
          <p className="alert-error" role="alert">
            {error}
          </p>
        )}
      </div>

      {coreVersion && coreApiVersion !== null && (
        <footer className="status-meta">
          {t("app.meta.version", { version: coreVersion, apiVersion: coreApiVersion })} ·{" "}
          {t("app.meta.platform", { platform: platform.kind })}
        </footer>
      )}
    </section>
  );
}
