import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { AdapterProvider, WasmCoreAdapter, WebPlatformAdapter } from "./adapters";
import { App } from "./App";
import { DEFAULT_LOCALE, I18nProvider } from "./i18n";
import { WalletProvider } from "./wallet";
import "./styles.css";

const core = new WasmCoreAdapter();
const platform = new WebPlatformAdapter();
const locale = typeof navigator !== "undefined" && navigator.language ? navigator.language : DEFAULT_LOCALE;

const root = document.getElementById("root");
if (!root) {
  throw new Error("Missing #root mount element");
}

createRoot(root).render(
  <StrictMode>
    <I18nProvider locale={locale}>
      <AdapterProvider core={core} platform={platform}>
        <WalletProvider>
          <App />
        </WalletProvider>
      </AdapterProvider>
    </I18nProvider>
  </StrictMode>,
);
