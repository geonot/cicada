import { useEffect, useMemo, type ReactNode } from "react";
import { createI18n, DEFAULT_LOCALE, type MessageCatalog } from "./core";
import { I18nContext } from "./hooks";

export interface I18nProviderProps {
  locale?: string;
  catalogs?: Record<string, Partial<MessageCatalog>>;
  children: ReactNode;
}

export function I18nProvider({ locale = DEFAULT_LOCALE, catalogs, children }: I18nProviderProps) {
  const i18n = useMemo(() => createI18n(locale, catalogs), [locale, catalogs]);

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = i18n.locale;
      document.documentElement.dir = i18n.dir;
    }
  }, [i18n.locale, i18n.dir]);

  return <I18nContext.Provider value={i18n}>{children}</I18nContext.Provider>;
}
