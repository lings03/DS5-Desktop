import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { desktopApi, type ShellStrings } from "./api";
import { isDesktopRuntime } from "./runtime";

export function shellStrings(t: (key: string) => string): ShellStrings {
  return {
    appName: t("desktop.appName"),
    trayOpen: t("desktop.tray.open"),
    trayQuit: t("desktop.tray.quit"),
    trayAutostart: t("desktop.tray.autostart"),
    trayNoController: t("desktop.tray.noController"),
    modelDualSense: t("device.modelDualSense"),
    modelDualSenseEdge: t("device.modelDualSenseEdge"),
    charging: t("device.batteryCharging"),
    full: t("device.batteryFull"),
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
