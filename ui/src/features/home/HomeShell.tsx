import { useState } from "react";
import { useCore, usePlatform } from "../../adapters";
import { useI18n } from "../../i18n";
import { formatCoreError, useWallet } from "../../wallet";
import { BackupFlow } from "../onboarding";
import { SendFlow, useTransferTracker } from "../send";
import { EndpointSettings } from "./EndpointSettings";
import { formatNativeBalance, networkLabelKey } from "./networks";
import { useDollarBalance } from "./useDollarBalance";

const AUTO_LOCK_OPTIONS = [
  { ms: 60_000, labelKey: "home.autoLock.1m" as const },
  { ms: 5 * 60_000, labelKey: "home.autoLock.5m" as const },
  { ms: 15 * 60_000, labelKey: "home.autoLock.15m" as const },
];

export function HomeShell() {
  const core = useCore();
  const platform = usePlatform();
  const { walletId, backupVerified, autoLockMs, setAutoLockMs, lock, coreVersion, coreApiVersion } = useWallet();
  const { t, formatDecimal, formatUsdMicros, formatDateTime } = useI18n();

  const dollar = useDollarBalance(walletId);
  const tracker = useTransferTracker(walletId, dollar.endpoints);

  const [view, setView] = useState<"home" | "send" | "backup" | "endpoints">("home");
  const [showDetails, setShowDetails] = useState(false);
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

  if (view === "send") {
    return (
      <SendFlow
        holdings={dollar.holdings}
        gasNetworks={dollar.gasNetworks}
        endpoints={dollar.endpoints}
        relayerUrl={dollar.relayerUrl}
        tracker={tracker}
        onSubmitted={() => {
          void dollar.refresh();
        }}
        onClose={() => setView("home")}
      />
    );
  }

  if (view === "backup") {
    return <BackupFlow requireVerification={!backupVerified} onClose={() => setView("home")} />;
  }

  if (view === "endpoints") {
    return (
      <EndpointSettings
        endpoints={dollar.endpoints}
        relayerUrl={dollar.relayerUrl}
        onSave={dollar.updateEndpoints}
        onResetAll={dollar.resetEndpoints}
        onClose={() => setView("home")}
      />
    );
  }

  const hasFrozen = dollar.balance !== null && BigInt(dollar.balance.frozen.micros) > 0n;
  const formattedCachedTime =
    dollar.updatedAt !== null
      ? formatDateTime(dollar.updatedAt, { dateStyle: "short", timeStyle: "short" })
      : null;

  const gasEntries = dollar.gasNetworks
    .map((net) => {
      const raw = dollar.native[net];
      return raw ? { network: net, raw } : null;
    })
    .filter((entry): entry is { network: (typeof dollar.gasNetworks)[number]; raw: string } => entry !== null);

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

        <div className="toolbar-actions">
          <button type="button" className="btn btn-secondary" onClick={() => setView("endpoints")}>
            {t("home.endpoints.button")}
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => void lock()}>
            {t("home.lock")}
          </button>
        </div>
      </div>

      {!backupVerified && (
        <div className="banner-warning" role="region" aria-label={t("home.backupBanner.title")}>
          <p className="banner-title">{t("home.backupBanner.title")}</p>
          <p className="banner-body">{t("home.backupBanner.body")}</p>
          <button type="button" className="btn btn-primary" onClick={() => setView("backup")}>
            {t("home.backupBanner.cta")}
          </button>
        </div>
      )}

      <div className="card">
        <div className="balance-hero">
          <div className="balance-main">
            <p className="balance-label">{t("home.balanceLabel")}</p>

            {dollar.balance !== null ? (
              <p className="balance-amount" data-testid="usd-total">
                {formatUsdMicros(dollar.balance.total.micros)}
              </p>
            ) : dollar.isLoading ? (
              <p className="balance-loading" data-testid="balance-loading" aria-live="polite">
                {dollar.totalNetworks > 0
                  ? t("home.balance.loadingProgress", {
                      loaded: dollar.loadedNetworks,
                      total: dollar.totalNetworks,
                    })
                  : t("home.balance.loading")}
              </p>
            ) : (
              <p className="balance-unavailable" data-testid="balance-unavailable">
                {t("home.balance.unavailable")}
              </p>
            )}

            {dollar.balance !== null && dollar.isLoading && (
              <p className="balance-progress" data-testid="balance-updating" aria-live="polite">
                {t("home.balance.updating", {
                  loaded: dollar.loadedNetworks,
                  total: dollar.totalNetworks,
                })}
              </p>
            )}

            {hasFrozen && dollar.balance && (
              <p className="balance-frozen" data-testid="frozen-balance">
                {t("home.balance.frozenNotice", {
                  amount: formatUsdMicros(dollar.balance.frozen.micros),
                })}
              </p>
            )}
          </div>

          <aside className="gas-panel" aria-label={t("home.gas.title")} data-testid="gas-coins">
            <p className="gas-title">{t("home.gas.title")}</p>
            {gasEntries.length > 0 ? (
              <ul className="gas-list">
                {gasEntries.map(({ network, raw }) => (
                  <li key={network} className="gas-item">
                    <span className="gas-network">{t(networkLabelKey(network))}</span>
                    <span className="gas-amount">{formatNativeBalance(network, raw, formatDecimal)}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="field-hint">{t("home.gas.empty")}</p>
            )}
          </aside>
        </div>

        {formattedCachedTime && (dollar.isOffline || dollar.isStale) && (
          <p className="cache-indicator" data-testid="cache-status" role="status">
            {dollar.isOffline
              ? t("home.balance.offlineCachedAsOf", { time: formattedCachedTime })
              : t("home.balance.cachedAsOf", { time: formattedCachedTime })}
          </p>
        )}

        {dollar.isOffline && dollar.balance === null && !dollar.isLoading && (
          <p className="warning-box" data-testid="offline-empty" role="status">
            {t("home.balance.offlineNoCache")}
          </p>
        )}

        {dollar.refreshError && (
          <p className="alert-error" data-testid="refresh-error" role="alert">
            {dollar.balance !== null ? t("home.balance.refreshError") : t("home.balance.fetchFailedNoCache")}
          </p>
        )}

        {!dollar.refreshError && dollar.failedNetworks.length > 0 && (
          <p className="warning-box" data-testid="partial-failure" role="status">
            {t("home.balance.partialFailure", {
              networks: dollar.failedNetworks.map((net) => t(networkLabelKey(net))).join(", "),
            })}
          </p>
        )}

        <div className="button-row balance-actions">
          <button
            type="button"
            className="btn btn-primary"
            data-testid="home-send"
            onClick={() => setView("send")}
          >
            {t("home.send")}
          </button>

          <button
            type="button"
            className="btn btn-primary"
            disabled={!backupVerified}
            aria-describedby={!backupVerified ? "receive-locked-hint" : undefined}
            onClick={() => void handleReceive()}
          >
            {t("home.receive")}
          </button>

          <button
            type="button"
            className="btn btn-secondary"
            disabled={dollar.isLoading}
            onClick={() => void dollar.refresh()}
          >
            {dollar.isLoading ? t("home.balance.refreshing") : t("home.balance.refresh")}
          </button>

          {dollar.balance !== null && (
            <button
              type="button"
              className="btn btn-secondary"
              aria-expanded={showDetails}
              onClick={() => setShowDetails((prev) => !prev)}
            >
              {showDetails ? t("home.balance.detailsHide") : t("home.balance.detailsShow")}
            </button>
          )}

          {backupVerified && (
            <button type="button" className="btn btn-secondary" onClick={() => setView("backup")}>
              {t("home.viewBackup")}
            </button>
          )}
        </div>

        {showDetails && dollar.balance !== null && (
          <div className="details-panel" data-testid="balance-details">
            <h3 className="details-heading">{t("home.details.title")}</h3>
            {dollar.balance.rows.length > 0 ? (
              <ul className="details-list">
                {dollar.balance.rows.map((row) => (
                  <li key={`${row.token}-${row.frozen ? "frozen" : "free"}`} className="details-row">
                    <span className="details-token">
                      <strong>{row.symbol}</strong> · {t(networkLabelKey(row.network))}
                      {row.frozen && <span className="badge badge-frozen">{t("home.details.frozenTag")}</span>}
                    </span>
                    <span className="details-usd">{formatUsdMicros(row.usd.micros)}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="field-hint">{t("home.details.empty")}</p>
            )}

            {dollar.failedNetworks.length > 0 && (
              <div className="details-failed">
                <p className="field-label">{t("home.details.failedTitle")}</p>
                <p className="field-hint">
                  {dollar.failedNetworks.map((net) => t(networkLabelKey(net))).join(", ")}
                </p>
              </div>
            )}
          </div>
        )}

        {tracker.transfers.length > 0 && (
          <div className="details-panel" data-testid="recent-transfers">
            <div className="section-header">
              <h3 className="details-heading">{t("home.activity.title")}</h3>
              {tracker.transfers.some((tx) => tx.status === "pending") && (
                <button
                  type="button"
                  className="btn btn-secondary btn-compact"
                  disabled={tracker.isPolling}
                  onClick={() => void tracker.pollPending()}
                >
                  {t("home.activity.refreshStatus")}
                </button>
              )}
            </div>
            <ul className="details-list">
              {tracker.transfers.map((tx) => (
                <li key={tx.id} className="track-item" data-tx-status={tx.status} data-tx-hash={tx.txHash}>
                  <div className="leg-top">
                    <span>
                      <strong>{formatUsdMicros(tx.amountUsdMicros)}</strong> · {t(networkLabelKey(tx.network))}
                    </span>
                    <span className={`badge badge-status-${tx.status}`} data-testid="home-tx-status">
                      {tx.status === "pending"
                        ? t("home.activity.pending")
                        : tx.status === "confirmed"
                          ? t("home.activity.confirmed")
                          : t("home.activity.failed")}
                    </span>
                  </div>
                  <p className="field-hint mono-wrap">
                    <code>{tx.txHash}</code>
                    {tx.block !== undefined ? ` · ${t("home.activity.block", { block: tx.block })}` : ""}
                  </p>
                  {tx.error && <p className="alert-error">{tx.error}</p>}
                </li>
              ))}
            </ul>
          </div>
        )}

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
