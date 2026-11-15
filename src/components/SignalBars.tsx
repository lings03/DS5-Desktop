import type { SignalQuality } from "@/device/signal";
import { cx } from "@/ui/cx";

/** Four ascending bars, like the Windows network icon. */
export function SignalBars({ quality, size = 16 }: { quality: SignalQuality | null; size?: number }) {
  const bars = quality?.bars ?? 0;
  return (
    <span
      className={cx("signal-bars", quality ? `signal-${quality.level}` : "signal-unknown")}
      style={{ width: size, height: size }}
      aria-hidden="true"
    >
      {[1, 2, 3, 4].map((bar) => (
        <span key={bar} className={cx("signal-bar", bar <= bars && "is-on")} style={{ height: `${bar * 25}%` }} />
      ))}
    </span>
  );
}
