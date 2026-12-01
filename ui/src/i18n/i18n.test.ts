import { describe, expect, it } from "vitest";
import { createI18n, directionOf } from "./index";

describe("i18n", () => {
  it("resolves externalized messages with interpolation and catalog overrides", () => {
    const i18n = createI18n("en-US");
    expect(i18n.dir).toBe("ltr");
    expect(i18n.t("app.name")).toBe("Cicada");
    expect(i18n.t("app.meta.version", { version: "0.1.0", apiVersion: 1 })).toBe("Core v0.1.0 (API v1)");

    const es = createI18n("es-MX", {
      es: { "app.tagline": "Dólares en autocustodia entre cadenas" },
    });
    expect(es.t("app.tagline")).toBe("Dólares en autocustodia entre cadenas");
    expect(es.t("app.name")).toBe("Cicada");
  });

  it("detects RTL locales and formats currency and numbers per locale", () => {
    expect(directionOf("ar")).toBe("rtl");
    expect(directionOf("he-IL")).toBe("rtl");
    expect(directionOf("fa-IR")).toBe("rtl");
    expect(directionOf("en-US")).toBe("ltr");

    const en = createI18n("en-US");
    expect(en.formatUsd(1234.5)).toBe("$1,234.50");
    expect(en.formatNumber(12345.67)).toBe("12,345.67");
  });
});
