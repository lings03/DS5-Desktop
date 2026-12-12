import { expect, test } from "bun:test";
import { decodeDongleStatus } from "../src/protocol/status";

function report(payload: number[], withId = true): Uint8Array {
  const bytes = new Uint8Array(64);
  const offset = withId ? 1 : 0;
  if (withId) {
    bytes[0] = 0xf9;
  }
  bytes.set(payload, offset);
  return withId ? bytes : bytes.subarray(0, 63);
}

test("decodes the extended status layout", () => {
  // RSSI -60, audio valid + mic, version 1, connected + real Edge + emulated,
  // 70 %, charging, USB power + dock, runtime mode DS5, parts 1, lease 28, gen 3.
  const status = decodeDongleStatus(report([0xc4, 0x81, 1, 0x0b, 7, 1, 0x50, 0, 1, 28, 3, 0]));

  expect(status).toEqual({
    statusVersion: 1,
    source: "extended",
    rssi: -60,
    audio: { micActive: true, speakerActive: false },
    link: { controllerConnected: true, realEdge: true, presentedEdge: false, emulated: true },
    battery: { level: 7, percent: 70, powerState: 1, charging: true, full: false, error: false },
    plug: { headphones: false, mic: false, usbPower: true, dock: true },
    runtime: { mode: 0, parts: 1, leaseSeconds: 28, generation: 3 },
  });
});

test("accepts a payload without the report id", () => {
  expect(decodeDongleStatus(report([0xd0, 0x80, 1, 0x01, 10, 2], false))?.battery?.percent).toBe(100);
  expect(decodeDongleStatus(report([0xf9, 0x80, 1, 0x01, 7, 0], false))?.rssi).toBe(-7);
});

test("a disconnected controller has no live readings even while USB is mounted", () => {
  const status = decodeDongleStatus(report([0, 0x80, 1, 0, 9, 2, 0x18, 0xff, 0, 0, 3, 0]));
  expect(status).toMatchObject({ rssi: null, battery: null, plug: null, runtime: { generation: 3 } });
});

test("returns null for the original two-byte report", () => {
  expect(decodeDongleStatus(report([0xc4, 0x80]))).toBeNull();
  expect(decodeDongleStatus(new Uint8Array([0xc4, 0x80]))).toBeNull();
});

test("flags power error states", () => {
  expect(decodeDongleStatus(report([0xc4, 0x80, 1, 1, 3, 0x0b]))?.battery).toMatchObject({
    error: true,
    charging: false,
  });
});
