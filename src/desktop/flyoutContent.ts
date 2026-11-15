import { BatteryCharging, BatteryFull, BatteryLow, BatteryWarning, Gamepad2, Layers, PauseCircle, Unplug } from "lucide-react";
import type { FlyoutPayload } from "./api";

export interface FlyoutContent {
  icon: typeof Gamepad2;
  tone: "neutral" | "warning" | "critical" | "good";
  title: string;
  detail: string | null;
}

export function describeFlyout(
  payload: FlyoutPayload,
  t: (key: string, values?: Record<string, unknown>) => string,
): FlyoutContent {
  const modelName = (model: FlyoutPayload["model"]) =>
    model === "dualsense-edge"
      ? t("device.modelDualSenseEdge")
      : model === "dualsense"
        ? t("device.modelDualSense")
        : t("flyout.controller");
  const percent = payload.batteryPercent;

  switch (payload.kind) {
    case "connected": {
      const details = [
        percent === null ? null : t(payload.charging ? "flyout.batteryCharging" : "flyout.batteryLevel", { percent }),
        payload.presentedModel ? t("flyout.presentedAs", { model: modelName(payload.presentedModel) }) : null,
      ].filter(Boolean);
      return {
        icon: Gamepad2,
        tone: "neutral",
        title: t("flyout.connectedTitle", { model: modelName(payload.model) }),
        detail: details.join(" · ") || null,
      };
    }
    case "disconnected":
      return {
        icon: Unplug,
        tone: "neutral",
        title: t("flyout.disconnectedTitle"),
        detail: t("flyout.disconnectedDetail"),
      };
    case "batteryLow":
      return {
        icon: BatteryLow,
        tone: "warning",
        title: t("flyout.batteryLowTitle"),
        detail: percent === null ? null : t("flyout.batteryRemaining", { percent }),
      };
    case "batteryCritical":
      return {
        icon: BatteryWarning,
        tone: "critical",
        title: t("flyout.batteryCriticalTitle"),
        detail: percent === null ? null : t("flyout.batteryRemaining", { percent }),
      };
    case "chargeComplete":
      return {
        icon: payload.charging ? BatteryCharging : BatteryFull,
        tone: "good",
        title: t("flyout.chargeCompleteTitle"),
        detail: t("flyout.chargeCompleteDetail"),
      };
    case "profileActivated": {
      const name = payload.profileName ?? t("flyout.controller");
      return {
        icon: Layers,
        tone: "neutral",
        title: t("flyout.profileActivatedTitle", { name }),
        detail: payload.emulatedModel
          ? t("flyout.profileEmulating", { model: modelName(payload.emulatedModel) })
          : t("flyout.profileMapping"),
      };
    }
    case "profileDeactivated": {
      const name = payload.profileName ?? t("flyout.controller");
      return {
        icon: Layers,
        tone: "neutral",
        title: t("flyout.profileDeactivatedTitle", { name }),
        detail: payload.model
          ? t("flyout.profileDeactivatedDetail", { model: modelName(payload.model) })
          : t("flyout.profileDeactivatedDetailUnknown"),
      };
    }
    case "profileSwitchingSuspended":
      return {
        icon: PauseCircle,
        tone: "warning",
        title: t("flyout.profileSuspendedTitle"),
        detail: t("flyout.profileSuspendedDetail"),
      };
  }
}
