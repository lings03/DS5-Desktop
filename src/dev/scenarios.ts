import { DUALSENSE_EDGE_PRODUCT_ID, DUALSENSE_PRODUCT_ID } from "@/protocol/ds5BridgeHid";
import { decodeBattery, type DongleStatus } from "@/protocol/status";

export interface Scenario {
  id: string;
  label: string;
  connected: boolean;
  /** The USB product id: the identity the PC sees. */
  productId: number;
  firmware: string;
  /** Firmware without sleep_on_dock: SET copies 24 bytes, GET returns 0 in byte 24. */
  legacyConfig: boolean;
  status: DongleStatus | null;
}

interface StatusInput {
  rssi?: number;
  edge?: boolean;
  presentedEdge?: boolean;
  level?: number;
  power?: number;
  dock?: boolean;
  usbPower?: boolean;
  headphones?: boolean;
  mic?: boolean;
  speaker?: boolean;
  profile?: boolean;
}

function extended(input: StatusInput): DongleStatus {
  const edge = input.edge ?? false;
  const presentedEdge = input.presentedEdge ?? edge;
  return {
    statusVersion: 1,
    source: "extended",
    rssi: input.rssi ?? -58,
    audio: { micActive: input.mic ?? false, speakerActive: input.speaker ?? false },
    link: { controllerConnected: true, realEdge: edge, presentedEdge, emulated: edge !== presentedEdge },
    battery: decodeBattery(input.level ?? 8, input.power ?? 0),
    plug: {
      headphones: input.headphones ?? false,
      mic: input.headphones ?? false,
      usbPower: input.usbPower ?? input.dock ?? false,
      dock: input.dock ?? false,
    },
    runtime: input.profile
      ? { mode: presentedEdge ? 1 : 0, parts: 1, leaseSeconds: 27, generation: 3 }
      : { mode: 0xff, parts: 0, leaseSeconds: 0, generation: 0 },
  };
}

const base = { connected: true, firmware: typeof __SUPPORTED_FIRMWARE__ === "string" ? __SUPPORTED_FIRMWARE__ : "dev", legacyConfig: false };

export const SCENARIOS: readonly Scenario[] = [
  { ...base, id: "ds-80", label: "DualSense · 80 %", productId: DUALSENSE_PRODUCT_ID, status: extended({ level: 8 }) },
  {
    ...base,
    id: "edge-charging",
    label: "Edge · 40 % charging, headset",
    productId: DUALSENSE_EDGE_PRODUCT_ID,
    status: extended({ edge: true, level: 4, power: 1, usbPower: true, rssi: -66, headphones: true, mic: true, speaker: true }),
  },
  {
    ...base,
    id: "edge-emulated",
    label: "Edge shown as DualSense (profile)",
    productId: DUALSENSE_PRODUCT_ID,
    status: extended({ edge: true, presentedEdge: false, level: 6, rssi: -71, profile: true }),
  },
  {
    ...base,
    id: "ds-low",
    label: "DualSense · 10 %, weak signal",
    productId: DUALSENSE_PRODUCT_ID,
    status: extended({ level: 1, rssi: -84 }),
  },
  {
    ...base,
    id: "ds-full-dock",
    label: "DualSense · full, docked",
    productId: DUALSENSE_PRODUCT_ID,
    status: extended({ level: 10, power: 2, dock: true, rssi: -52 }),
  },
  {
    ...base,
    id: "legacy",
    label: "Old firmware (no extended status)",
    productId: DUALSENSE_PRODUCT_ID,
    firmware: "v0.7.4",
    legacyConfig: true,
    status: {
      statusVersion: 0,
      source: "legacyInput",
      rssi: -63,
      audio: { micActive: false, speakerActive: false },
      link: null,
      battery: decodeBattery(5, 0),
      plug: { headphones: false, mic: false, usbPower: false, dock: false },
      runtime: null,
    },
  },
  { ...base, id: "disconnected", label: "Disconnected", connected: false, productId: DUALSENSE_PRODUCT_ID, status: null },
];

export function findScenario(id: string | null): Scenario {
  return SCENARIOS.find((scenario) => scenario.id === id) ?? SCENARIOS[0];
}

/** The 0xF9 bytes for a status (web shell polls the report itself). */
export function encodeStatusReport(status: DongleStatus | null): Uint8Array {
  const bytes = new Uint8Array(63);
  if (!status) {
    return bytes;
  }
  bytes[0] = (status.rssi ?? 0) & 0xff;
  bytes[1] = status.audio ? 0x80 | (status.audio.micActive ? 1 : 0) | (status.audio.speakerActive ? 2 : 0) : 0;
  if (status.source !== "extended" || !status.link) {
    return bytes;
  }
  const link = status.link;
  bytes[2] = status.statusVersion;
  bytes[3] = 1 | (link.realEdge ? 2 : 0) | (link.presentedEdge ? 4 : 0) | (link.emulated ? 8 : 0);
  bytes[4] = status.battery?.level ?? 0;
  bytes[5] = status.battery?.powerState ?? 0;
  const plug = status.plug;
  bytes[6] = plug ? (plug.headphones ? 1 : 0) | (plug.mic ? 2 : 0) | (plug.usbPower ? 0x10 : 0) | (plug.dock ? 0x40 : 0) : 0;
  bytes[7] = status.runtime?.mode ?? 0xff;
  bytes[8] = status.runtime?.parts ?? 0;
  bytes[9] = status.runtime?.leaseSeconds ?? 0;
  bytes[10] = status.runtime?.generation ?? 0;
  return bytes;
}
