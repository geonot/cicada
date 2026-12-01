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
  formatDecimal(value: string, options?: Intl.NumberFormatOptions): string;
  formatUsd(value: number, options?: Intl.NumberFormatOptions): string;
  formatUsdDecimal(value: string, options?: Intl.NumberFormatOptions): string;
  formatUsdMicros(micros: string, options?: Intl.NumberFormatOptions): string;
  formatDateTime(date: Date | number, options?: Intl.DateTimeFormatOptions): string;
}

function microsToDecimalString(micros: string): { decimal: string; fracDigits: number } {
  const value = BigInt(micros);
  const neg = value < 0n;
  const abs = neg ? -value : value;
  const whole = abs / 1_000_000n;
  const fracPadded = (abs % 1_000_000n).toString().padStart(6, "0");
  const fracTrimmed = fracPadded.replace(/0+$/, "");
  const fracDigits = Math.max(2, fracTrimmed.length);
  return {
    decimal: `${neg ? "-" : ""}${whole.toString()}.${fracPadded.slice(0, fracDigits)}`,
    fracDigits,
  };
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
    formatDecimal(value: string, options?: Intl.NumberFormatOptions): string {
      return new Intl.NumberFormat(normalizedLocale, options).format(value as unknown as number);
    },
    formatUsd(value: number, options?: Intl.NumberFormatOptions): string {
      return new Intl.NumberFormat(normalizedLocale, {
        style: "currency",
        currency: "USD",
        ...options,
      }).format(value);
    },
    formatUsdDecimal(value: string, options?: Intl.NumberFormatOptions): string {
      const trimmed = value.trim().replace(/^\$/, "");
      const dot = trimmed.indexOf(".");
      const rawFrac = dot >= 0 ? trimmed.slice(dot + 1).replace(/0+$/, "") : "";
      const fracDigits = Math.min(6, Math.max(2, rawFrac.length));
      return new Intl.NumberFormat(normalizedLocale, {
        style: "currency",
        currency: "USD",
        minimumFractionDigits: fracDigits,
        maximumFractionDigits: fracDigits,
        ...options,
      }).format(trimmed as unknown as number);
    },
    formatUsdMicros(micros: string, options?: Intl.NumberFormatOptions): string {
      const { decimal, fracDigits } = microsToDecimalString(micros);
      return new Intl.NumberFormat(normalizedLocale, {
        style: "currency",
        currency: "USD",
        minimumFractionDigits: fracDigits,
        maximumFractionDigits: fracDigits,
        ...options,
      }).format(decimal as unknown as number);
    },
    formatDateTime(date: Date | number, options?: Intl.DateTimeFormatOptions): string {
      return new Intl.DateTimeFormat(normalizedLocale, options).format(date);
    },
  };
}
