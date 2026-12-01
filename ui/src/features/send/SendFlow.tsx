import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import {
  isWalletLockedError,
  useCore,
  usePlatform,
  type Addresses,
  type Holding,
  type Network,
  type Plan,
  type PreparedLeg,
  type SendDiagnosis,
  type Usd,
} from "../../adapters";
import { useI18n, type MessageKey } from "../../i18n";
import { formatCoreError, useWallet } from "../../wallet";
import { formatNativeBalance, networkLabelKey } from "../home/networks";
import { parseStrictUsdAmount } from "./amounts";
import { preparePlanLegs, quoteSignature, summarizePreparedLegs, type PreparedQuoteSummary } from "./quote";
import { resolveRecipient, type RecipientNetworkFilter, type ResolvedRecipient } from "./recipient";
import { submitPreparedLegs } from "./submit";
import type { TrackedTransfer, TransferTrackerState } from "./tracker";

type SendStep = "entry" | "confirm" | "reauth" | "track";

type ShortfallDiagnosis = Extract<SendDiagnosis, { ok: false }>;

interface PreparedState {
  recipient: ResolvedRecipient;
  amountUsd: Usd;
  plan: Plan;
  preparedLegs: PreparedLeg[];
  quoteSig: string;
  summary: PreparedQuoteSummary;
}

export interface SendFlowProps {
  holdings: Holding[];
  gasNetworks: Network[];
  endpoints: Record<Network, string>;
  relayerUrl: string;
  tracker: TransferTrackerState;
  onSubmitted?(): void;
  onClose(): void;
}

const NETWORK_FILTER_OPTIONS: readonly { value: RecipientNetworkFilter; labelKey: MessageKey }[] = [
  { value: "auto", labelKey: "send.network.auto" },
  { value: "evm", labelKey: "send.network.evm" },
  { value: "solana", labelKey: "send.network.solana" },
  { value: "tron", labelKey: "send.network.tron" },
];

function diagnosisHeadingKey(reason: ShortfallDiagnosis["reason"]): MessageKey {
  switch (reason) {
    case "insufficient_funds":
      return "send.diagnosis.insufficientFunds";
    case "needs_gas":
      return "send.diagnosis.needsGas";
    case "no_shared_rail":
      return "send.diagnosis.noSharedRail";
  }
}

export function SendFlow({
  holdings,
  gasNetworks,
  endpoints,
  relayerUrl,
  tracker,
  onSubmitted,
  onClose,
}: SendFlowProps) {
  const core = useCore();
  const platform = usePlatform();
  const { status: walletStatus, reauthenticate, reauthenticateBiometric, canUseBiometricReauth } = useWallet();
  const { t, formatDecimal, formatUsdDecimal, formatUsdMicros } = useI18n();

  const [step, setStep] = useState<SendStep>("entry");
  const [recipientInput, setRecipientInput] = useState("");
  const [networkFilter, setNetworkFilter] = useState<RecipientNetworkFilter>("auto");
  const [amountInput, setAmountInput] = useState("");
  const [payRequestPreview, setPayRequestPreview] = useState<{ name?: string; memo?: string } | null>(null);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<{ code: string; message: string } | null>(null);
  const [diagnosis, setDiagnosis] = useState<ShortfallDiagnosis | null>(null);
  const [prepared, setPrepared] = useState<PreparedState | null>(null);
  const [requoteNotice, setRequoteNotice] = useState(false);

  const [passphrase, setPassphrase] = useState("");
  const [biometricsAvailable, setBiometricsAvailable] = useState(false);
  const [submittedIds, setSubmittedIds] = useState<string[]>([]);
  const [wasUnlocked, setWasUnlocked] = useState(walletStatus === "unlocked");

  // Synchronous idempotency guards preventing double-submit / double-broadcast.
  const submittingRef = useRef(false);
  const broadcastCommittedRef = useRef(false);

  const clearSensitiveState = useCallback(() => {
    setPassphrase("");
    setPrepared(null);
    setDiagnosis(null);
    setRequoteNotice(false);
    submittingRef.current = false;
    broadcastCommittedRef.current = false;
  }, []);

  // Abort cleanly without leaking plan/passphrase state if the wallet locks or auto-locks.
  const isWalletUnlocked = walletStatus === "unlocked";
  if (wasUnlocked !== isWalletUnlocked) {
    setWasUnlocked(isWalletUnlocked);
    if (!isWalletUnlocked) {
      setPassphrase("");
      setPrepared(null);
      setDiagnosis(null);
      setRequoteNotice(false);
      setBiometricsAvailable(false);
      setStep("entry");
    }
  }

  useEffect(() => {
    if (!isWalletUnlocked) {
      submittingRef.current = false;
      broadcastCommittedRef.current = false;
    }
  }, [isWalletUnlocked]);

  useEffect(() => {
    if (step !== "reauth") {
      return;
    }
    let active = true;
    void canUseBiometricReauth().then((available) => {
      if (active) setBiometricsAvailable(available);
    });
    return () => {
      active = false;
    };
  }, [canUseBiometricReauth, step]);

  const inspectPossiblePayRequest = useCallback(
    async (value: string) => {
      const trimmed = value.trim();
      if (!trimmed.startsWith("cicada:")) {
        setPayRequestPreview(null);
        return;
      }
      try {
        const req = await core.readPayRequest(trimmed);
        setPayRequestPreview({ name: req.name, memo: req.memo });
        if (req.amountUsd) {
          setAmountInput(req.amountUsd.exact);
        } else if (req.amount) {
          setAmountInput(req.amount);
        }
      } catch {
        setPayRequestPreview(null);
      }
    },
    [core],
  );

  async function handlePaste() {
    setError(null);
    try {
      const text = await platform.clipboard.readText();
      const trimmed = text.trim();
      setRecipientInput(trimmed);
      setDiagnosis(null);
      // Never auto-submit pasted values — only populate fields (and preview pay request if applicable).
      await inspectPossiblePayRequest(trimmed);
    } catch {
      setError({ code: "clipboard_unavailable", message: t("send.error.clipboardUnavailable") });
    }
  }

  async function handleScanQr() {
    setError(null);
    try {
      const canScan = await platform.qr.canScan();
      if (!canScan) {
        setError({ code: "qr_unavailable", message: t("send.error.qrUnavailable") });
        return;
      }
      const scanned = await platform.qr.scan();
      if (!scanned) return;
      const trimmed = scanned.trim();
      setRecipientInput(trimmed);
      setDiagnosis(null);
      // Never auto-submit scanned values.
      await inspectPossiblePayRequest(trimmed);
    } catch {
      setError({ code: "qr_unavailable", message: t("send.error.qrUnavailable") });
    }
  }

  const fetchWalletAddresses = useCallback(async (): Promise<Addresses> => {
    const [evm, solana, tron] = await Promise.all([
      core.address("eth"),
      core.address("sol"),
      core.address("trx"),
    ]);
    return { evm, solana, tron };
  }, [core]);

  async function handleReview(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setError(null);
    setDiagnosis(null);
    setRequoteNotice(false);

    if (!core.isUnlocked()) {
      clearSensitiveState();
      setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
      return;
    }

    setBusy(true);
    try {
      const resolved = await resolveRecipient(core, recipientInput, networkFilter, t);
      if (!resolved.ok) {
        setError({
          code: resolved.code,
          message: t(resolved.errorKey, resolved.errorParams),
        });
        return;
      }

      const recipient = resolved.recipient;
      let effectiveAmountText = amountInput.trim();
      if (!effectiveAmountText && recipient.kind === "pay_request" && recipient.payRequest.amountUsd) {
        effectiveAmountText = recipient.payRequest.amountUsd.exact;
        setAmountInput(effectiveAmountText);
      }

      const parsedAmount = await parseStrictUsdAmount(core, effectiveAmountText);
      if (!parsedAmount.ok) {
        setError({ code: "invalid_amount", message: t(parsedAmount.errorKey) });
        return;
      }

      if (recipient.kind === "pay_request" && recipient.payRequest.amountUsd) {
        if (BigInt(recipient.payRequest.amountUsd.micros) !== BigInt(parsedAmount.usd.micros)) {
          setError({
            code: "amount_mismatch",
            message: t("send.error.amountMismatch", {
              expected: formatUsdMicros(recipient.payRequest.amountUsd.micros),
            }),
          });
          return;
        }
      }

      // Filter explicitly to unfrozen holdings too (defense-in-depth alongside core.diagnoseSend).
      const spendableHoldings = holdings.filter((h) => !h.frozen);
      const diag = await core.diagnoseSend(spendableHoldings, recipient.rails, parsedAmount.usd.exact, gasNetworks);

      if (!diag.ok) {
        setDiagnosis(diag);
        return;
      }

      const addresses = await fetchWalletAddresses();
      const preparedLegs = await preparePlanLegs(core, platform, diag.legs, addresses, endpoints);
      const sig = quoteSignature(preparedLegs);
      const summary = summarizePreparedLegs(parsedAmount.usd.micros, preparedLegs);

      broadcastCommittedRef.current = false;
      setPrepared({
        recipient,
        amountUsd: parsedAmount.usd,
        plan: diag.legs,
        preparedLegs,
        quoteSig: sig,
        summary,
      });
      setStep("confirm");
    } catch (err) {
      if (isWalletLockedError(err)) {
        clearSensitiveState();
        setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
      } else {
        const formatted = formatCoreError(err, t);
        setError({
          code: formatted.code,
          message: t("send.error.prepareFailed", { message: formatted.message }),
        });
      }
    } finally {
      setBusy(false);
    }
  }

  function handleConfirmProceed() {
    if (!prepared) return;
    setError(null);
    setRequoteNotice(false);
    setPassphrase("");
    setBiometricsAvailable(false);
    broadcastCommittedRef.current = false;
    setStep("reauth");
  }

  async function executeAuthenticatedSend(authAction: () => Promise<void>) {
    // Synchronous idempotency guard: a double-click / double-submit can broadcast at most once.
    if (submittingRef.current || broadcastCommittedRef.current || !prepared) {
      return;
    }
    submittingRef.current = true;
    setBusy(true);
    setError(null);

    try {
      if (!core.isUnlocked() || walletStatus !== "unlocked") {
        clearSensitiveState();
        setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
        setStep("entry");
        return;
      }

      // 1. Re-authenticate immediately before signing.
      await authAction();
      setPassphrase("");

      if (!core.isUnlocked()) {
        clearSensitiveState();
        setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
        setStep("entry");
        return;
      }

      // 2. Re-prepare right before signing to detect stale quotes / fee or route changes.
      const addresses = await fetchWalletAddresses();
      const freshLegs = await preparePlanLegs(core, platform, prepared.plan, addresses, endpoints);
      const freshSig = quoteSignature(freshLegs);

      if (freshSig !== prepared.quoteSig) {
        const freshSummary = summarizePreparedLegs(prepared.amountUsd.micros, freshLegs);
        setPrepared({
          ...prepared,
          preparedLegs: freshLegs,
          quoteSig: freshSig,
          summary: freshSummary,
        });
        setRequoteNotice(true);
        setStep("confirm");
        return;
      }

      if (!core.isUnlocked()) {
        clearSensitiveState();
        setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
        setStep("entry");
        return;
      }

      // 3. Commit idempotency lock before any sign/broadcast occurs.
      broadcastCommittedRef.current = true;

      const result = await submitPreparedLegs(
        core,
        platform,
        freshLegs,
        prepared.recipient.display,
        endpoints,
        relayerUrl,
      );

      if (result.submitted.length > 0) {
        await tracker.recordTransfers(result.submitted);
        const ids = result.submitted.map((item) => item.id);
        setSubmittedIds(ids);
        void tracker.pollPending(ids);
        onSubmitted?.();
      }

      if (result.error) {
        setError({
          code: "broadcast_failed",
          message: t("send.error.broadcastFailed", { message: result.error }),
        });
        if (result.submitted.length > 0) {
          setPrepared(null);
          setStep("track");
        } else {
          // Broadcast never succeeded; allow user to retry after fixing the issue.
          broadcastCommittedRef.current = false;
        }
        return;
      }

      setPrepared(null);
      setStep("track");
    } catch (err) {
      if (isWalletLockedError(err)) {
        clearSensitiveState();
        setError({ code: "wallet_locked", message: t("send.error.walletLocked") });
        setStep("entry");
      } else {
        setError(formatCoreError(err, t));
      }
    } finally {
      submittingRef.current = false;
      setBusy(false);
    }
  }

  async function handlePassphraseSubmit(e: FormEvent) {
    e.preventDefault();
    if (submittingRef.current || broadcastCommittedRef.current) return;
    if (!passphrase) {
      setError({ code: "passphrase_required", message: t("send.reauth.passphraseRequired") });
      return;
    }
    const candidate = passphrase;
    await executeAuthenticatedSend(() => reauthenticate(candidate));
  }

  async function handleBiometricSubmit() {
    if (submittingRef.current || broadcastCommittedRef.current) return;
    await executeAuthenticatedSend(() => reauthenticateBiometric(t("send.reauth.title")));
  }

  const trackedCurrent: TrackedTransfer[] = useMemo(() => {
    if (submittedIds.length === 0) return [];
    const byId = new Map(tracker.transfers.map((tx) => [tx.id, tx]));
    return submittedIds
      .map((id) => byId.get(id))
      .filter((tx): tx is TrackedTransfer => tx !== undefined);
  }, [submittedIds, tracker.transfers]);

  if (step === "confirm" && prepared) {
    const { recipient, summary } = prepared;
    const nativeFeeSummary = Object.entries(summary.nativeFeesByNetwork)
      .map(([net, units]) => formatNativeBalance(net as Network, units ?? "0", formatDecimal))
      .join(" + ");

    return (
      <section className="card" data-testid="send-confirm">
        <div className="section-header">
          <h2 className="card-title">{t("send.confirm.title")}</h2>
          <button type="button" className="btn btn-secondary" onClick={() => setStep("entry")}>
            {t("send.confirm.edit")}
          </button>
        </div>

        {requoteNotice && (
          <p className="warning-box" data-testid="requote-notice" role="status">
            {t("send.confirm.requoteNotice")}
          </p>
        )}

        <dl className="summary-list">
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.recipient")}</dt>
            <dd className="summary-value mono-wrap" data-testid="confirm-recipient">
              {recipient.display}
            </dd>
          </div>
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.amount")}</dt>
            <dd className="summary-value" data-testid="confirm-amount">
              {formatUsdMicros(summary.amountUsdMicros)}
            </dd>
          </div>
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.networks")}</dt>
            <dd className="summary-value" data-testid="confirm-networks">
              {summary.networks.map((net) => t(networkLabelKey(net))).join(", ")}
            </dd>
          </div>
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.totalFee")}</dt>
            <dd className="summary-value" data-testid="confirm-fee">
              {summary.allGasless
                ? t("send.confirm.totalFeeGasless", { usd: formatUsdMicros("0") })
                : t("send.confirm.totalFeeValue", {
                    usd: formatUsdMicros(summary.totalFeeUsdMicros),
                    native: nativeFeeSummary,
                  })}
            </dd>
          </div>
          <div className="summary-row summary-row-total">
            <dt className="summary-term">{t("send.confirm.total")}</dt>
            <dd className="summary-value" data-testid="confirm-total">
              {formatUsdMicros(summary.totalUsdMicros)}
            </dd>
          </div>
        </dl>

        <div className="details-panel" data-testid="confirm-legs">
          <h3 className="details-heading">{t("send.confirm.legsTitle")}</h3>
          <ul className="details-list">
            {summary.legs.map(({ leg, feeUsdMicros }, idx) => (
              <li key={`${leg.token}-${idx}`} className="leg-row">
                <div className="leg-top">
                  <span>
                    <strong>{leg.token}</strong> · {t(networkLabelKey(leg.network))}
                  </span>
                  <span className="details-usd">{formatUsdDecimal(leg.usd)}</span>
                </div>
                <p className="field-hint">
                  {leg.gasless
                    ? t("send.confirm.gasless")
                    : t("send.confirm.maxFee", {
                        native: formatNativeBalance(leg.network, leg.maxFee.amount, formatDecimal),
                        usd: formatUsdMicros(feeUsdMicros.toString()),
                      })}
                </p>
                {!leg.gasless && leg.maxFee.excludes && (
                  <p className="field-hint">{t("send.confirm.feeExcludes", { note: leg.maxFee.excludes })}</p>
                )}
              </li>
            ))}
          </ul>
        </div>

        {error && (
          <p className="alert-error" data-error-code={error.code} role="alert">
            {error.message}
          </p>
        )}

        <div className="button-row balance-actions">
          <button
            type="button"
            className="btn btn-primary"
            data-testid="confirm-proceed"
            onClick={handleConfirmProceed}
          >
            {t("send.confirm.proceed")}
          </button>
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            {t("common.cancel")}
          </button>
        </div>
      </section>
    );
  }

  if (step === "reauth" && prepared) {
    return (
      <section className="card" data-testid="send-reauth">
        <div className="section-header">
          <h2 className="card-title">{t("send.reauth.title")}</h2>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => {
              setPassphrase("");
              setError(null);
              setStep("confirm");
            }}
          >
            {t("common.back")}
          </button>
        </div>

        <p className="card-subtitle">{t("send.reauth.subtitle")}</p>

        <dl className="summary-list">
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.recipient")}</dt>
            <dd className="summary-value mono-wrap">{prepared.recipient.display}</dd>
          </div>
          <div className="summary-row">
            <dt className="summary-term">{t("send.confirm.total")}</dt>
            <dd className="summary-value">{formatUsdMicros(prepared.summary.totalUsdMicros)}</dd>
          </div>
        </dl>

        <form className="form-stack" onSubmit={(e) => void handlePassphraseSubmit(e)}>
          <label className="field">
            <span className="field-label">{t("send.reauth.passphraseLabel")}</span>
            <input
              type="password"
              className="input"
              autoComplete="current-password"
              value={passphrase}
              disabled={busy}
              onChange={(e) => setPassphrase(e.target.value)}
            />
          </label>

          {error && (
            <p className="alert-error" data-error-code={error.code} role="alert">
              {error.message}
            </p>
          )}

          <div className="button-row">
            <button
              type="submit"
              className="btn btn-primary"
              data-testid="sign-submit"
              disabled={busy}
            >
              {busy ? t("send.reauth.submitting") : t("send.reauth.submit")}
            </button>
            {biometricsAvailable && (
              <button
                type="button"
                className="btn btn-secondary"
                disabled={busy}
                onClick={() => void handleBiometricSubmit()}
              >
                {t("send.reauth.useBiometrics")}
              </button>
            )}
          </div>
        </form>
      </section>
    );
  }

  if (step === "track") {
    return (
      <section className="card" data-testid="send-track">
        <h2 className="card-title">{t("send.track.title")}</h2>

        {error && (
          <p className="alert-error" data-error-code={error.code} role="alert">
            {error.message}
          </p>
        )}

        <ul className="details-list" data-testid="tracked-transfers">
          {trackedCurrent.map((tx) => (
            <li key={tx.id} className="track-item" data-tx-status={tx.status}>
              <div className="leg-top">
                <strong>{formatUsdMicros(tx.amountUsdMicros)}</strong>
                <span className={`badge badge-status-${tx.status}`} data-testid="tx-status-badge">
                  {tx.status === "pending"
                    ? t("home.activity.pending")
                    : tx.status === "confirmed"
                      ? t("home.activity.confirmed")
                      : t("home.activity.failed")}
                </span>
              </div>
              <p className="field-hint">
                {t("send.track.network")}: {t(networkLabelKey(tx.network))}
                {tx.block !== undefined ? ` · ${t("home.activity.block", { block: tx.block })}` : ""}
              </p>
              <p className="field-hint mono-wrap">
                {t("send.track.txHash")}: <code>{tx.txHash}</code>
              </p>
              {tx.error && (
                <p className="alert-error" role="alert">
                  {tx.error}
                </p>
              )}
            </li>
          ))}
        </ul>

        <div className="button-row balance-actions">
          {trackedCurrent.some((tx) => tx.status === "pending") && (
            <button
              type="button"
              className="btn btn-secondary"
              disabled={tracker.isPolling}
              onClick={() => void tracker.pollPending(submittedIds)}
            >
              {t("home.activity.refreshStatus")}
            </button>
          )}
          <button type="button" className="btn btn-primary" onClick={onClose}>
            {t("send.track.backHome")}
          </button>
        </div>
      </section>
    );
  }

  return (
    <section className="card" data-testid="send-entry">
      <div className="section-header">
        <h2 className="card-title">{t("send.title")}</h2>
        <button type="button" className="btn btn-secondary" onClick={onClose}>
          {t("common.back")}
        </button>
      </div>
      <p className="card-subtitle">{t("send.subtitle")}</p>

      <form className="form-stack" onSubmit={(e) => void handleReview(e)}>
        <div className="field">
          <div className="endpoint-label-row">
            <label className="field-label" htmlFor="send-recipient">
              {t("send.recipientLabel")}
            </label>
            <div className="toolbar-actions">
              <button type="button" className="btn btn-secondary btn-compact" onClick={() => void handlePaste()}>
                {t("send.paste")}
              </button>
              <button type="button" className="btn btn-secondary btn-compact" onClick={() => void handleScanQr()}>
                {t("send.scanQr")}
              </button>
            </div>
          </div>
          <input
            id="send-recipient"
            type="text"
            className="input"
            autoComplete="off"
            spellCheck={false}
            placeholder={t("send.recipientPlaceholder")}
            value={recipientInput}
            onChange={(e) => {
              setRecipientInput(e.target.value);
              setError(null);
              setDiagnosis(null);
            }}
            onBlur={() => void inspectPossiblePayRequest(recipientInput)}
          />
        </div>

        <label className="field">
          <span className="field-label">{t("send.networkLabel")}</span>
          <select
            className="select"
            aria-label={t("send.networkLabel")}
            value={networkFilter}
            onChange={(e) => {
              setNetworkFilter(e.target.value as RecipientNetworkFilter);
              setError(null);
              setDiagnosis(null);
            }}
          >
            {NETWORK_FILTER_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {t(opt.labelKey)}
              </option>
            ))}
          </select>
        </label>

        {payRequestPreview && (
          <div className="warning-box" data-testid="pay-request-preview">
            <p className="banner-title">{t("send.payRequestBanner")}</p>
            {payRequestPreview.name && (
              <p className="field-hint">{t("send.payRequestFrom", { name: payRequestPreview.name })}</p>
            )}
            {payRequestPreview.memo && (
              <p className="field-hint">{t("send.payRequestMemo", { memo: payRequestPreview.memo })}</p>
            )}
          </div>
        )}

        <label className="field">
          <span className="field-label">{t("send.amountLabel")}</span>
          <input
            type="text"
            inputMode="decimal"
            className="input"
            autoComplete="off"
            placeholder={t("send.amountPlaceholder")}
            value={amountInput}
            onChange={(e) => {
              setAmountInput(e.target.value);
              setError(null);
              setDiagnosis(null);
            }}
          />
        </label>

        {diagnosis && (
          <div
            className="warning-box"
            role="alert"
            data-testid="send-diagnosis"
            data-diagnosis-reason={diagnosis.reason}
          >
            <p className="banner-title">{t("send.diagnosis.title")}</p>
            <p className="banner-body">{t(diagnosisHeadingKey(diagnosis.reason))}</p>
            <p className="field-hint">
              {t("send.diagnosis.available", { amount: formatUsdMicros(diagnosis.available.micros) })} ·{" "}
              {t("send.diagnosis.shortfall", { amount: formatUsdMicros(diagnosis.shortfall.micros) })}
            </p>
            {diagnosis.needsGas.length > 0 && (
              <ul className="details-list">
                {diagnosis.needsGas.map((need) => (
                  <li key={need.network} className="field-hint">
                    {t("send.diagnosis.gasNeedItem", {
                      network: t(networkLabelKey(need.network)),
                      native: formatNativeBalance(need.network, need.minNative, formatDecimal),
                      blocked: formatUsdMicros(need.blockedUsd.micros),
                    })}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}

        {error && (
          <p className="alert-error" data-error-code={error.code} role="alert">
            {error.message}
          </p>
        )}

        <div className="button-row">
          <button type="submit" className="btn btn-primary" disabled={busy}>
            {busy ? t("send.preparing") : t("send.reviewButton")}
          </button>
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            {t("common.cancel")}
          </button>
        </div>
      </form>
    </section>
  );
}
