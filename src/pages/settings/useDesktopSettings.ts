import { createContext, useCallback, useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { DesktopSettings } from "@/desktop/api";
import type { DesktopSettingsBackend } from "@/desktop/settingsBackend";
import { toast } from "@/ui/toast";

export const SettingsBackendContext = createContext<DesktopSettingsBackend | null>(null);

export interface DesktopSettingsState {
  /** Null in the browser build, or while loading. */
  settings: DesktopSettings | null;
  available: boolean;
  update: <K extends keyof DesktopSettings>(key: K, value: DesktopSettings[K]) => void;
  previewFlyout: () => void;
}

/** App settings take effect immediately (no staging): they are local, not on the dongle. */
export function useDesktopSettings(): DesktopSettingsState {
  const { t } = useTranslation();
  const backend = useContext(SettingsBackendContext);
  const [settings, setSettings] = useState<DesktopSettings | null>(null);

  useEffect(() => {
    if (!backend) {
      return;
    }
    let active = true;
    void backend
      .get()
      .then((value) => active && setSettings(value))
      .catch(() => undefined);
    const off = backend.subscribe(setSettings);
    return () => {
      active = false;
      off();
    };
  }, [backend]);

  const update = useCallback(
    <K extends keyof DesktopSettings>(key: K, value: DesktopSettings[K]) => {
      if (!backend || !settings) {
        return;
      }
      setSettings({ ...settings, [key]: value });
      backend
        .set({ [key]: value } as Partial<DesktopSettings>)
        .then(setSettings)
        .catch((cause) => {
          toast.error(t("settings.saveFailed", { message: String(cause) }), { id: "desktop-settings" });
          void backend.get().then(setSettings).catch(() => undefined);
        });
    },
    [backend, settings, t],
  );

  const previewFlyout = useCallback(() => {
    void backend?.previewFlyout().catch(() => undefined);
  }, [backend]);

  return { settings, available: backend !== null, update, previewFlyout };
}
