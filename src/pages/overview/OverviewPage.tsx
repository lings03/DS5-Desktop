import type { ReactNode } from "react";
import {
  ArrowRight,
  BatteryCharging,
  Headphones,
  Mic,
  PlugZap,
  RotateCw,
  Speaker,
  Layers,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ProfileEngineState } from "@/desktop/profilesApi";
import { useApp } from "@/app/AppContext";
import { BatteryGlyph, batteryTone } from "@/components/BatteryMeter";
import { ControllerArtwork } from "@/components/ControllerArtwork";
import { SignalBars } from "@/components/SignalBars";
import { useDevice } from "@/device/DeviceContext";
import { modelKey, supportsRuntimeProfiles } from "@/device/identity";
import { signalQuality } from "@/device/signal";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";
import { Spinner } from "@/ui/Spinner";
import { cx } from "@/ui/cx";
import { ConnectGuide } from "./ConnectGuide";
import { PendingReconnectNotice } from "@/pages/dongle/PendingReconnectNotice";
import { useProfiles } from "@/profiles/ProfilesContext";
import { useOpenProfile } from "@/profiles/useOpenProfile";

export function OverviewPage() {
  const device = useDevice();
  const { t } = useTranslation();

  if (!device.connected || !device.identity) {
    if (device.phase === "connecting" || device.phase === "reconnecting") {
      return (
        <div className="page">
          <div className="overview-waiting" role="status">
            <Spinner size={20} />
            <div>
              <h1 tabIndex={-1} data-page-title>
                {t(device.phase === "reconnecting" ? "status.reconnecting" : "status.connecting")}
              </h1>
              <p>{t(device.phase === "reconnecting" ? "overview.reconnectingHint" : "overview.connectingHint")}</p>
            </div>
          </div>
        </div>
      );
    }
    return <ConnectGuide />;
  }

  return <ConnectedOverview />;
}

function ConnectedOverview() {
  const { t } = useTranslation();
  const { navigate } = useApp();
  const device = useDevice();
  const identity = device.identity!;
  const status = device.status;
  const battery = status?.battery ?? null;
  const tone = batteryTone(battery);
  const quality = signalQuality(status?.rssi ?? null);
  const profiles = supportsRuntimeProfiles(status);
  const profileActive = Boolean(status?.runtime && status.runtime.parts !== 0);
  const engine = useProfiles();
  const openProfile = useOpenProfile();
  const state = engine.available ? engine.state : null;
  // The profile the PC's view of the controller comes from, when one emulates.
  const emulatingFor = identity.emulated && state?.desired.identity ? state.identityProfileName : null;

  const batteryWord = !battery
    ? t("battery.unknown")
    : battery.error
      ? t("battery.error")
      : battery.full
        ? t("battery.full")
        : battery.charging
          ? t("battery.charging")
          : tone === "critical"
            ? t("battery.critical")
            : tone === "low"
              ? t("battery.low")
              : t("battery.onBattery");

  const chips: Array<{ key: string; icon: LucideIcon; label: string; active?: boolean }> = [];
  if (status?.plug?.dock) {
    chips.push({ key: "dock", icon: PlugZap, label: t("chips.docked") });
  } else if (status?.plug?.usbPower) {
    chips.push({ key: "usb", icon: BatteryCharging, label: t("chips.usbPower") });
  }
  if (status?.plug?.headphones) {
    chips.push({ key: "headphones", icon: Headphones, label: t("chips.headphones") });
  }
  if (status?.audio?.micActive) {
    chips.push({ key: "mic", icon: Mic, label: t("chips.micActive"), active: true });
  }
  if (status?.audio?.speakerActive) {
    chips.push({ key: "speaker", icon: Speaker, label: t("chips.speakerActive"), active: true });
  }

  return (
    <div className="page">
      <section className="hero card" aria-labelledby="overview-model">
        <div className="hero-art">
          <ControllerArtwork model={identity.real} className="artwork-static" />
        </div>
        <div className="hero-info">
          <div className="hero-titles">
            <p className="eyebrow">{t("overview.connectedController")}</p>
            <h1 id="overview-model" tabIndex={-1} data-page-title>
              {device.controllerNames.activeName ?? t(modelKey(identity.real))}
            </h1>
            {identity.emulated ? (
              <p className="hero-identity">
                {emulatingFor
                  ? t("overview.presentedFor", { model: t(modelKey(identity.presented)), name: emulatingFor })
                  : t("identity.presentedAs", { model: t(modelKey(identity.presented)) })}
              </p>
            ) : null}
          </div>

          <div className={cx("hero-battery", `battery-text-${tone}`)}>
            <BatteryGlyph battery={battery} size="lg" />
            <div className="hero-battery-figure">
              <span className="hero-percent tabular">
                {battery && !battery.error ? battery.percent : "—"}
                {battery && !battery.error ? <span className="hero-percent-unit">%</span> : null}
              </span>
              <span className="hero-battery-word">{batteryWord}</span>
            </div>
          </div>

          <ul className="chip-row" aria-label={t("chips.label")}>
            <li className="chip" title={status?.rssi !== null && status?.rssi !== undefined ? `${status.rssi} dBm` : undefined}>
              <SignalBars quality={quality} size={14} />
              <span>{quality ? t(`signal.${quality.level}`) : t("signal.unknown")}</span>
            </li>
            {chips.map(({ key, icon: Icon, label, active }) => (
              <li key={key} className={cx("chip", active && "chip-active")}>
                <Icon size={14} aria-hidden="true" />
                <span>{label}</span>
              </li>
            ))}
          </ul>
        </div>
      </section>

      {profiles === false ? (
        <Notice
          tone="info"
          title={t("overview.oldFirmwareTitle")}
          actions={device.shell === "desktop" && (
            <Button size="sm" onClick={() => navigate("firmware")}>{t("updates.firmware.title")}</Button>
          )}
        >
          {t("overview.oldFirmwareBody")}
        </Notice>
      ) : null}
      <PendingReconnectNotice />

      <div className="overview-grid">
        <InfoCard title={t("overview.connection")}>
          <InfoRow label={t("signal.label")}>
            <span className="info-inline">
              <SignalBars quality={quality} size={14} />
              {quality ? t(`signal.${quality.level}`) : t("signal.unknown")}
              {status?.rssi !== null && status?.rssi !== undefined ? (
                <span className="info-secondary tabular">{status.rssi} dBm</span>
              ) : null}
            </span>
          </InfoRow>
          <InfoRow label={t("overview.firmware")}>
            <span className="selectable mono">{device.firmwareVersion || t("common.unknown")}</span>
          </InfoRow>
          <InfoRow label={t("overview.profileSupport")}>
            {profiles === null ? t("common.unknown") : profiles ? t("overview.profileSupported") : t("overview.profileUnsupported")}
          </InfoRow>
        </InfoCard>

        <InfoCard title={t("overview.identity")}>
          <InfoRow label={t("overview.realModel")}>{t(modelKey(identity.real))}</InfoRow>
          <InfoRow label={t("overview.presentedModel")}>
            <span className="info-inline">
              {t(modelKey(identity.presented))}
              {identity.emulated ? <span className="mini-badge">{t("identity.emulatedShort")}</span> : null}
            </span>
          </InfoRow>
          <InfoRow label={t("overview.gameProfile")}>
            {state ? (
              <ActiveProfile state={state} onOpen={openProfile} />
            ) : profileActive ? (
              t("overview.gameProfileActive")
            ) : profiles === false ? (
              t("overview.gameProfileUnsupported")
            ) : (
              t("overview.gameProfileNone")
            )}
          </InfoRow>
        </InfoCard>
      </div>

      <section className="quick-actions" aria-label={t("overview.quickActions")}>
        <QuickAction
          icon={RotateCw}
          title={t("usb.reconnect")}
          description={t("usb.reconnectDescription")}
          action={
            <Button
              onClick={() => void device.reconnectUsb()}
              loading={device.busy === "reconnecting"}
              disabled={device.phase !== "ready" || (device.busy !== null && device.busy !== "reconnecting")}
            >
              {t("usb.reconnect")}
            </Button>
          }
        />
        <QuickAction
          icon={Layers}
          title={t("overview.profilesTitle")}
          description={t("overview.profilesDescription")}
          action={
            <Button variant="subtle" icon={ArrowRight} onClick={() => navigate("profiles")}>
              {t("common.open")}
            </Button>
          }
        />
      </section>
    </div>
  );
}

/** The identity profile first (it changes what the PC sees), else the mapping profile. */
function ActiveProfile({ state, onOpen }: { state: ProfileEngineState; onOpen: (id: string) => void }) {
  const { t } = useTranslation();
  if (state.firmware === "unsupported") {
    return <>{t("overview.gameProfileUnsupported")}</>;
  }
  if (!state.enabled || state.paused) {
    return <>{t(state.paused ? "overview.gameProfilePaused" : "overview.gameProfileNone")}</>;
  }
  const id = state.identityProfileId ?? state.mappingProfileId;
  if (!id) {
    return <>{t("overview.gameProfileNone")}</>;
  }
  const name = (state.identityProfileId ? state.identityProfileName : state.mappingProfileName) ?? id;
  const label = state.identityProfileId
    ? state.identityLingering
      ? t("overview.gameProfileLingering", { name })
      : name
    : t("overview.gameProfileButtons", { name });
  return (
    <button type="button" className="link-button" onClick={() => onOpen(id)}>
      {label}
    </button>
  );
}

function InfoCard({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="card info-card">
      <h2 className="info-card-title">{title}</h2>
      <dl className="info-list">{children}</dl>
    </section>
  );
}

function InfoRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="info-row">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function QuickAction({
  icon: Icon,
  title,
  description,
  action,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  action: ReactNode;
}) {
  return (
    <div className="card quick-action">
      <span className="quick-action-icon" aria-hidden="true">
        <Icon size={18} />
      </span>
      <div className="quick-action-text">
        <strong>{title}</strong>
        <span>{description}</span>
      </div>
      {action}
    </div>
  );
}
