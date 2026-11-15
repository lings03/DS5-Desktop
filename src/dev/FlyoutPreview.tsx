import { useEffect } from "react";
import type { FlyoutPayload } from "@/desktop/api";
import { FlyoutCard } from "@/desktop/Flyout";
import { useTheme } from "@/hooks/useTheme";

const SAMPLES: FlyoutPayload[] = [
  { kind: "connected", model: "dualsense-edge", presentedModel: "dualsense", batteryPercent: 70, charging: true },
  { kind: "connected", model: "dualsense", presentedModel: null, batteryPercent: 80, charging: false },
  { kind: "disconnected", model: null, presentedModel: null, batteryPercent: null, charging: false },
  { kind: "batteryLow", model: "dualsense", presentedModel: null, batteryPercent: 20, charging: false },
  { kind: "batteryCritical", model: "dualsense", presentedModel: null, batteryPercent: 10, charging: false },
  { kind: "chargeComplete", model: "dualsense-edge", presentedModel: null, batteryPercent: 100, charging: false },
  {
    kind: "profileActivated",
    model: "dualsense-edge",
    presentedModel: "dualsense",
    batteryPercent: 60,
    charging: false,
    profileName: "Elden Ring",
    emulatedModel: "dualsense",
  },
  {
    kind: "profileActivated",
    model: "dualsense",
    presentedModel: null,
    batteryPercent: 60,
    charging: false,
    profileName: "Adobe Photoshop 2025 with a long profile name",
    emulatedModel: null,
  },
  {
    kind: "profileDeactivated",
    model: "dualsense-edge",
    presentedModel: null,
    batteryPercent: 55,
    charging: false,
    profileName: "Elden Ring",
    emulatedModel: "dualsense",
  },
  {
    kind: "profileSwitchingSuspended",
    model: "dualsense-edge",
    presentedModel: null,
    batteryPercent: 55,
    charging: false,
    profileName: null,
    emulatedModel: null,
  },
];

/** Dev only (`?flyout-preview`): every flyout kind at the window's 380 px width. */
export function FlyoutPreview() {
  useTheme();
  useEffect(() => {
    document.documentElement.classList.add("flyout-root");
    document.body.style.overflow = "auto";
  }, []);
  return (
    <div style={{ display: "grid", gap: 8, width: 380, padding: 16 }}>
      {SAMPLES.map((payload, index) => (
        <div key={index} className="flyout-frame" style={{ background: "var(--bg-app)" }}>
          <FlyoutCard payload={payload} visible onClick={() => undefined} onClose={() => undefined} />
        </div>
      ))}
    </div>
  );
}
