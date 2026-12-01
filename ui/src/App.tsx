import { HomeShell } from "./features/home/HomeShell";
import { OnboardingScreen, UnlockScreen } from "./features/onboarding";
import { useI18n } from "./i18n";
import { useWallet } from "./wallet";

export function App() {
  const { status, initError } = useWallet();
  const { t } = useI18n();

  return (
    <main className="app-shell">
      <header className="app-header">
        <h1 className="app-title">{t("app.name")}</h1>
        <p className="app-tagline">{t("app.tagline")}</p>
      </header>

      {status === "initializing" && (
        <section className="card" aria-live="polite">
          <p className="status-line">{t("app.status.initializing")}</p>
        </section>
      )}

      {status === "error" && (
        <section className="card" aria-live="polite">
          <p className="alert-error" role="alert">
            {t("app.status.error", { message: initError ?? t("errors.generic") })}
          </p>
        </section>
      )}

      {status === "onboarding" && <OnboardingScreen />}
      {status === "locked" && <UnlockScreen />}
      {status === "unlocked" && <HomeShell />}
    </main>
  );
}
