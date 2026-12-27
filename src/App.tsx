import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { AppContext } from "@/app/AppContext";
import { Sidebar } from "@/app/Sidebar";
import { useRoute, type Route } from "@/app/routes";
import { DeviceProvider, useDevice, useDrafts } from "@/device/DeviceContext";
import type { DeviceSource } from "@/device/sources";
import type { DesktopSettingsBackend } from "@/desktop/settingsBackend";
import { UpdatesProvider, useUpdates } from "@/desktop/Updates";
import { WindowControls, type MainWindow } from "@/desktop/WindowControls";
import type { UpdatesBackend } from "@/desktop/updatesApi";
import type { ProfilesBackend } from "@/desktop/profilesBackend";
import { useAppBehaviour } from "@/desktop/useAppBehaviour";
import { useQuitGuard } from "@/desktop/useQuitGuard";
import { useDesktopShellStrings } from "@/desktop/useDesktopShell";
import { useTheme } from "@/hooks/useTheme";
import { AboutPage } from "@/pages/about/AboutPage";
import { ButtonsPage } from "@/pages/buttons/ButtonsPage";
import { DonglePage } from "@/pages/dongle/DonglePage";
import { FirmwarePage } from "@/pages/firmware/FirmwarePage";
import { OverviewPage } from "@/pages/overview/OverviewPage";
import { PairingsPage } from "@/pages/pairings/PairingsPage";
import { GameProfilesPage } from "@/pages/profiles/GameProfilesPage";
import { SettingsPage } from "@/pages/settings/SettingsPage";
import { ShortcutsPage } from "@/pages/shortcuts/ShortcutsPage";
import { ProfilesProvider, useProfiles } from "@/profiles/ProfilesContext";
import { AppToaster } from "@/ui/toast";
import { SettingsBackendContext } from "@/pages/settings/useDesktopSettings";

export interface AppEnvironment {
  mainWindow?: MainWindow;
  source: DeviceSource;
  /** Desktop-only settings; null in the browser. */
  settingsBackend: DesktopSettingsBackend | null;
  updatesBackend: UpdatesBackend | null;
  /** Game profiles; null in the browser (they need the desktop app). */
  profilesBackend: ProfilesBackend | null;
  /** Development helpers (mock controls); never present in a production build. */
  devTools?: ReactNode;
}

export default function App({ environment }: { environment: AppEnvironment }) {
  const theme = useTheme();
  const [route, navigate] = useRoute();
  useDesktopShellStrings();
  useAppBehaviour();

  const app = useMemo(
    () => ({ ...theme, route, navigate }),
    [theme, route, navigate],
  );

  return (
    <AppContext.Provider value={app}>
      <SettingsBackendContext.Provider value={environment.settingsBackend}>
        <ProfilesProvider backend={environment.profilesBackend}>
          <DeviceProvider source={environment.source}>
            <Shell route={route} navigate={navigate} environment={environment} />
            <AppToaster />
            {environment.devTools}
          </DeviceProvider>
        </ProfilesProvider>
      </SettingsBackendContext.Provider>
    </AppContext.Provider>
  );
}

function Shell({ route, navigate, environment }: { route: Route; navigate: (route: Route) => void; environment: AppEnvironment }) {
  const { mainWindow, updatesBackend } = environment;
  const contentRef = useRef<HTMLElement>(null);
  const firstRender = useRef(true);
  const drafts = useDrafts();
  const profiles = useProfiles();
  const device = useDevice();
  const dirty = drafts.config.dirty || drafts.remap.dirty || drafts.shortcuts.dirty || profiles.draftDirty;
  const busy = profiles.saving || device.busy || (device.phase !== "ready" && device.phase !== "idle");
  const quitDialog = useUnloadGuard(dirty);

  // A new page starts at the top, and keyboard users land on its title.
  useEffect(() => {
    contentRef.current?.scrollTo({ top: 0 });
    if (firstRender.current) {
      firstRender.current = false;
      return;
    }
    contentRef.current?.querySelector<HTMLElement>("[data-page-title]")?.focus({ preventScroll: true });
  }, [route]);

  return (
    <UpdatesProvider backend={updatesBackend} blocked={dirty ? "unsaved" : busy ? "busy" : null}>
      <div className={mainWindow ? "app app-window" : "app"}>
        <Sidebar route={route} onNavigate={navigate} />
        {mainWindow && <WindowControls main={mainWindow} />}
        <main className="content" ref={contentRef}>
          <PageFor route={route} />
        </main>
        {quitDialog}
      </div>
    </UpdatesProvider>
  );
}

function PageFor({ route }: { route: Route }) {
  const updates = useUpdates();
  const { shell } = useDevice();
  switch (route) {
    case "overview":
      return <OverviewPage />;
    case "profiles":
      return <GameProfilesPage />;
    case "buttons":
      return <ButtonsPage />;
    case "shortcuts":
      return <ShortcutsPage />;
    case "dongle":
      return <DonglePage />;
    case "pairings":
      return shell === "desktop" ? <PairingsPage /> : <OverviewPage />;
    case "firmware":
      return updates ? <FirmwarePage updates={updates} /> : <OverviewPage />;
    case "settings":
      return <SettingsPage />;
    case "about":
      return <AboutPage />;
  }
}

/**
 * Unsaved drafts survive page switches; a browser tab reload asks first, and
 * so does quitting the desktop app (tray Quit, or closing without close-to-tray).
 */
function useUnloadGuard(dirty: boolean) {
  const quitDialog = useQuitGuard(dirty);
  useEffect(() => {
    if (!dirty) {
      return;
    }
    const onBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, [dirty]);
  return quitDialog;
}
