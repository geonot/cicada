import { useEffect, useState } from "react";
import { useCore, usePlatform } from "./adapters";
import { useI18n } from "./i18n";

type BootState =
  | { status: "initializing" }
  | { status: "ready"; version: string; apiVersion: number; hasVault: boolean }
  | { status: "error"; message: string };

export function App() {
  const core = useCore();
  const platform = usePlatform();
  const { t } = useI18n();
  const [boot, setBoot] = useState<BootState>({ status: "initializing" });

  useEffect(() => {
    let active = true;

    async function init() {
      try {
        await core.initialize();
        const [version, apiVersion, hasVault] = await Promise.all([
          core.version(),
          core.apiVersion(),
          platform.storage.hasVault(),
        ]);
        if (active) {
          setBoot({ status: "ready", version, apiVersion, hasVault });
        }
      } catch (err) {
        if (active) {
          const message = err instanceof Error ? err.message : String(err);
          setBoot({ status: "error", message });
        }
      }
    }

    void init();
    return () => {
      active = false;
    };
  }, [core, platform]);

  return (
    <main className="app-shell">
      <header className="app-header">
        <h1 className="app-title">{t("app.name")}</h1>
        <p className="app-tagline">{t("app.tagline")}</p>
      </header>

      <section className="status-card" aria-live="polite">
        {boot.status === "initializing" && <p className="status-line">{t("app.status.initializing")}</p>}

        {boot.status === "error" && (
          <p className="status-line" role="alert">
            {t("app.status.error", { message: boot.message })}
          </p>
        )}

        {boot.status === "ready" && (
          <>
            <p className="status-line">{t("app.status.ready")}</p>
            <p className="status-meta">
              {boot.hasVault ? t("app.status.vaultPresent") : t("app.status.noVault")}
            </p>
            <p className="status-meta">
              {t("app.meta.version", { version: boot.version, apiVersion: boot.apiVersion })}
            </p>
            <p className="status-meta">{t("app.meta.platform", { platform: platform.kind })}</p>
          </>
        )}
      </section>
    </main>
  );
}
