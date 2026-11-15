export type SignalLevel = "excellent" | "good" | "fair" | "weak";

export interface SignalQuality {
  level: SignalLevel;
  /** 1-4 bars. */
  bars: number;
}

/**
 * Bluetooth RSSI in dBm to something a person can read. The bands follow the
 * usual Bluetooth Classic ranges: a controller across the room sits around
 * -60 dBm, the link starts to stutter below about -80 dBm.
 */
export function signalQuality(rssi: number | null): SignalQuality | null {
  if (rssi === null || !Number.isFinite(rssi) || rssi > 0) {
    return null;
  }
  if (rssi >= -60) {
    return { level: "excellent", bars: 4 };
  }
  if (rssi >= -70) {
    return { level: "good", bars: 3 };
  }
  if (rssi >= -80) {
    return { level: "fair", bars: 2 };
  }
  return { level: "weak", bars: 1 };
}
