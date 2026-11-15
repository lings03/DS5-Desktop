import type { ReactNode } from "react";
import {
  Battery,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  BatteryWarning,
  Power,
  Usb,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import type { AudioActivityState } from "../protocol/ds5BridgeHid";
import type { DongleBatteryStatus, DongleStatus } from "../protocol/status";

interface DeviceStripProps {
  children?: ReactNode;
  authorizedDevices: HIDDevice[];
  client: unknown | null;
  deviceLabel: string;
  firmwareVersion: string | null;
  signalStrengthRssi: number | null;
  audioActivity: AudioActivityState | null;
  dongleStatus?: DongleStatus | null;
  isBusy: boolean;
  supported: boolean;
  desktop?: boolean;
  onConnect: () => void;
  onConnectAuthorized: (device: HIDDevice) => void;
}

export function DeviceStrip({
  children,
  authorizedDevices,
  client,
  deviceLabel,
  firmwareVersion,
  signalStrengthRssi,
  audioActivity,
  dongleStatus = null,
  isBusy,
  supported,
  desktop = false,
  onConnect,
  onConnectAuthorized,
}: DeviceStripProps) {
  const { t } = useTranslation();
  const connected = Boolean(client);

  return (
    <Card className="device-strip-card">
      <CardContent className="device-strip">
        <div className="device-main">
          <div className="device-icon">
            <Usb size={22} />
          </div>
          <div>
            <div className="label">{t("device.label")}</div>
            <strong>{deviceLabel}</strong>
            {connected && (
              <div className="device-metadata">
                <span className="device-metadata-item">
                  <span>{t("device.firmwareVersion")}</span>
                  <code>{firmwareVersion || t("device.firmwareUnknown")}</code>
                </span>
                <span className="device-metadata-item" title={t("device.signalStrengthTitle")}>
                  <span>{t("device.signalStrength")}</span>
                  <code>{formatSignalStrength(signalStrengthRssi, t)}</code>
                </span>
                {dongleStatus?.battery && <BatteryItem battery={dongleStatus.battery} />}
                {dongleStatus?.link && (
                  <span className="device-metadata-item" title={t("device.controllerTitle")}>
                    <span>{t("device.controller")}</span>
                    <code>{t(dongleStatus.link.realEdge ? "device.modelDualSenseEdge" : "device.modelDualSense")}</code>
                    {dongleStatus.link.emulated && (
                      <span className="device-presented-as">
                        {t("device.presentedAs", {
                          model: t(
                            dongleStatus.link.presentedEdge ? "device.modelDualSenseEdge" : "device.modelDualSense",
                          ),
                        })}
                      </span>
                    )}
                  </span>
                )}
                {audioActivity && (
                  <span className="device-metadata-item device-audio-activity">
                    <span>{t("device.audioSpeaker")}</span>
                    <code>{audioActivity.speakerActive ? t("device.audioActive") : t("device.audioInactive")}</code>
                    <span>{t("device.audioMicrophone")}</span>
                    <code>{audioActivity.micActive ? t("device.audioActive") : t("device.audioInactive")}</code>
                  </span>
                )}
              </div>
            )}
          </div>
        </div>
        {children}
        {/* The desktop app connects on its own, so there is nothing to pick. */}
        {!desktop && <div className="device-actions">
          {authorizedDevices.length > 0 && !connected && (
            <Button
              type="button"
              variant="outline"
              onClick={() => onConnectAuthorized(authorizedDevices[0])}
              disabled={isBusy}
              title={t("device.openTitle")}
            >
              <Power size={17} />
              {t("device.open")}
            </Button>
          )}
          <Button
            type="button"
            onClick={onConnect}
            disabled={!supported || isBusy}
            title={t("device.connectTitle")}
          >
            <Usb size={17} />
            {t("device.connect")}
          </Button>
        </div>}
      </CardContent>
    </Card>
  );
}

function BatteryItem({ battery }: { battery: DongleBatteryStatus }) {
  const { t } = useTranslation();
  const Icon = battery.error
    ? BatteryWarning
    : battery.charging
      ? BatteryCharging
      : battery.full || battery.percent >= 80
        ? BatteryFull
        : battery.percent <= 20
          ? BatteryLow
          : battery.percent <= 50
            ? BatteryMedium
            : Battery;
  const state = battery.error
    ? t("device.batteryError")
    : battery.full
      ? t("device.batteryFull")
      : battery.charging
        ? t("device.batteryCharging")
        : null;
  const low = !battery.charging && !battery.full && battery.percent <= 20;

  return (
    <span
      className={`device-metadata-item device-battery${low ? " low" : ""}${battery.charging ? " charging" : ""}`}
      title={state ?? t("device.battery")}
    >
      <span>{t("device.battery")}</span>
      <Icon size={15} aria-hidden="true" />
      <code>{battery.error ? "--" : `${battery.percent}%`}</code>
      {state && <span className="device-battery-state">{state}</span>}
    </span>
  );
}

function formatSignalStrength(
  signalStrengthRssi: number | null,
  t: (key: string) => string,
): string {
  return signalStrengthRssi === null ? t("device.signalStrengthUnknown") : `${signalStrengthRssi} dBm`;
}
