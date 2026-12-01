import { useEffect, useState, type FormEvent } from "react";
import { useCore } from "../../adapters";
import { useI18n } from "../../i18n";
import {
  formatCoreError,
  pickChallengeIndices,
  splitMnemonicWords,
  useWallet,
  verifyChallengeWords,
} from "../../wallet";

type BackupStep = "reauth" | "delay" | "reveal" | "verify";

interface BackupError {
  code: string;
  message: string;
}

export interface BackupFlowProps {
  /** Whether the user must pass the word-entry verification challenge (B-3). */
  requireVerification: boolean;
  onClose: () => void;
}

export function BackupFlow({ requireVerification, onClose }: BackupFlowProps) {
  const core = useCore();
  const { reauthenticate, revealDelayMs, markBackupVerified } = useWallet();
  const { t } = useI18n();

  const [step, setStep] = useState<BackupStep>("reauth");
  const [passphrase, setPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<BackupError | null>(null);

  const [remainingMs, setRemainingMs] = useState<number>(revealDelayMs);
  const [words, setWords] = useState<string[]>([]);
  const [obscured, setObscured] = useState(false);

  const [challengeIndices, setChallengeIndices] = useState<number[]>([]);
  const [answers, setAnswers] = useState<Record<number, string>>({});

  // Clear phrase words from component state on unmount.
  useEffect(() => {
    return () => {
      setWords([]);
    };
  }, []);

  // Delay before revealing mnemonic words (B-1). Phrase is fetched only once the delay completes.
  useEffect(() => {
    if (step !== "delay") return;
    let active = true;

    const loadMnemonic = async () => {
      try {
        const phrase = await core.mnemonic();
        if (!active) return;
        setWords(splitMnemonicWords(phrase));
        setObscured(false);
        setStep("reveal");
      } catch (err) {
        if (!active) return;
        setError(formatCoreError(err, t));
        setStep("reauth");
      }
    };

    if (revealDelayMs <= 0) {
      void loadMnemonic();
      return () => {
        active = false;
      };
    }

    const start = Date.now();

    const tick = setInterval(() => {
      if (!active) return;
      const elapsed = Date.now() - start;
      const left = Math.max(0, revealDelayMs - elapsed);
      setRemainingMs(left);
    }, 200);

    const revealTimer = setTimeout(() => {
      clearInterval(tick);
      if (active) {
        setRemainingMs(0);
        void loadMnemonic();
      }
    }, revealDelayMs);

    return () => {
      active = false;
      clearInterval(tick);
      clearTimeout(revealTimer);
    };
  }, [core, revealDelayMs, step, t]);

  // Screenshot / shoulder-surfing deterrent: hide words if the document loses visibility or focus (B-1).
  useEffect(() => {
    if (step !== "reveal") return;

    const hide = () => setObscured(true);
    const onVisibilityChange = () => {
      if (document.visibilityState !== "visible") {
        setObscured(true);
      }
    };

    window.addEventListener("blur", hide);
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.removeEventListener("blur", hide);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [step]);

  async function handleReauth(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await reauthenticate(passphrase);
      setPassphrase("");
      setRemainingMs(revealDelayMs);
      setStep("delay");
    } catch (err) {
      setError(formatCoreError(err, t));
    } finally {
      setBusy(false);
    }
  }

  function handleContinueFromReveal() {
    if (!requireVerification) {
      setWords([]);
      onClose();
      return;
    }
    const indices = pickChallengeIndices(words.length, 3);
    setChallengeIndices(indices);
    setAnswers({});
    setError(null);
    setStep("verify");
  }

  function handleVerify(event: FormEvent) {
    event.preventDefault();
    const challenges = challengeIndices.map((index) => ({
      index,
      answer: answers[index] ?? "",
    }));
    if (!verifyChallengeWords(words, challenges)) {
      setError({ code: "verification_mismatch", message: t("backup.verify.mismatch") });
      return;
    }
    setError(null);
    setWords([]);
    markBackupVerified();
    onClose();
  }

  function handleCancel() {
    setWords([]);
    setPassphrase("");
    onClose();
  }

  if (step === "reauth") {
    return (
      <section className="card" aria-labelledby="backup-reauth-heading">
        <h2 id="backup-reauth-heading" className="card-title">
          {t("backup.reauth.title")}
        </h2>
        <p className="warning-box">{t("backup.reauth.warning")}</p>
        <p className="field-hint">{t("backup.reauth.noCopyNotice")}</p>

        <form onSubmit={(e) => void handleReauth(e)} className="form-stack" noValidate>
          <div className="field">
            <label htmlFor="backup-reauth-passphrase" className="field-label">
              {t("backup.reauth.passphraseLabel")}
            </label>
            <input
              id="backup-reauth-passphrase"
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

          <div className="button-row">
            <button type="button" className="btn btn-secondary" onClick={handleCancel} disabled={busy}>
              {t("common.cancel")}
            </button>
            <button type="submit" className="btn btn-primary" disabled={busy || passphrase.length === 0}>
              {busy ? t("common.loading") : t("backup.reauth.submit")}
            </button>
          </div>
        </form>
      </section>
    );
  }

  if (step === "delay") {
    const seconds = Math.max(1, Math.ceil(remainingMs / 1000));
    return (
      <section className="card" aria-labelledby="backup-delay-heading" aria-live="polite">
        <h2 id="backup-delay-heading" className="card-title">
          {t("backup.delay.title")}
        </h2>
        <p className="card-subtitle">{t("backup.delay.body", { seconds })}</p>
        <div className="button-row">
          <button type="button" className="btn btn-secondary" onClick={handleCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </section>
    );
  }

  if (step === "reveal") {
    return (
      <section className="card" aria-labelledby="backup-reveal-heading">
        <h2 id="backup-reveal-heading" className="card-title">
          {t("backup.reveal.title")}
        </h2>
        <p className="card-subtitle">{t("backup.reveal.subtitle")}</p>
        <p className="field-hint">{t("backup.reauth.noCopyNotice")}</p>

        {obscured ? (
          <div className="obscured-box">
            <p>{t("backup.reveal.hidden")}</p>
            <button type="button" className="btn btn-secondary" onClick={() => setObscured(false)}>
              {t("backup.reveal.resume")}
            </button>
          </div>
        ) : (
          <ol className="mnemonic-grid" aria-label={t("backup.reveal.title")} data-testid="mnemonic-words">
            {words.map((word, idx) => (
              <li key={idx} className="mnemonic-word" data-word-index={idx + 1}>
                <span className="mnemonic-index">{idx + 1}.</span>{" "}
                <span className="mnemonic-text">{word}</span>
              </li>
            ))}
          </ol>
        )}

        <div className="button-row">
          <button type="button" className="btn btn-secondary" onClick={handleCancel}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-primary" onClick={handleContinueFromReveal}>
            {requireVerification ? t("backup.reveal.continue") : t("common.done")}
          </button>
        </div>
      </section>
    );
  }

  return (
    <section className="card" aria-labelledby="backup-verify-heading">
      <h2 id="backup-verify-heading" className="card-title">
        {t("backup.verify.title")}
      </h2>
      <p className="card-subtitle">{t("backup.verify.subtitle")}</p>

      <form onSubmit={handleVerify} className="form-stack" noValidate>
        {challengeIndices.map((index) => {
          const position = index + 1;
          const inputId = `verify-word-${position}`;
          return (
            <div key={index} className="field">
              <label htmlFor={inputId} className="field-label">
                {t("backup.verify.wordPrompt", { position })}
              </label>
              <input
                id={inputId}
                type="text"
                className="input"
                autoComplete="off"
                autoCapitalize="none"
                autoCorrect="off"
                spellCheck={false}
                data-word-position={position}
                value={answers[index] ?? ""}
                onChange={(e) =>
                  setAnswers((prev) => ({
                    ...prev,
                    [index]: e.target.value,
                  }))
                }
              />
            </div>
          );
        })}

        {error && (
          <p className="alert-error" role="alert" data-error-code={error.code}>
            {error.message}
          </p>
        )}

        <div className="button-row">
          <button type="button" className="btn btn-secondary" onClick={() => setStep("reveal")}>
            {t("common.back")}
          </button>
          <button type="submit" className="btn btn-primary">
            {t("backup.verify.submit")}
          </button>
        </div>
      </form>
    </section>
  );
}
