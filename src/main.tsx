import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import type { AppEnvironment } from "./App";
import "./i18n";
import { createDesktopSource, createWebHidSource } from "./device/sources";
import { isDesktopRuntime, isFlyoutWindow } from "./desktop/runtime";
import { tauriSettingsBackend } from "./desktop/settingsBackend";
import { tauriUpdates } from "./desktop/updatesApi";
import { tauriProfilesBackend } from "./desktop/profilesBackend";
import { initPwa } from "./pwa";
import "./styles/index.css";

async function boot() {
  const root = createRoot(document.getElementById("root")!);

  if (isFlyoutWindow()) {
    // The notification window doesn't need the configuration pages or editors.
    const { Flyout } = await import("./desktop/Flyout");
    root.render(<Flyout />);
    return;
  }

  const { default: App } = await import("./App");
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
    updatesBackend: desktop ? tauriUpdates : null,
    profilesBackend: desktop ? tauriProfilesBackend : null,
  };

  if (!desktop) {
    initPwa();
  }

  // Keep the desktop window controls even when using a simulated dongle.
  if (desktop) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    environment.mainWindow = getCurrentWindow();
  }

  root.render(
    <StrictMode>
      <App environment={environment} />
    </StrictMode>,
  );
}

void boot();
