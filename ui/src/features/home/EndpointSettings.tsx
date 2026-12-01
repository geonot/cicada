import { useState, type FormEvent } from "react";
import type { Network } from "../../adapters";
import { useI18n } from "../../i18n";
import {
  DEFAULT_ENDPOINTS,
  DEFAULT_RELAYER_URL,
  NETWORKS,
  networkLabelKey,
  validateEndpointUrl,
} from "./networks";

export interface EndpointSettingsProps {
  endpoints: Record<Network, string>;
  relayerUrl?: string;
  onSave(next: Partial<Record<Network, string>>, nextRelayerUrl?: string): Promise<void>;
  onResetAll(): Promise<void>;
  onClose(): void;
}

export function EndpointSettings({
  endpoints,
  relayerUrl = DEFAULT_RELAYER_URL,
  onSave,
  onResetAll,
  onClose,
}: EndpointSettingsProps) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<Record<Network, string>>(() => ({ ...endpoints }));
  const [relayerDraft, setRelayerDraft] = useState(relayerUrl);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);

    for (const net of NETWORKS) {
      const value = draft[net].trim();
      if (!validateEndpointUrl(value)) {
        setError(t("endpoints.invalidUrl", { network: t(networkLabelKey(net)) }));
        return;
      }
    }

    const trimmedRelayer = relayerDraft.trim();
    if (!validateEndpointUrl(trimmedRelayer)) {
      setError(t("endpoints.invalidUrl", { network: t("endpoints.relayerLabel") }));
      return;
    }

    setSaving(true);
    try {
      await onSave(draft, trimmedRelayer);
      onClose();
    } finally {
      setSaving(false);
    }
  }

  async function handleResetAll() {
    setError(null);
    setSaving(true);
    try {
      setDraft({ ...DEFAULT_ENDPOINTS });
      setRelayerDraft(DEFAULT_RELAYER_URL);
      await onResetAll();
    } finally {
      setSaving(false);
    }
  }

  const isCustomRelayer = relayerDraft.trim() !== DEFAULT_RELAYER_URL;

  return (
    <section className="card">
      <div className="section-header">
        <h2 className="card-title">{t("endpoints.title")}</h2>
        <button type="button" className="btn btn-secondary" onClick={onClose}>
          {t("common.back")}
        </button>
      </div>
      <p className="card-subtitle">{t("endpoints.subtitle")}</p>

      <form className="form-stack" onSubmit={(e) => void handleSubmit(e)}>
        {NETWORKS.map((net) => {
          const networkName = t(networkLabelKey(net));
          const isCustom = draft[net].trim() !== DEFAULT_ENDPOINTS[net];
          return (
            <div key={net} className="endpoint-row">
              <div className="endpoint-label-row">
                <label className="field-label" htmlFor={`endpoint-${net}`}>
                  {t("endpoints.urlLabel", { network: networkName })}
                </label>
                {isCustom && <span className="badge">{t("endpoints.customBadge")}</span>}
              </div>
              <div className="endpoint-input-row">
                <input
                  id={`endpoint-${net}`}
                  className="input endpoint-input"
                  type="url"
                  value={draft[net]}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      [net]: e.target.value,
                    }))
                  }
                />
                <button
                  type="button"
                  className="btn btn-secondary btn-compact"
                  disabled={!isCustom || saving}
                  onClick={() =>
                    setDraft((prev) => ({
                      ...prev,
                      [net]: DEFAULT_ENDPOINTS[net],
                    }))
                  }
                >
                  {t("endpoints.resetOne")}
                </button>
              </div>
            </div>
          );
        })}

        <div className="endpoint-row">
          <div className="endpoint-label-row">
            <label className="field-label" htmlFor="endpoint-relayer">
              {t("endpoints.relayerLabel")}
            </label>
            {isCustomRelayer && <span className="badge">{t("endpoints.customBadge")}</span>}
          </div>
          <div className="endpoint-input-row">
            <input
              id="endpoint-relayer"
              className="input endpoint-input"
              type="url"
              value={relayerDraft}
              onChange={(e) => setRelayerDraft(e.target.value)}
            />
            <button
              type="button"
              className="btn btn-secondary btn-compact"
              disabled={!isCustomRelayer || saving}
              onClick={() => setRelayerDraft(DEFAULT_RELAYER_URL)}
            >
              {t("endpoints.resetOne")}
            </button>
          </div>
        </div>

        {error && (
          <p className="alert-error" role="alert">
            {error}
          </p>
        )}

        <div className="button-row">
          <button type="submit" className="btn btn-primary" disabled={saving}>
            {saving ? t("common.loading") : t("endpoints.save")}
          </button>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={saving}
            onClick={() => void handleResetAll()}
          >
            {t("endpoints.resetAll")}
          </button>
        </div>
      </form>
    </section>
  );
}
