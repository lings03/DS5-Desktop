import { expect, test } from "bun:test";
import { Ds5BridgeHidClient } from "../src/protocol/ds5BridgeHid";
import { WebHidTransport } from "../src/protocol/transport";
import { DesktopTransport, type DesktopBackend } from "../src/desktop/desktopTransport";
import type { InputReportPayload } from "../src/desktop/api";
import { DEFAULT_CONFIG, encodeConfigBody } from "../src/protocol/config";

function fakeBackend(reports: Record<number, number[]>) {
  const calls: string[] = [];
  let inputHandler: ((payload: InputReportPayload) => void) | null = null;
  const backend: DesktopBackend = {
    getFeature: async (reportId) => {
      calls.push(`get:${reportId.toString(16)}`);
      const report = reports[reportId];
      if (!report) {
        throw "report not allowed";
      }
      return report;
    },
    setFeature: async (reportId, data) => {
      calls.push(`set:${reportId.toString(16)}:${data.length}`);
    },
    startInputReports: async () => {
      calls.push("start");
    },
    stopInputReports: async () => {
      calls.push("stop");
    },
    onInputReport: (handler) => {
      inputHandler = handler;
      return () => {
        inputHandler = null;
      };
    },
  };
  return { backend, calls, emit: (payload: InputReportPayload) => inputHandler?.(payload) };
}

test("desktop transport reads config through the backend with the report id prefix", async () => {
  const body = Array.from(encodeConfigBody(DEFAULT_CONFIG));
  const { backend, calls } = fakeBackend({ 0xf7: [0xf7, ...body, ...new Array(63 - body.length).fill(0)] });
  const client = new Ds5BridgeHidClient(
    new DesktopTransport({ productId: 0x0df2, productName: "DualSense Edge" }, backend),
  );

  expect(client.opened).toBe(true);
  expect(await client.readConfig()).toEqual(DEFAULT_CONFIG);
  expect(calls).toEqual(["get:f7"]);
});

test("desktop transport does not add its own settle delay and pads writes", async () => {
  const { backend, calls } = fakeBackend({ 0xf9: [0xf9, 0xc4, 0x80] }); // legacy status
  const client = new Ds5BridgeHidClient(new DesktopTransport({ productId: 0x0ce6, productName: "" }, backend));

  const started = Date.now();
  await client.saveToFlash();
  expect(Date.now() - started).toBeLessThan(40);
  expect(calls).toEqual(["set:f6:63", "get:f9"]);
});

test("closed desktop transport rejects instead of reaching the backend", async () => {
  const { backend, calls } = fakeBackend({ 0xf8: [0xf8, 0x31] });
  const transport = new DesktopTransport({ productId: 0x0ce6, productName: "" }, backend);
  const client = new Ds5BridgeHidClient(transport);

  transport.markClosed();
  expect(client.opened).toBe(false);
  await expect(client.readFirmwareVersion()).rejects.toThrow("deviceClosed");
  expect(calls).toEqual([]);
});

test("backend rejections surface as Error", async () => {
  const { backend } = fakeBackend({});
  const client = new Ds5BridgeHidClient(new DesktopTransport({ productId: 0x0ce6, productName: "" }, backend));

  await expect(client.readButtonRemap()).rejects.toThrow("report not allowed");
});

test("input stream starts with the first listener and stops with the last", () => {
  const { backend, calls, emit } = fakeBackend({});
  const transport = new DesktopTransport({ productId: 0x0ce6, productName: "" }, backend);
  const seen: number[][] = [];

  const offA = transport.subscribeInputReports((reportId, data) => {
    seen.push([reportId, data.getUint8(7)]);
  });
  const offB = transport.subscribeInputReports(() => undefined);
  emit({ reportId: 1, data: [0, 0, 0, 0, 0, 0, 0, 0x28, 0, 0] });
  offA();
  expect(calls).toEqual(["start"]);
  offB();

  expect(calls).toEqual(["start", "stop"]);
  expect(seen).toEqual([[1, 0x28]]);
});

test("webhid transport forwards to the HIDDevice", async () => {
  const sent: Array<[number, number]> = [];
  const listeners = new Set<(event: HIDInputReportEvent) => unknown>();
  const device = {
    opened: false,
    vendorId: 0x054c,
    productId: 0x0ce6,
    productName: "DualSense",
    collections: [],
    async open() {
      this.opened = true;
    },
    async close() {
      this.opened = false;
    },
    async receiveFeatureReport(reportId: number) {
      return new DataView(new Uint8Array([reportId, 0x31, 0x2e, 0x30]).buffer);
    },
    async sendFeatureReport(reportId: number, data: BufferSource) {
      sent.push([reportId, (data as Uint8Array).length]);
    },
    addEventListener(_type: string, listener: (event: HIDInputReportEvent) => unknown) {
      listeners.add(listener);
    },
    removeEventListener(_type: string, listener: (event: HIDInputReportEvent) => unknown) {
      listeners.delete(listener);
    },
    dispatchEvent: () => true,
  } as unknown as HIDDevice;

  const transport = new WebHidTransport(device);
  const client = new Ds5BridgeHidClient(transport);
  expect(await client.readFirmwareVersion()).toBe("1.0");
  expect(client.opened).toBe(true);

  const off = transport.subscribeInputReports(() => undefined);
  expect(listeners.size).toBe(1);
  off();
  expect(listeners.size).toBe(0);
  expect(sent).toEqual([]);
});
