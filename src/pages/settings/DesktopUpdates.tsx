import { Download, History, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { UpdatesState } from "@/desktop/Updates";
import { updateErrorKey } from "@/desktop/updatesApi";
import { Button } from "@/ui/Button";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";
import { Switch } from "@/ui/Switch";
import type { DesktopSettingsState } from "./useDesktopSettings";

export function DesktopUpdates({ updates, desktop }: { updates: UpdatesState; desktop: DesktopSettingsState }) {
  const { t, i18n } = useTranslation();
  const { settings, update } = desktop;
  const status = updates.desktop;
  const currentVersion = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : t("common.unknown");
  const version = status?.available ? status.latest : null;
  const checking = status?.phase === "checking";
  const downloading = status?.phase === "downloading";
  const restarting = status?.phase === "installing";
  const ready = status?.phase === "ready" || restarting;
  const checkedAt = status?.lastChecked && new Date(status.lastChecked).toLocaleString(i18n.resolvedLanguage, {
    dateStyle: "medium", timeStyle: "short",
  });
  const automatic = settings?.updateChecks === true;

  return (
    <Group
      title={t("updates.desktop.title")}
      icon={RefreshCw}
      flush
      id="settings-updates"
      actions={<Button icon={History} size="sm" variant="subtle" onClick={updates.showHistory}>{t("updates.notes.history")}</Button>}
    >
      <SettingRow
        label={t("updates.desktop.current", { version: currentVersion })}
        description={checkedAt ? t("updates.desktop.checked", { time: checkedAt }) : t("updates.desktop.manual")}
        tags={status?.latest && status.phase === "idle" && !version && <Tag tone="success">{t("updates.current")}</Tag>}
        control={() => (
          <Button icon={RefreshCw} loading={checking} disabled={downloading || restarting} onClick={() => void updates.checkDesktop()}>
            {t("updates.check")}
          </Button>
        )}
      >
        {status?.error && (
          <Notice tone="danger" className="row-notice" live>{t(updateErrorKey(status.error))}</Notice>
        )}
        {version && (
          <Notice
            live
            className="row-notice"
            title={t(ready ? "updates.desktop.ready" : "updates.desktop.available", { version })}
            actions={
              <Button
                variant="primary"
                icon={ready ? RefreshCw : Download}
                loading={downloading || restarting}
                disabled={checking || (ready && !!updates.blocked)}
                onClick={() => void (ready ? updates.installDesktop(version) : updates.downloadDesktop(version))}
              >
                {t(ready ? "updates.desktop.restart" : "updates.desktop.download")}
              </Button>
            }
          >
            {downloading ? t("updates.progress.downloading")
              : restarting ? t("updates.progress.installing")
              : ready && updates.blocked ? t(`updates.${updates.blocked}`)
              : ready && t(automatic && settings.autoInstall ? "updates.desktop.deferred" : "updates.desktop.restartHelp")}
          </Notice>
        )}
      </SettingRow>
      <SettingRow
        label={t("updates.desktop.schedule")}
        description={t("updates.desktop.scheduleHelp")}
        control={(ids) => (
          <Select
            disabled={!settings}
            value={automatic ? settings.updateIntervalDays : 0}
            options={[
              { value: 0, label: t("updates.desktop.off") },
              ...[1, 3, 7, 14, 30].map((value) => ({ value, label: t("updates.desktop.days", { count: value }) })),
            ]}
            onChange={(days) => update(days === 0
              ? { updateChecks: false, autoInstall: false }
              : { updateChecks: true, updateIntervalDays: days })}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      <SettingRow
        label={t("updates.desktop.autoInstall")}
        description={t("updates.desktop.autoHelp")}
        disabled={!automatic}
        control={(ids) => (
          <Switch
            checked={automatic && !!settings?.autoInstall}
            disabled={!automatic}
            onChange={(value) => update({ autoInstall: value })}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
    </Group>
  );
}
