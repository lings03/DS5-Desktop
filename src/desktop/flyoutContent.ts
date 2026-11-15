import { BatteryCharging, BatteryFull, BatteryLow, BatteryWarning, Gamepad2, Unplug } from "lucide-react";
import type { FlyoutPayload } from "./api";

export interface FlyoutContent {
  icon: typeof Gamepad2;
  tone: "neutral" | "warning" | "critical" | "good";
  title: string;
  detail: string | null;
}

export function describeFlyout(payload: FlyoutPayload, t: (key: string, values?: Record<string, unknown>) => string): FlyoutContent {
  const modelName = (model: FlyoutPayload["model"]) =>
    model === "dualsense-edge"
      ? t("device.modelDualSenseEdge")
      : model === "dualsense"
        ? t("device.modelDualSense")
        : t("desktop.flyout.controller");
  const percent = payload.batteryPercent;

  switch (payload.kind) {
    case "connected": {
      const details = [
        percent === null
          ? null
          : t(payload.charging ? "desktop.flyout.batteryCharging" : "desktop.flyout.batteryLevel", { percent }),
        payload.presentedModel
          ? t("desktop.flyout.presentedAs", { model: modelName(payload.presentedModel) })
          : null,
      ].filter(Boolean);
      return {
        icon: Gamepad2,
        tone: "neutral",
        title: t("desktop.flyout.connectedTitle", { model: modelName(payload.model) }),
        detail: details.join(" · ") || null,
      };
    }
    case "disconnected":
      return {
        icon: Unplug,
        tone: "neutral",
        title: t("desktop.flyout.disconnectedTitle"),
        detail: t("desktop.flyout.disconnectedDetail"),
      };
    case "batteryLow":
      return {
        icon: BatteryLow,
        tone: "warning",
        title: t("desktop.flyout.batteryLowTitle"),
        detail: percent === null ? null : t("desktop.flyout.batteryRemaining", { percent }),
      };
    case "batteryCritical":
      return {
        icon: BatteryWarning,
        tone: "critical",
        title: t("desktop.flyout.batteryCriticalTitle"),
        detail: percent === null ? null : t("desktop.flyout.batteryRemaining", { percent }),
      };
    case "chargeComplete":
      return {
        icon: payload.charging ? BatteryCharging : BatteryFull,
        tone: "good",
        title: t("desktop.flyout.chargeCompleteTitle"),
        detail: t("desktop.flyout.chargeCompleteDetail"),
      };
  }
}
