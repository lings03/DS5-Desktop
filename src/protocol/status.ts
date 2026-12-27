/**
 * Extended dongle status (feature report 0xF9, status version >= 1), see
 * DS5Dongle/docs/runtime-profile.md. The desktop backend sends the same shape
 * in its `ds5://status` event, so the UI does not care where it came from.
 */
export interface DongleStatus {
  /** 0 on firmware without the extension (the data then came from an input report). */
  statusVersion: number;
  source: "extended" | "legacyInput";
  rssi: number | null;
  audio: { micActive: boolean; speakerActive: boolean } | null;
  link: DongleLinkStatus | null;
  battery: DongleBatteryStatus | null;
  plug: DonglePlugStatus | null;
  runtime: DongleRuntimeStatus | null;
  /** From the desktop worker's tagged 0xF9 extension. No link keys leave the dongle. */
  pairings?: DonglePairings | null;
}

export interface DonglePairings {
  capacity: number;
  active: number[] | null;
  /** Factory finish of the active controller only. Never a serial number. */
  colorCode?: string | null;
  saved: number[][];
  busy: boolean;
}

export interface DongleLinkStatus {
  controllerConnected: boolean;
  /** The physical controller is a DualSense Edge. */
  realEdge: boolean;
  /** The PC currently sees a DualSense Edge. */
  presentedEdge: boolean;
  /** The presented model differs from the physical one. */
  emulated: boolean;
}

export interface DongleBatteryStatus {
  /** 0-10, in steps of 10 %. */
  level: number;
  percent: number;
  powerState: number;
  charging: boolean;
  full: boolean;
  error: boolean;
}

export interface DonglePlugStatus {
  headphones: boolean;
  mic: boolean;
  usbPower: boolean;
  dock: boolean;
}

export interface DongleRuntimeStatus {
  mode: number;
  parts: number;
  leaseSeconds: number;
  generation: number;
}

export const STATUS_REPORT_ID = 0xf9;
const EXTENDED_STATUS_SIZE = 12;

const POWER_DISCHARGING = 0x00;
const POWER_CHARGING = 0x01;
const POWER_FULL = 0x02;

function extendedPayload(source: ArrayBuffer | DataView | Uint8Array): Uint8Array | null {
  const bytes = toUint8Array(source);
  // A bare payload can also start with 0xF9 (RSSI -7). Its third byte
  // is the status version, while a prefixed report has audio flags there.
  const hasReportId = bytes.length >= 3 && bytes[0] === STATUS_REPORT_ID && (bytes[2] === 0 || (bytes[2] & 0x80) !== 0);
  const payload = hasReportId ? bytes.subarray(1) : bytes;
  return payload.length >= EXTENDED_STATUS_SIZE && payload[2] >= 1 ? payload : null;
}

/** Byte 11 is zero on firmware without save acknowledgement. */
export function flashSaveFailed(source: ArrayBuffer | DataView | Uint8Array): boolean {
  return extendedPayload(source)?.[11] === 2;
}

/** Returns null for firmware that only sends the original two bytes. */
export function decodeDongleStatus(source: ArrayBuffer | DataView | Uint8Array): DongleStatus | null {
  const payload = extendedPayload(source);
  if (!payload) {
    return null;
  }

  const rssi = payload[0] > 0x7f ? payload[0] - 0x100 : payload[0];
  const audioFlags = payload[1];
  const link = payload[3];
  const connected = (link & 0x01) !== 0;
  const plug = payload[6];

  return {
    statusVersion: payload[2],
    source: "extended",
    rssi: connected && rssi <= 0 ? rssi : null,
    audio:
      (audioFlags & 0x80) !== 0
        ? { micActive: (audioFlags & 0x01) !== 0, speakerActive: (audioFlags & 0x02) !== 0 }
        : null,
    link: {
      controllerConnected: connected,
      realEdge: (link & 0x02) !== 0,
      presentedEdge: (link & 0x04) !== 0,
      emulated: (link & 0x08) !== 0,
    },
    battery: connected ? decodeBattery(payload[4], payload[5]) : null,
    plug: connected
      ? {
          headphones: (plug & 0x01) !== 0,
          mic: (plug & 0x02) !== 0,
          usbPower: (plug & 0x10) !== 0,
          dock: (plug & 0x40) !== 0,
        }
      : null,
    runtime: {
      mode: payload[7],
      parts: payload[8],
      leaseSeconds: payload[9],
      generation: payload[10],
    },
  };
}

export function decodeBattery(level: number, powerState: number): DongleBatteryStatus {
  const clamped = Math.min(10, level & 0x0f);
  const full = powerState === POWER_FULL;
  return {
    level: clamped,
    percent: full ? 100 : clamped * 10,
    powerState,
    charging: powerState === POWER_CHARGING,
    full,
    error: powerState !== POWER_DISCHARGING && powerState !== POWER_CHARGING && !full,
  };
}

function toUint8Array(source: ArrayBuffer | DataView | Uint8Array): Uint8Array {
  if (source instanceof Uint8Array) {
    return source;
  }

  if (source instanceof DataView) {
    return new Uint8Array(source.buffer, source.byteOffset, source.byteLength);
  }

  return new Uint8Array(source);
}
