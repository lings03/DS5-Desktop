import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { desktopApi, type ShellStrings } from "./api";
import { isDesktopRuntime } from "./runtime";

export function shellStrings(t: (key: string) => string): ShellStrings {
  return {
    appName: t("app.name"),
    trayOpen: t("tray.open"),
    trayQuit: t("tray.quit"),
    trayAutostart: t("tray.autostart"),
    trayNoController: t("tray.noController"),
    modelDualSense: t("device.modelDualSense"),
    modelDualSenseEdge: t("device.modelDualSenseEdge"),
    charging: t("battery.charging"),
    full: t("battery.full"),
    // `{name}` / `{model}` are filled in by the Rust side (single braces: i18next leaves them alone).
    trayPauseProfiles: t("tray.pauseProfiles"),
    trayProfileNone: t("tray.profileNone"),
    trayProfileActive: t("tray.profileActive"),
    trayProfileEmulating: t("tray.profileEmulating"),
    trayProfilePaused: t("tray.profilePaused"),
    trayProfileDisabled: t("tray.profileDisabled"),
    trayProfileSuspended: t("tray.profileSuspended"),
    trayProfileUnsupported: t("tray.profileUnsupported"),
  };
}

/** Keeps the tray menu and tooltip in the selected language. */
export function useDesktopShellStrings() {
  const { t, i18n } = useTranslation();

  useEffect(() => {
    if (!isDesktopRuntime()) {
      return;
    }
    void desktopApi.setShellStrings(shellStrings(t)).catch(() => undefined);
  }, [i18n.resolvedLanguage, t]);
}
