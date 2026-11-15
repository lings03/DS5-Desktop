import type { ControllerModel } from "@/protocol/ds5BridgeHid";

export type DpadDirection = "up" | "up-right" | "right" | "down-right" | "down" | "down-left" | "left" | "up-left";

export interface Hotspot {
  source: number;
  /** Centre, in % of the artwork. */
  x: number;
  y: number;
  shape: "round" | "compact" | "wide" | "ps" | "touchpad" | "mute" | "paddle" | "dpad";
  direction?: DpadDirection;
  /** D-pad only: square width in % of the artwork, and the arm strip edge in % of that square. */
  span?: number;
  arm?: number;
}

const DPAD: readonly DpadDirection[] = ["up", "up-right", "right", "down-right", "down", "down-left", "left", "up-left"];

// Sources 0-7 are the eight d-pad directions. Every wedge covers the same
// square centred on the pad and clips itself to the arm or corner it owns, so
// the pad is tiled without gaps or overlap and a click never lands on a neighbour.
function dpad(x: number, y: number, span: number, arm: number): Hotspot[] {
  return DPAD.map((direction, source) => ({ source, x, y, span, arm, direction, shape: "dpad" as const }));
}

const DUALSENSE: readonly Hotspot[] = [
  ...dpad(16, 40.1, 20.8, 35),
  { source: 8, x: 77.4, y: 40.1, shape: "round" },
  { source: 9, x: 83.6, y: 48, shape: "round" },
  { source: 10, x: 89.9, y: 40.1, shape: "round" },
  { source: 11, x: 83.6, y: 32.3, shape: "round" },
  { source: 12, x: 17.7, y: 17.6, shape: "wide" },
  { source: 13, x: 82.4, y: 17.6, shape: "wide" },
  { source: 14, x: 17.7, y: 7.2, shape: "wide" },
  { source: 15, x: 82.4, y: 7.2, shape: "wide" },
  { source: 16, x: 24.2, y: 25.5, shape: "compact" },
  { source: 17, x: 75.8, y: 25.5, shape: "compact" },
  { source: 18, x: 31.5, y: 59.2, shape: "wide" },
  { source: 19, x: 68.3, y: 59.2, shape: "wide" },
  { source: 20, x: 50, y: 58, shape: "ps" },
  { source: 21, x: 50, y: 30, shape: "touchpad" },
  { source: 22, x: 50, y: 66.2, shape: "mute" },
];

const DUALSENSE_EDGE: readonly Hotspot[] = [
  ...dpad(21.9, 40.4, 16.6, 34.3),
  { source: 8, x: 71.5, y: 40.5, shape: "round" },
  { source: 9, x: 78.1, y: 48.9, shape: "round" },
  { source: 10, x: 84.8, y: 40.5, shape: "round" },
  { source: 11, x: 78.1, y: 32, shape: "round" },
  { source: 12, x: 21.8, y: 20.8, shape: "wide" },
  { source: 13, x: 78.3, y: 20.8, shape: "wide" },
  { source: 14, x: 22, y: 10.5, shape: "wide" },
  { source: 15, x: 78.1, y: 10.5, shape: "wide" },
  { source: 16, x: 28.6, y: 27.8, shape: "compact" },
  { source: 17, x: 71, y: 27.8, shape: "compact" },
  { source: 18, x: 35.6, y: 56.1, shape: "wide" },
  { source: 19, x: 64.4, y: 56.1, shape: "wide" },
  { source: 20, x: 50, y: 55.5, shape: "ps" },
  { source: 21, x: 50, y: 32.5, shape: "touchpad" },
  { source: 22, x: 50, y: 62.2, shape: "mute" },
  { source: 23, x: 35.6, y: 70.6, shape: "wide" },
  { source: 24, x: 64.4, y: 70.6, shape: "wide" },
  { source: 25, x: 32.5, y: 89, shape: "paddle" },
  { source: 26, x: 67.5, y: 89, shape: "paddle" },
];

export function hotspotsFor(model: ControllerModel): readonly Hotspot[] {
  return model === "dualsense-edge" ? DUALSENSE_EDGE : DUALSENSE;
}
