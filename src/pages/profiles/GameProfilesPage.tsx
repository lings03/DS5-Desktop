import { useState } from "react";
import { MonitorDown, SlidersHorizontal } from "lucide-react";
import { useTranslation } from "react-i18next";
import { LINKS } from "@/desktop/links";
import { useDesktopSettings } from "@/pages/settings/useDesktopSettings";
import { exitGraceOptions, newDraft, newProfileId, profileToDraft } from "@/profiles/profileModel";
import { useProfiles } from "@/profiles/ProfilesContext";
import { EmptyState } from "@/ui/EmptyState";
import { ExternalLink } from "@/ui/ExternalLink";
import { Group } from "@/ui/Group";
import { Notice } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";
import { Spinner } from "@/ui/Spinner";
import { Switch } from "@/ui/Switch";
import { toast } from "@/ui/toast";
import { ProfileEditor } from "./ProfileEditor";
import { ProfileList } from "./ProfileList";
import { ProfileNotices } from "./ProfileNotices";

/**
 * Per-game controller identity and mapping. Profiles live on this PC (the
 * desktop backend's profiles.json), so they can be edited without a
 * controller; the backend applies them through the dongle's runtime overlay.
 */
export function GameProfilesPage() {
  const { t } = useTranslation();
  const profiles = useProfiles();

  if (!profiles.available) {
    return (
      <Page title={t("profiles.title")} description={t("profiles.description")}>
        <section className="card">
          <EmptyState icon={MonitorDown} title={t("profiles.webTitle")}>
            <p>{t("profiles.webBody")}</p>
            <p className="empty-state-link">
              <ExternalLink href={LINKS.client}>{t("profiles.webLink")}</ExternalLink>
            </p>
          </EmptyState>
        </section>
      </Page>
    );
  }

  if (profiles.draft) {
    return <ProfileEditor key={profiles.draft.id} draft={profiles.draft} />;
  }

  return <ProfilesOverview />;
}

function ProfilesOverview() {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const config = profiles.config;

  const add = () => {
    profiles.editDraft(newDraft(newProfileId(config?.profiles ?? [])));
  };

  return (
    <Page title={t("profiles.title")} description={t("profiles.description")}>
      {config === null ? (
        profiles.loadError ? (
          <Notice tone="danger" title={t("profiles.loadFailed")}>
            <span className="selectable">{profiles.loadError}</span>
          </Notice>
        ) : (
          <div className="loading-block" role="status">
            <Spinner size={18} />
            <span>{t("profiles.loading")}</span>
          </div>
        )
      ) : (
        <>
          <ProfileNotices />
          <ProfileList config={config} onAdd={add} onEdit={(profile) => profiles.editDraft(profileToDraft(profile))} />
          {config.profiles.length > 0 ? <SwitchingSettings /> : null}
        </>
      )}
    </Page>
  );
}

/** Master switch, pause, exit grace and notifications: they apply at once. */
function SwitchingSettings() {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const desktop = useDesktopSettings();
  const config = profiles.config!;
  const paused = profiles.state?.paused ?? desktop.settings?.profilesPaused ?? false;
  const [pausing, setPausing] = useState(false);

  const saveConfig = async (patch: Partial<typeof config>) => {
    const result = await profiles.save({ ...config, ...patch });
    if (!result.ok) {
      toast.error(t("profiles.list.saveFailed", { message: result.message }), { id: "profiles-settings" });
    }
  };

  const setPaused = async (value: boolean) => {
    setPausing(true);
    try {
      await profiles.setPaused(value);
    } catch (cause) {
      toast.error(t("profiles.list.saveFailed", { message: String(cause) }), { id: "profiles-settings" });
    } finally {
      setPausing(false);
    }
  };

  const graceLabel = (seconds: number) =>
    seconds === 0 ? t("profiles.switching.exitGraceNone") : t("profiles.switching.seconds", { count: seconds });

  return (
    <Group title={t("profiles.switching.title")} icon={SlidersHorizontal} flush id="profiles-switching">
      <SettingRow
        label={t("profiles.switching.enabledLabel")}
        description={t("profiles.switching.enabledDescription")}
        control={(ids) => (
          <Switch
            checked={config.enabled}
            onChange={(enabled) => void saveConfig({ enabled })}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      <SettingRow
        label={t("profiles.switching.pausedLabel")}
        description={t("profiles.switching.pausedDescription")}
        disabled={!config.enabled}
        control={(ids) => (
          <Switch
            checked={paused}
            onChange={(value) => void setPaused(value)}
            disabled={!config.enabled || pausing}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      <SettingRow
        label={t("profiles.switching.exitGraceLabel")}
        description={t("profiles.switching.exitGraceDescription")}
        control={(ids) => (
          <Select<number>
            value={config.exitGraceSeconds}
            options={exitGraceOptions(config.exitGraceSeconds).map((seconds) => ({ value: seconds, label: graceLabel(seconds) }))}
            onChange={(exitGraceSeconds) => void saveConfig({ exitGraceSeconds })}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        )}
      />
      {desktop.available ? (
        <SettingRow
          label={t("profiles.switching.notifyLabel")}
          description={t("profiles.switching.notifyDescription")}
          disabled={!desktop.settings}
          control={(ids) => (
            <Switch
              checked={desktop.settings?.notifyProfileSwitch ?? false}
              onChange={(value) => desktop.update({ notifyProfileSwitch: value })}
              disabled={!desktop.settings}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          )}
        />
      ) : null}
    </Group>
  );
}
