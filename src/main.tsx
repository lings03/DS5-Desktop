import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App, { type AppEnvironment } from "./App";
import "./i18n";
import { createDesktopSource, createWebHidSource } from "./device/sources";
import { isDesktopRuntime, isFlyoutWindow } from "./desktop/runtime";
import { tauriSettingsBackend } from "./desktop/settingsBackend";
import { tauriProfilesBackend } from "./desktop/profilesBackend";
import { initPwa } from "./pwa";
import "./styles/index.css";

async function boot() {
  const root = createRoot(document.getElementById("root")!);

  if (isFlyoutWindow()) {
    // The desktop app's notification window loads the same bundle.
    const { Flyout } = await import("./desktop/Flyout");
    root.render(<Flyout />);
    return;
  }

  const desktop = isDesktopRuntime();
  let environment: AppEnvironment | null = null;

  // Dev-only fake controller. `import.meta.env.DEV` is a build-time constant,
  // so the mock is not even part of a production bundle.
  if (import.meta.env.DEV) {
    if (new URLSearchParams(window.location.search).has("flyout-preview")) {
      const { FlyoutPreview } = await import("./dev/FlyoutPreview");
      root.render(<FlyoutPreview />);
      return;
    }
    const { setupMock } = await import("./dev/mock");
    environment = setupMock();
  }

  environment ??= {
    source: desktop ? createDesktopSource() : createWebHidSource(),
    settingsBackend: desktop ? tauriSettingsBackend : null,
    profilesBackend: desktop ? tauriProfilesBackend : null,
  };

  if (!desktop) {
    initPwa();
  }

  root.render(
    <StrictMode>
      <App environment={environment} />
    </StrictMode>,
  );
}

void boot();
