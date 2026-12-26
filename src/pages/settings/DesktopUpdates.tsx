import { useState } from "react";
import { Download, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { UpdatesState } from "@/desktop/Updates";
import { updateErrorKey } from "@/desktop/updatesApi";
import { Button } from "@/ui/Button";
import { ConfirmDialog } from "@/ui/Dialog";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";
import { Switch } from "@/ui/Switch";
import type { DesktopSettingsState } from "./useDesktopSettings";

export function DesktopUpdates({ updates, desktop }: { updates: UpdatesState; desktop: DesktopSettingsState }) {
  const { t, i18n } = useTranslation();
  const [confirm, setConfirm] = useState<string | null>(null);
  const { settings, update } = desktop;
  const status = updates.desktop;
  const currentVersion = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : t("common.unknown");
  const version = status?.available ? status.latest : null;
  const checking = status?.phase === "checking";
  const checkedAt = status?.lastChecked && new Date(status.lastChecked).toLocaleString(i18n.resolvedLanguage, {
    dateStyle: "medium", timeStyle: "short",
  });
  const automatic = settings?.updateChecks === true;

  return (
    <Group title={t("updates.desktop.title")} icon={RefreshCw} flush id="settings-updates">
      <SettingRow
        label={t("updates.desktop.current", { version: currentVersion })}
        description={checkedAt ? t("updates.desktop.checked", { time: checkedAt }) : t("updates.desktop.manual")}
        tags={status?.latest && status.phase === "idle" && !version && <Tag tone="success">{t("updates.current")}</Tag>}
        control={() => (
          <Button icon={RefreshCw} loading={checking} onClick={() => void updates.checkDesktop()}>
            {t("updates.check")}
          </Button>
        )}
      >
        {status?.phase === "error" && (
          <Notice tone="danger" className="row-notice" live>{t(updateErrorKey(status.error))}</Notice>
        )}
        {version && (
          <Notice
            live
            className="row-notice"
            title={t("updates.desktop.available", { version })}
            actions={
              <Button variant="primary" icon={Download} disabled={checking || !!updates.blocked} onClick={() => setConfirm(version)}>
                {t("updates.desktop.install")}
              </Button>
            }
          >
            {updates.blocked ? t(`updates.${updates.blocked}`)
              : status?.phase === "deferred" && automatic && settings.autoInstall ? t("updates.desktop.deferred") : null}
          </Notice>
        )}
      </SettingRow>
      <SettingRow
        label={t("updates.desktop.schedule")}
        description={t("updates.desktop.scheduleHelp")}
        control={(ids) => (
          <Switch
            checked={automatic}
            disabled={!settings}
            onChange={(value) => update("updateChecks", value)}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      <SettingRow
        label={t("updates.desktop.interval")}
        disabled={!automatic}
        control={(ids) => (
          <Select
            disabled={!automatic}
            value={settings?.updateIntervalDays ?? 7}
            options={[1, 3, 7, 14, 30].map((value) => ({ value, label: t("updates.desktop.days", { count: value }) }))}
            onChange={(value) => update("updateIntervalDays", value)}
            aria-labelledby={ids.labelId}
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
            onChange={(value) => update("autoInstall", value)}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      {confirm && confirm === version && !updates.blocked && (
        <ConfirmDialog
          title={t("updates.desktop.installVersion", { version })}
          confirmLabel={t("updates.desktop.install")}
          cancelLabel={t("updates.cancel")}
          onCancel={() => setConfirm(null)}
          onConfirm={() => {
            setConfirm(null);
            void updates.installDesktop(confirm);
          }}
        >
          {t("updates.desktop.restart")}
        </ConfirmDialog>
      )}
    </Group>
  );
}
