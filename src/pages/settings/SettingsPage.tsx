import { Bell, Languages, MonitorCog, Palette, RefreshCw } from "lucide-react";
import { refreshWebCache } from "@/pwa";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import type { DesktopSettings } from "@/desktop/api";
import { useUpdates } from "@/desktop/Updates";
import type { ThemeMode } from "@/hooks/useTheme";
import { LANGUAGES, type Language } from "@/i18n/languages";
import { Button } from "@/ui/Button";
import { Group } from "@/ui/Group";
import { Notice } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { Segmented } from "@/ui/Segmented";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";
import { Switch } from "@/ui/Switch";
import { useDesktopSettings } from "./useDesktopSettings";
import { DesktopUpdates } from "./DesktopUpdates";

/** `profilesPaused` is a switch on the Game profiles page and in the tray, not here. */
type ToggleKey = Exclude<keyof DesktopSettings, "profilesPaused" | "updateIntervalDays" | "updateChecks" | "autoInstall">;

const STARTUP: readonly ToggleKey[] = ["autostart", "startMinimized", "closeToTray"];
const NOTIFICATIONS: readonly ToggleKey[] = [
  "notifyConnected",
  "notifyDisconnected",
  "notifyLowBattery",
  "notifyChargeComplete",
  "notifyProfileSwitch",
];

/** Settings of this app (not of the dongle). They apply immediately. */
export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const { theme, setTheme } = useApp();
  const desktop = useDesktopSettings();
  const updates = useUpdates();
  const language = (LANGUAGES.find((entry) => i18n.resolvedLanguage?.startsWith(entry.code))?.code ?? "en") as Language;

  const toggle = (key: ToggleKey, disabled = false) => (
    <SettingRow
      key={key}
      label={t(`settings.${key}.label`)}
      description={t(`settings.${key}.description`)}
      disabled={!desktop.settings || disabled}
      control={(ids) => (
        <Switch
          checked={desktop.settings?.[key] ?? false}
          onChange={(value) => desktop.update({ [key]: value })}
          disabled={!desktop.settings || disabled}
          aria-labelledby={ids.labelId}
          aria-describedby={ids.descriptionId}
        />
      )}
    />
  );

  return (
    <Page title={t("settings.title")} description={t("settings.description")}>
      <div className="stack-lg">
        <Group title={t("settings.groups.appearance")} icon={Palette} flush id="settings-appearance">
          <SettingRow
            label={t("settings.theme.label")}
            description={t("settings.theme.description")}
            control={(ids) => (
              <Segmented<ThemeMode>
                value={theme}
                onChange={setTheme}
                aria-labelledby={ids.labelId}
                options={[
                  { value: "system", label: t("settings.theme.system") },
                  { value: "light", label: t("settings.theme.light") },
                  { value: "dark", label: t("settings.theme.dark") },
                ]}
              />
            )}
          />
          <SettingRow
            label={
              <span className="label-with-icon">
                <Languages size={14} aria-hidden="true" />
                {t("settings.language.label")}
              </span>
            }
            description={t("settings.language.description")}
            control={(ids) => (
              <Select<Language>
                value={language}
                options={LANGUAGES.map((entry) => ({ value: entry.code, label: entry.name }))}
                onChange={(code) => void i18n.changeLanguage(code)}
                aria-labelledby={ids.labelId}
              />
            )}
          />
        </Group>

        {desktop.available ? (
          <>
            {updates && <DesktopUpdates updates={updates} desktop={desktop} />}
            <Group title={t("settings.groups.startup")} icon={MonitorCog} flush id="settings-startup">
              {STARTUP.map((key) => toggle(key, key === "startMinimized" && !desktop.settings?.autostart))}
            </Group>
            <Group
              title={t("settings.groups.notifications")}
              description={t("settings.notificationsDescription")}
              icon={Bell}
              flush
              id="settings-notifications"
              actions={
                <Button size="sm" icon={Bell} onClick={desktop.previewFlyout}>
                  {t("settings.preview")}
                </Button>
              }
            >
              {NOTIFICATIONS.map((key) => toggle(key))}
            </Group>
          </>
        ) : (
          <>
            <Group flush id="settings-web">
              <SettingRow
                label={t("settings.cache.label")}
                description={t("settings.cache.description")}
                control={() => (
                  <Button icon={RefreshCw} onClick={() => void refreshWebCache()}>
                    {t("settings.cache.action")}
                  </Button>
                )}
              />
            </Group>
            <Notice tone="info" title={t("settings.webOnlyTitle")}>
              {t("settings.webOnlyBody")}
            </Notice>
          </>
        )}
      </div>
    </Page>
  );
}
