import { Zap } from "lucide-react";
import type { DongleBatteryStatus } from "@/protocol/status";
import { cx } from "@/ui/cx";

export type BatteryTone = "normal" | "low" | "critical" | "charging" | "full" | "unknown";

export function batteryTone(battery: DongleBatteryStatus | null): BatteryTone {
  if (!battery || battery.error) {
    return "unknown";
  }
  if (battery.full) {
    return "full";
  }
  if (battery.charging) {
    return "charging";
  }
  if (battery.percent <= 10) {
    return "critical";
  }
  if (battery.percent <= 20) {
    return "low";
  }
  return "normal";
}

/** A horizontal battery glyph; the fill follows the level. */
export function BatteryGlyph({ battery, size = "md" }: { battery: DongleBatteryStatus | null; size?: "sm" | "md" | "lg" }) {
  const tone = batteryTone(battery);
  const percent = battery && !battery.error ? Math.max(4, Math.min(100, battery.percent)) : 0;
  return (
    <span className={cx("battery-glyph", `battery-glyph-${size}`, `battery-${tone}`)} aria-hidden="true">
      <span className="battery-glyph-body">
        <span className="battery-glyph-fill" style={{ width: `${percent}%` }} />
        {battery?.charging ? <Zap className="battery-glyph-bolt" size={size === "lg" ? 14 : 10} /> : null}
      </span>
      <span className="battery-glyph-cap" />
    </span>
  );
}

/** A thin level bar for compact places (sidebar, flyout). */
export function BatteryBar({ battery }: { battery: DongleBatteryStatus | null }) {
  const tone = batteryTone(battery);
  const percent = battery && !battery.error ? battery.percent : 0;
  return (
    <span className={cx("battery-bar", `battery-${tone}`)} aria-hidden="true">
      <span className="battery-bar-fill" style={{ width: `${percent}%` }} />
    </span>
  );
}
