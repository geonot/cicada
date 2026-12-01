import { en, type MessageCatalog, type MessageKey } from "./messages/en";

export type { MessageCatalog, MessageKey };

export type TextDirection = "ltr" | "rtl";
export type MessageParams = Record<string, string | number>;

const RTL_LANGUAGES = new Set(["ar", "arc", "dv", "fa", "ha", "he", "khw", "ks", "ku", "ps", "sd", "ug", "ur", "yi"]);

export const DEFAULT_LOCALE = "en";

const BUILTIN_CATALOGS: Record<string, Partial<MessageCatalog>> = {
  en,
};

export function languageOf(locale: string): string {
  const [lang] = locale.toLowerCase().split(/[-_]/);
  return lang ?? DEFAULT_LOCALE;
}

export function directionOf(locale: string): TextDirection {
  return RTL_LANGUAGES.has(languageOf(locale)) ? "rtl" : "ltr";
}

function interpolate(template: string, params?: MessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, key: string) => {
    const value = params[key];
    return value === undefined ? match : String(value);
  });
}

export interface I18n {
  readonly locale: string;
  readonly dir: TextDirection;
  t(key: MessageKey, params?: MessageParams): string;
  formatNumber(value: number, options?: Intl.NumberFormatOptions): string;
  formatUsd(value: number, options?: Intl.NumberFormatOptions): string;
  formatDateTime(date: Date | number, options?: Intl.DateTimeFormatOptions): string;
}

export function createI18n(
  locale: string = DEFAULT_LOCALE,
  extraCatalogs: Record<string, Partial<MessageCatalog>> = {},
): I18n {
  const normalizedLocale = locale.trim() || DEFAULT_LOCALE;
  const lang = languageOf(normalizedLocale);
  const catalog = {
    ...en,
    ...BUILTIN_CATALOGS[lang],
    ...BUILTIN_CATALOGS[normalizedLocale],
    ...extraCatalogs[lang],
    ...extraCatalogs[normalizedLocale],
  };
  const dir = directionOf(normalizedLocale);

  return {
    locale: normalizedLocale,
    dir,
    t(key: MessageKey, params?: MessageParams): string {
      return interpolate(catalog[key], params);
    },
    formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
      return new Intl.NumberFormat(normalizedLocale, options).format(value);
    },
    formatUsd(value: number, options?: Intl.NumberFormatOptions): string {
      return new Intl.NumberFormat(normalizedLocale, {
        style: "currency",
        currency: "USD",
        ...options,
      }).format(value);
    },
    formatDateTime(date: Date | number, options?: Intl.DateTimeFormatOptions): string {
      return new Intl.DateTimeFormat(normalizedLocale, options).format(date);
    },
  };
}
