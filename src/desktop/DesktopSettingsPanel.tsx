import { useCallback, useEffect, useState } from "react";
import toast from "react-hot-toast";
import { Bell, MonitorCog } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { ToggleControl } from "@/components/config/ToggleControl";
import { EVENT_SETTINGS_CHANGED, desktopApi, onDesktopEvent, type DesktopSettings } from "./api";

type ToggleKey = keyof DesktopSettings;

const STARTUP: Array<{ key: ToggleKey; label: string; help?: string }> = [
  { key: "autostart", label: "desktop.settings.autostart" },
  { key: "startMinimized", label: "desktop.settings.startMinimized", help: "desktop.settings.startMinimizedHelp" },
  { key: "closeToTray", label: "desktop.settings.closeToTray", help: "desktop.settings.closeToTrayHelp" },
];

const NOTIFICATIONS: Array<{ key: ToggleKey; label: string }> = [
  { key: "notifyConnected", label: "desktop.settings.notifyConnected" },
  { key: "notifyDisconnected", label: "desktop.settings.notifyDisconnected" },
  { key: "notifyLowBattery", label: "desktop.settings.notifyLowBattery" },
  { key: "notifyChargeComplete", label: "desktop.settings.notifyChargeComplete" },
];

/** Desktop-only settings, stored by the Rust side. */
export function DesktopSettingsPanel() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<DesktopSettings | null>(null);

  useEffect(() => {
    void desktopApi.getSettings().then(setSettings).catch(() => undefined);
    // The tray can toggle autostart too.
    return onDesktopEvent<DesktopSettings>(EVENT_SETTINGS_CHANGED, setSettings);
  }, []);

  const update = useCallback(
    (key: ToggleKey, value: boolean) => {
      if (!settings) {
        return;
      }
      const next = { ...settings, [key]: value };
      setSettings(next);
      desktopApi
        .setSettings(next)
        .then(setSettings)
        .catch((cause) => {
          toast.error(t("desktop.settings.saveFailed", { message: String(cause) }), { id: "desktop-settings" });
          void desktopApi.getSettings().then(setSettings).catch(() => undefined);
        });
    },
    [settings, t],
  );

  const renderToggle = ({ key, label, help }: { key: ToggleKey; label: string; help?: string }) => (
    <ToggleControl
      key={key}
      label={t(label)}
      helpContent={help ? t(help) : undefined}
      value={settings?.[key] ?? false}
      disabled={!settings}
      onChange={(value) => update(key, value)}
    />
  );

  return (
    <Card className="panel side-panel desktop-settings">
      <CardHeader className="p-0">
        <CardTitle className="panel-title">
          <MonitorCog size={18} />
          <h2>{t("desktop.settings.title")}</h2>
        </CardTitle>
      </CardHeader>
      <CardContent className="p-0">
        {STARTUP.map(renderToggle)}
        <div className="label desktop-settings-subtitle">{t("desktop.settings.notifications")}</div>
        {NOTIFICATIONS.map(renderToggle)}
        <Button
          type="button"
          variant="outline"
          className="mt-3 w-full"
          onClick={() => void desktopApi.previewFlyout().catch(() => undefined)}
        >
          <Bell size={17} />
          {t("desktop.settings.preview")}
        </Button>
      </CardContent>
    </Card>
  );
}
