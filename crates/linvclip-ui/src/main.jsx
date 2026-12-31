import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter";
import { I18nProvider } from "./i18n/index.jsx";
import { ConfigProvider } from "./contexts/ConfigContext.jsx";
import { KeybindingProvider } from "./contexts/KeybindingContext.jsx";
import ErrorBoundary from "./components/ErrorBoundary.jsx";
import App from "./App";
import "./styles/themes.css";
import "./styles/base.css";
import "./styles/list.css";
import "./styles/pickers.css";
import "./styles/overlays.css";
// Surface styles (html[data-morph]); last, so it wins ties with the rules above.
import "./styles/morphism.css";

// Platform-specific CSS hooks (window chrome differs between Windows and Linux).
document.documentElement.dataset.platform = /Windows/i.test(navigator.userAgent) ? "windows" : "linux";

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    <ErrorBoundary>
      <I18nProvider defaultLang="en">
        <ConfigProvider>
          <KeybindingProvider>
            <App />
          </KeybindingProvider>
        </ConfigProvider>
      </I18nProvider>
    </ErrorBoundary>
  </React.StrictMode>
);
