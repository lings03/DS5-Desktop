import { useEffect, useState, type ReactNode } from "react";
import { GitFork, Heart, MessageCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useDevice } from "@/device/DeviceContext";
import { LINKS } from "@/desktop/links";
import { isDesktopRuntime } from "@/desktop/runtime";
import { ExternalLink } from "@/ui/ExternalLink";
import { Group } from "@/ui/Group";
import { Page } from "@/ui/Page";

/** The app version: from Tauri in the desktop app, from package.json in the browser build. */
function useAppVersion(): string | null {
  const [version, setVersion] = useState<string | null>(typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : null);
  useEffect(() => {
    if (!isDesktopRuntime()) {
      return;
    }
    let active = true;
    void import("@tauri-apps/api/app")
      .then(({ getVersion }) => getVersion())
      .then((value) => active && setVersion(value))
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);
  return version;
}

export function AboutPage() {
  const { t } = useTranslation();
  const device = useDevice();
  const version = useAppVersion();

  return (
    <Page title={t("about.title")} description={t("about.description")}>
      <div className="stack-lg">
        <section className="card about-hero">
          <img src="/pwa-icon.svg" alt="" width={56} height={56} draggable={false} />
          <div>
            <h2 className="about-name">{t("app.name")}</h2>
            <p className="muted">{t("about.tagline")}</p>
            <dl className="about-versions">
              <div>
                <dt>{t("about.appVersion")}</dt>
                <dd className="selectable mono">{version ?? t("common.unknown")}</dd>
              </div>
              <div>
                <dt>{t("about.supportedFirmware")}</dt>
                <dd className="selectable mono">{__SUPPORTED_FIRMWARE__}</dd>
              </div>
              <div>
                <dt>{t("about.firmwareVersion")}</dt>
                <dd className="selectable mono">
                  {device.firmwareVersion ?? (device.connected ? t("common.unknown") : t("about.firmwareNotConnected"))}
                </dd>
              </div>
            </dl>
          </div>
        </section>

        <Group title={t("about.thisProject")} icon={GitFork} id="about-project">
          <p className="about-text">{t("about.thisProjectBody")}</p>
          <LinkList>
            <LinkRow label={t("about.firmware")} href={LINKS.firmware} />
            <LinkRow label={t("about.client")} href={LINKS.client} />
          </LinkList>
        </Group>

        <Group title={t("about.original")} icon={Heart} id="about-original" className="group-credit">
          <p className="about-text">{t("about.originalBody")}</p>
          <LinkList>
            <LinkRow label={t("about.firmware")} href={LINKS.upstreamFirmware} />
            <LinkRow label={t("about.client")} href={LINKS.upstreamClient} />
          </LinkList>
        </Group>

        <Group title={t("about.acknowledgements")} id="about-thanks">
          <LinkList>
            <LinkRow label={t("about.artwork")} href={LINKS.dualsenseTester} note={t("about.artworkNote")} />
          </LinkList>
        </Group>

        <Group title={t("about.community")} icon={MessageCircle} id="about-community">
          <LinkList>
            <LinkRow label={t("about.discord")} href={LINKS.discord} note={t("about.discordNote")} />
            <LinkRow label={t("about.issues")} href={`${LINKS.client}/issues`} note={t("about.issuesNote")} />
          </LinkList>
        </Group>
      </div>
    </Page>
  );
}

function LinkList({ children }: { children: ReactNode }) {
  return <ul className="link-list">{children}</ul>;
}

function LinkRow({ label, href, note }: { label: string; href: string; note?: string }) {
  return (
    <li className="link-row">
      <span className="link-row-label">{label}</span>
      <span className="link-row-target">
        <ExternalLink href={href} showIcon>
          {href.replace(/^https:\/\//, "")}
        </ExternalLink>
        {note ? <span className="link-row-note">{note}</span> : null}
      </span>
    </li>
  );
}
