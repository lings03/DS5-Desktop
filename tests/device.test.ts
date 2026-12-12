import { describe, expect, test } from "bun:test";
import { resolveIdentity, supportsRuntimeProfiles } from "../src/device/identity";
import { signalQuality } from "../src/device/signal";
import { USB_RECONNECT_FIELDS, needsUsbReconnect, pendingUsbFields } from "../src/device/usbReconnect";
import { DEFAULT_CONFIG } from "../src/protocol/config";
import { DUALSENSE_EDGE_PRODUCT_ID, DUALSENSE_PRODUCT_ID } from "../src/protocol/ds5BridgeHid";
import { decodeDongleStatus, type DongleStatus } from "../src/protocol/status";

function extended(link: number): DongleStatus {
  const report = new Uint8Array(63);
  report.set([0xc4, 0x80, 1, link, 6, 0, 0, 0xff, 0, 0, 0, 0]);
  return decodeDongleStatus(report)!;
}

describe("controller identity", () => {
  test("an Edge presented as a DualSense is emulated", () => {
    const identity = resolveIdentity(DUALSENSE_PRODUCT_ID, extended(0x01 | 0x02 | 0x08));
    expect(identity).toEqual({ real: "dualsense-edge", presented: "dualsense", emulated: true, confirmed: true });
  });

  test("without extended status the product id is the best guess", () => {
    expect(resolveIdentity(DUALSENSE_EDGE_PRODUCT_ID, null)).toEqual({
      real: "dualsense-edge",
      presented: "dualsense-edge",
      emulated: false,
      confirmed: false,
    });
    expect(resolveIdentity(null, null)).toBeNull();
    expect(resolveIdentity(DUALSENSE_PRODUCT_ID, extended(0))).toBeNull();
  });

  test("runtime profiles need the extended status", () => {
    expect(supportsRuntimeProfiles(extended(1))).toBe(true);
    expect(supportsRuntimeProfiles({ ...extended(1), statusVersion: 0, source: "legacyInput" })).toBe(false);
    expect(supportsRuntimeProfiles(null)).toBeNull();
  });
});

describe("signal quality", () => {
  test("maps RSSI to bars and a word", () => {
    expect(signalQuality(-50)).toEqual({ level: "excellent", bars: 4 });
    expect(signalQuality(-65)).toEqual({ level: "good", bars: 3 });
    expect(signalQuality(-75)).toEqual({ level: "fair", bars: 2 });
    expect(signalQuality(-90)).toEqual({ level: "weak", bars: 1 });
    expect(signalQuality(null)).toBeNull();
    expect(signalQuality(5)).toBeNull();
  });
});

describe("USB reconnect fields", () => {
  test("covers every setting read while building the USB descriptors", () => {
    expect([...USB_RECONNECT_FIELDS].sort()).toEqual(
      ["controllerMode", "enableKeyboard", "enableUsbSn", "enableWake", "pollingRateMode", "touchpadMouse"].sort(),
    );
    expect(needsUsbReconnect("hapticsGain")).toBe(false);
    // The sleep command goes out over a temporary device, not the enumerated one.
    expect(needsUsbReconnect("sleepOnDock")).toBe(false);
  });

  test("lists stored values the dongle has not enumerated with", () => {
    const stored = { ...DEFAULT_CONFIG, pollingRateMode: 2 as const, hapticsGain: 1.5, enableWake: true };
    expect(pendingUsbFields(DEFAULT_CONFIG, stored)).toEqual(["pollingRateMode", "enableWake"]);
    expect(pendingUsbFields(null, stored)).toEqual([]);
  });

  test("the touchpad mouse needs a reconnect only when it is turned on or off", () => {
    const shared = { ...DEFAULT_CONFIG, touchpadMouse: 1 as const };
    expect(pendingUsbFields(DEFAULT_CONFIG, shared)).toEqual(["touchpadMouse"]);
    expect(pendingUsbFields(shared, { ...shared, touchpadMouse: 2 as const })).toEqual([]);
  });
});
