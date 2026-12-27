import { describe, expect, test } from "bun:test";
import {
  CONFIG_BODY_MIN_SIZE,
  CONFIG_BODY_SIZE,
  CONFIG_BODY_VERSION,
  DEFAULT_CONFIG,
  SINGLE_PACKET_BUFFER_THRESHOLD,
  configsEqual,
  decodeConfigBody,
  encodeConfigBody,
  normalizeConfig,
  shouldSuggestSinglePacket,
  validateConfig,
  type ConfigBody,
} from "../src/protocol/config";

const customized: ConfigBody = {
  ...DEFAULT_CONFIG,
  audioBufferLength: 20,
  pollingRateMode: 3,
  packetMode: 1,
  disconnectOnDock: true,
  sleepOnDock: true,
};

describe("config body wire layout", () => {
  test("keeps version 5 and extends the body to 45 bytes", () => {
    const bytes = encodeConfigBody(customized);

    expect(CONFIG_BODY_VERSION).toBe(5);
    expect(CONFIG_BODY_SIZE).toBe(45);
    expect(CONFIG_BODY_MIN_SIZE).toBe(24);
    expect(bytes.length).toBe(45);
    expect(bytes[0]).toBe(5);
    expect(bytes[22]).toBe(1); // packet_mode
    expect(bytes[23]).toBe(1); // disconnect_on_dock
    expect(bytes[24]).toBe(1); // sleep_on_dock
    expect([...bytes.slice(41, 43)]).toEqual([100, 1]); // unchanged speaker level, present
    expect([...bytes.slice(43)]).toEqual([1, 1]); // auto light bar on by default
  });

  test("idle RGB is independent of the player lights and remains unavailable on legacy devices", () => {
    for (const lightbarBattery of [false, true]) {
      const config = { ...customized, lightbarBattery, playerLightBattery: true, lockLight: true };
      const bytes = encodeConfigBody(config);
      expect([...bytes.slice(43)]).toEqual([Number(lightbarBattery), 1]);
      expect(normalizeConfig(decodeConfigBody(bytes))).toEqual(config);
      expect(configsEqual(config, { ...config, lightbarBattery: !lightbarBattery })).toBe(false);
      const old = bytes.slice(0, 43);
      const padded = new Uint8Array(63);
      padded.set(old);
      for (const reply of [old, padded, new Uint8Array([0xf7, ...padded])]) {
        const legacy = normalizeConfig(decodeConfigBody(reply));
        expect(legacy).toEqual({ ...config, lightbarBattery: null });
        expect([...encodeConfigBody(legacy).slice(43)]).toEqual([0, 0]);
      }
    }
  });

  test("speaker scale distinguishes an explicit mute from an older device", () => {
    for (const speakerScale of [0, 1, 30, 100]) {
      const config = { ...customized, speakerScale, lockVolume: 2 as const };
      const bytes = encodeConfigBody(config);
      expect([...bytes.slice(41, 43)]).toEqual([speakerScale, 1]);
      expect(decodeConfigBody(bytes)).toEqual(config);
      expect(decodeConfigBody(new Uint8Array([0xf7, ...bytes]))).toEqual(config);
    }
    const old = encodeConfigBody(customized).slice(0, 41);
    const padded = new Uint8Array(63);
    padded.set(old);
    for (const raw of [old, padded, new Uint8Array([0xf7, ...padded])]) {
      const config = normalizeConfig(decodeConfigBody(raw));
      expect(config.speakerScale).toBeNull();
      expect([...encodeConfigBody(config).slice(41, 43)]).toEqual([0, 0]);
    }
    for (const speakerScale of [-1, 101, 0.5]) {
      expect(validateConfig({ ...customized, speakerScale })).toEqual([{ field: "speakerScale" }]);
    }
    expect(configsEqual(customized, { ...customized, speakerScale: 0 })).toBe(false);
  });

  test("RGB, player lights and mouse toggle use independent presence flags", () => {
    const config = {
      ...customized, lightbarColor: 0x123456, resetLightOnExit: true, lockLight: true,
      playerLightBattery: true, touchpadMouseToggleButton: 27,
    };
    const bytes = encodeConfigBody(config);
    expect([...bytes.slice(31, 41)]).toEqual([0x12, 0x34, 0x56, 1, 1, 1, 1, 1, 27, 1]);
    expect(decodeConfigBody(bytes)).toEqual(config);
    const legacy = { ...config, touchpadMouseToggleButton: 20, speakerScale: null, lightbarBattery: null };
    expect(decodeConfigBody(bytes.slice(0, 37))).toEqual({ ...legacy, playerLightBattery: false });
    expect(decodeConfigBody(bytes.slice(0, 39))).toEqual(legacy);
    expect(decodeConfigBody(bytes.fill(0, 31))).toEqual({ ...customized, speakerScale: null, lightbarBattery: null });
    expect(decodeConfigBody(encodeConfigBody({ ...config, lightbarColor: 0 })).lightbarColor).toBe(0);
    expect(configsEqual(config, customized)).toBe(false);
    expect(validateConfig({ ...config, lightbarColor: 0x1000000, touchpadMouseToggleButton: 21 }))
      .toEqual([{ field: "lightbarColor" }, { field: "touchpadMouseToggleButton" }]);
  });

  test("encodes the touchpad mouse fields at bytes 25-30", () => {
    const touchpad: ConfigBody = {
      ...customized,
      touchpadMouse: 2,
      touchpadMouseSpeed: 5,
      touchpadMouseScrollSpeed: 20,
      touchpadMouseScrollInvert: true,
      touchpadMouseTap: false,
      touchpadMouseAccel: 0,
    };
    const bytes = encodeConfigBody(touchpad);

    expect([...bytes.slice(25, 31)]).toEqual([2, 5, 20, 1, 1, 0]); // tap is stored as tap_disable
    expect(decodeConfigBody(bytes)).toEqual(touchpad);
  });

  test("decodes 25-byte bodies and zero padding with touchpad mouse defaults", () => {
    const touchpad: ConfigBody = { ...customized, touchpadMouse: 1, touchpadMouseSpeed: 7 };
    const legacy = encodeConfigBody(touchpad).slice(0, 25);
    const zeroPadded = new Uint8Array([...legacy, 0, 0, 0, 0, 0, 0]);

    expect(decodeConfigBody(legacy)).toEqual({ ...customized, speakerScale: null, lightbarBattery: null });
    // Older firmware pads the feature report with zeros. Every touchpad field reads as its default,
    // except acceleration, where 0 is a real setting (off).
    expect(decodeConfigBody(zeroPadded)).toEqual({ ...customized, touchpadMouseAccel: 0, speakerScale: null, lightbarBattery: null });
  });

  test("rejects touchpad mouse values the firmware cannot store", () => {
    expect(
      validateConfig({ ...DEFAULT_CONFIG, touchpadMouse: 3 as ConfigBody["touchpadMouse"] }).map((issue) => issue.field),
    ).toEqual(["touchpadMouse"]);
    expect(
      validateConfig({ ...DEFAULT_CONFIG, touchpadMouseSpeed: 0, touchpadMouseScrollSpeed: 21, touchpadMouseAccel: 11 }).map(
        (issue) => issue.field,
      ),
    ).toEqual(["touchpadMouseSpeed", "touchpadMouseScrollSpeed", "touchpadMouseAccel"]);
  });

  test("reads the 24-byte layout of firmware without sleep_on_dock", () => {
    const legacy = encodeConfigBody(customized).slice(0, CONFIG_BODY_MIN_SIZE);

    const expected = { ...customized, sleepOnDock: false, speakerScale: null, lightbarBattery: null };
    expect(decodeConfigBody(legacy)).toEqual(expected);
    expect(decodeConfigBody(new Uint8Array([0xf7, ...legacy]))).toEqual(expected);
    // Older firmware answers a GET with the 63-byte report, zero padded.
    const padded = new Uint8Array(63);
    padded.set(legacy);
    expect(decodeConfigBody(padded).sleepOnDock).toBe(false);
  });

  test("round-trips the new packet fields, with and without a report id prefix", () => {
    expect(decodeConfigBody(encodeConfigBody(customized))).toEqual(customized);
    expect(decodeConfigBody(new Uint8Array([0xf7, ...encodeConfigBody(customized)]))).toEqual(customized);
  });

  test("decodes legacy 24-byte config bodies with sleepOnDock defaulting to false", () => {
    const legacy = encodeConfigBody(customized).slice(0, 24);

    expect(decodeConfigBody(legacy)).toEqual({ ...customized, sleepOnDock: false, speakerScale: null, lightbarBattery: null });
    expect(decodeConfigBody(new Uint8Array([0xf7, ...legacy]))).toEqual({
      ...customized,
      sleepOnDock: false,
      speakerScale: null,
      lightbarBattery: null,
    });
  });

  test("accepts both the 1000 Hz and the real-time polling modes", () => {
    for (const pollingRateMode of [2, 3] as const) {
      const config: ConfigBody = { ...DEFAULT_CONFIG, pollingRateMode };

      expect(validateConfig(config)).toEqual([]);
      expect(decodeConfigBody(encodeConfigBody(config)).pollingRateMode).toBe(pollingRateMode);
    }
  });

  test("rejects polling and packet modes the firmware cannot store", () => {
    expect(
      validateConfig({ ...DEFAULT_CONFIG, pollingRateMode: 4 as ConfigBody["pollingRateMode"] }).map(
        (issue) => issue.field,
      ),
    ).toEqual(["pollingRateMode"]);
    expect(
      validateConfig({ ...DEFAULT_CONFIG, packetMode: 2 as ConfigBody["packetMode"] }).map((issue) => issue.field),
    ).toEqual(["packetMode"]);
  });

  test("normalizes stray values back into range", () => {
    const normalized = normalizeConfig({
      ...DEFAULT_CONFIG,
      pollingRateMode: 9 as ConfigBody["pollingRateMode"],
      packetMode: 7 as ConfigBody["packetMode"],
      disconnectOnDock: 1 as unknown as boolean,
    });

    expect(normalized.pollingRateMode).toBe(3);
    expect(normalized.packetMode).toBe(1);
    expect(normalized.disconnectOnDock).toBe(true);
  });

  test("compares the new fields when detecting unsaved edits", () => {
    expect(configsEqual(DEFAULT_CONFIG, { ...DEFAULT_CONFIG })).toBe(true);
    expect(configsEqual(DEFAULT_CONFIG, { ...DEFAULT_CONFIG, packetMode: 1 })).toBe(false);
    expect(configsEqual(DEFAULT_CONFIG, { ...DEFAULT_CONFIG, disconnectOnDock: true })).toBe(false);
    expect(configsEqual(DEFAULT_CONFIG, { ...DEFAULT_CONFIG, sleepOnDock: true })).toBe(false);
  });
});

describe("single packet suggestion", () => {
  test("uses 32 as the threshold", () => {
    expect(SINGLE_PACKET_BUFFER_THRESHOLD).toBe(32);
  });

  test("suggests single packet only for small buffers in double packet mode", () => {
    const suggest = (audioBufferLength: number, packetMode: 0 | 1) =>
      shouldSuggestSinglePacket({ audioBufferLength, packetMode });

    expect(suggest(16, 0)).toBe(true);
    expect(suggest(31, 0)).toBe(true);
    expect(suggest(32, 0)).toBe(false);
    expect(suggest(31, 1)).toBe(false);
    expect(suggest(48, 0)).toBe(false);
  });
});
