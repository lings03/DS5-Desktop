import { Layers } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useDevice } from "@/device/DeviceContext";
import { supportsRuntimeProfiles } from "@/device/identity";
import { EmptyState } from "@/ui/EmptyState";
import { Notice } from "@/ui/Notice";
import { Page } from "@/ui/Page";

/**
 * Per-game controller identity and mapping. Placeholder until the profile
 * editor lands; it will reuse RemapEditor and ShortcutsEditor on a profile's
 * own tables.
 */
export function GameProfilesPage() {
  const { t } = useTranslation();
  const device = useDevice();
  const supported = supportsRuntimeProfiles(device.status);

  return (
    <Page title={t("profiles.title")} description={t("profiles.description")}>
      <div className="stack-lg">
        {supported === false ? (
          <Notice tone="warning" title={t("overview.oldFirmwareTitle")}>
            {t("overview.oldFirmwareBody")}
          </Notice>
        ) : null}
        <section className="card">
          <EmptyState icon={Layers} title={t("profiles.comingTitle")}>
            <p>{t("profiles.comingBody")}</p>
            <ul className="bullet-list">
              <li>{t("profiles.point1")}</li>
              <li>{t("profiles.point2")}</li>
              <li>{t("profiles.point3")}</li>
            </ul>
          </EmptyState>
        </section>
      </div>
    </Page>
  );
}
