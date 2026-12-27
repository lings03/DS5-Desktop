import { Layers, Usb } from "lucide-react";
import { useTranslation } from "react-i18next";
import { BatteryBar, batteryTone } from "@/components/BatteryMeter";
import { useDevice } from "@/device/DeviceContext";
import { modelKey } from "@/device/identity";
import { useProfiles } from "@/profiles/ProfilesContext";
import { Button } from "@/ui/Button";
import { Spinner } from "@/ui/Spinner";
import { cx } from "@/ui/cx";

/** The controller at a glance, pinned to the bottom of the sidebar. */
export function SidebarStatus({ onOpen }: { onOpen: () => void }) {
  const { t } = useTranslation();
  const device = useDevice();
  const { phase, identity, status } = device;
  const { state } = useProfiles();
  const active =
    state && state.enabled && !state.paused && state.firmware !== "unsupported"
      ? (state.identityProfileName ?? state.mappingProfileName)
      : null;

  if (phase === "unsupported") {
    return (
      <div className="status-card is-quiet">
        <span className="status-card-title">{t("status.unsupportedTitle")}</span>
        <span className="status-card-sub">{t("status.unsupportedShort")}</span>
      </div>
    );
  }

  if (phase === "idle" && device.shell === "web") {
    return (
      <div className="status-card is-quiet">
        <span className="status-card-title">{t("status.notConnected")}</span>
        <Button size="sm" variant="primary" icon={Usb} onClick={() => void device.connect()}>
          {t("status.connect")}
        </Button>
      </div>
    );
  }

  if (phase === "idle" || (phase === "ready" && status?.link?.controllerConnected === false)) {
    return (
      <button type="button" className="status-card is-quiet is-button" onClick={onOpen}>
        <span className="status-card-title">
          <span className="pulse-dot" aria-hidden="true" />
          {t("status.waiting")}
        </span>
        <span className="status-card-sub">{t("status.waitingHint")}</span>
      </button>
    );
  }

  if (phase === "connecting" || phase === "reconnecting" || !identity) {
    return (
      <div className="status-card is-quiet" role="status">
        <span className="status-card-title">
          <Spinner size={12} />
          {t(phase === "reconnecting" ? "status.reconnecting" : "status.connecting")}
        </span>
      </div>
    );
  }

  const name = device.controllerNames.activeName ?? t(modelKey(identity.real));
  const battery = status?.battery ?? null;
  const tone = batteryTone(battery);
  const percentText = battery && !battery.error ? `${battery.percent}%` : "—";
  const batteryState = battery?.full
    ? t("battery.full")
    : battery?.charging
      ? t("battery.charging")
      : battery?.error
        ? t("battery.error")
        : null;

  return (
    <button
      type="button"
      className="status-card is-button"
      onClick={onOpen}
      aria-label={[
        name,
        battery ? `${t("battery.label")} ${percentText}` : null,
        batteryState,
        active ? t("status.profile", { name: active }) : null,
      ]
        .filter(Boolean)
        .join(", ")}
    >
      <span className="status-card-head">
        <span className="status-card-title" title={name}>{name}</span>
        {identity.emulated ? (
          <span className="mini-badge" title={t("identity.presentedAs", { model: t(modelKey(identity.presented)) })}>
            {t("identity.emulatedShort")}
          </span>
        ) : null}
      </span>
      {battery ? (
        <span className="status-card-battery">
          <BatteryBar battery={battery} />
          <span className={cx("status-card-percent tabular", `battery-text-${tone}`)}>{percentText}</span>
        </span>
      ) : null}
      <span className="status-card-sub">
        {batteryState ?? (battery ? t("battery.onBattery") : t("status.connected"))}
      </span>
      {active ? (
        <span className="status-card-profile" title={t("status.profile", { name: active })}>
          <Layers size={12} aria-hidden="true" />
          <span>{active}</span>
        </span>
      ) : null}
    </button>
  );
}
