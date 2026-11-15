import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./i18n";
import { initPwa } from "./pwa";
import { isDesktopRuntime, isFlyoutWindow } from "./desktop/runtime";
import "./styles.css";

if (!isDesktopRuntime()) {
  initPwa();
}

const root = ReactDOM.createRoot(document.getElementById("root")!);

if (isFlyoutWindow()) {
  // The desktop app's notification window loads the same bundle.
  void import("./desktop/Flyout").then(({ Flyout }) => root.render(<Flyout />));
} else {
  root.render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
