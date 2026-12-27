import { expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { DesktopTransport, type DesktopBackend } from "../src/desktop/desktopTransport";
import type { DeviceSource, DeviceSourceHandlers } from "../src/device/sources";
import { useDeviceSession, type DeviceSession } from "../src/device/useDeviceSession";
import { DEFAULT_BUTTON_REMAP, createDefaultShortcutSlots, encodeShortcutSlots } from "../src/protocol/buttons";
import { DEFAULT_CONFIG, encodeConfigBody, type ConfigBody } from "../src/protocol/config";
import { configAdapter } from "../src/staged/adapters";
import { useStaged, type Staged } from "../src/staged/useStaged";
import { testI18n, useDom } from "./setup/dom";

useDom();

async function mount() {
  const reports: Record<number, number[]> = {
    0xf7: [0xf7, ...encodeConfigBody(DEFAULT_CONFIG)],
    0xf8: [0xf8, 0x31],
    0xf9: [0xf9, 0xc4, 0x80, 1, 1, 9, 0, 0, 0xff, 0, 0, 0, 1],
    0xfa: [0xfa, ...DEFAULT_BUTTON_REMAP],
    0xfb: [0xfb, ...encodeShortcutSlots(createDefaultShortcutSlots())],
  };
  const commands: number[] = [];
  const backend: DesktopBackend = {
    getFeature: async (id) => reports[id],
    setFeature: async (id, data) => {
      if (id === 0xf6) {
        commands.push(data[0]);
        if (data[0] === 1) reports[0xf7] = [0xf7, ...data.slice(1)];
      }
    },
    startInputReports: async () => {},
    stopInputReports: async () => {},
    onInputReport: () => () => {},
  };
  const transport = new DesktopTransport({ productId: 0x0ce6, productName: "Test" }, backend);
  let handlers!: DeviceSourceHandlers;
  const source: DeviceSource = {
    shell: "desktop", supported: true, pollsStatus: false,
    start(next) {
      handlers = next;
      handlers.attach({ transport, status: null });
      return () => {};
    },
  };
  let session!: DeviceSession;
  let draft!: Staged<ConfigBody>;
  function Probe() {
    session = useDeviceSession(source);
    draft = useStaged(session.config, configAdapter);
    return null;
  }
  const i18n = await testI18n();
  const root = createRoot(document.createElement("div"));
  await act(async () => root.render(<I18nextProvider i18n={i18n}><Probe /></I18nextProvider>));
  expect(session.phase).toBe("ready");
  return {
    get session() { return session; },
    get draft() { return draft; },
    commands, backend,
    reconnect() {
      handlers.detach(false);
      handlers.attach({ transport, status: null });
    },
    unmount: () => act(() => root.unmount()),
  };
}

const edited = { ...DEFAULT_CONFIG, enableWake: true };

test("speaker attenuation saves through the normal config path without USB reconnect", async () => {
  const view = await mount();
  const next = { ...DEFAULT_CONFIG, speakerScale: 30, lockVolume: 2 as const };
  await act(() => view.draft.edit(next));
  expect(view.commands).toEqual([]);
  await act(async () => { expect(await view.session.saveConfig(next)).toEqual({ ok: true, rejected: [] }); });
  expect(view.session.config).toEqual(next);
  expect(view.commands).toEqual([1, 2]);
  expect(view.session.pendingUsbFields).toEqual([]);
  expect(view.draft.dirty).toBe(false);
  await view.unmount();
});

test("a failed flash write leaves config edits available for retry", async () => {
  const view = await mount();
  const send = view.backend.setFeature;
  view.backend.setFeature = async (id, data) => {
    if (data[0] === 2) throw new Error("flash write failed");
    await send(id, data);
  };
  await act(() => view.draft.edit(edited));
  await act(async () => { expect((await view.session.saveConfig(edited)).ok).toBe(false); });
  expect(view.draft.dirty).toBe(true);
  expect(view.session.config).toEqual(DEFAULT_CONFIG);
  expect(view.session.busy).toBeNull();
  view.backend.setFeature = send;
  await act(async () => { expect((await view.session.saveConfig(view.draft.draft!)).ok).toBe(true); });
  expect(view.draft.dirty).toBe(false);
  expect(view.session.config).toEqual(edited);
  expect(view.commands).toEqual([1, 1, 2]);
  await view.unmount();
});

test("a firmware verification failure also keeps edits pending after a successful HID write", async () => {
  const view = await mount();
  const read = view.backend.getFeature;
  view.backend.getFeature = async (id) => id === 0xf9
    ? [0xf9, 0x80, 1, 1, 9, 0, 0, 0xff, 0, 0, 0, 2] // unprefixed RSSI -7
    : read(id);
  await act(() => view.draft.edit(edited));
  await act(async () => { expect((await view.session.saveConfig(edited)).ok).toBe(false); });
  expect(view.commands).toEqual([1, 2]);
  expect(view.draft.dirty).toBe(true);
  await view.unmount();
});

test("a reconnect during read-back cancels the old session's flash write", async () => {
  const view = await mount();
  const read = view.backend.getFeature;
  view.backend.getFeature = async (id) => {
    view.backend.getFeature = read;
    view.reconnect();
    return read(id);
  };
  await act(async () => { expect((await view.session.saveConfig(edited)).ok).toBe(false); });
  expect(view.commands).toEqual([1]);
  expect(view.session.phase).toBe("ready");
  await view.unmount();
});

test("a pending table save cannot block or report success on the next connection", async () => {
  const view = await mount();
  const read = view.backend.getFeature;
  const pending = Promise.withResolvers<number[]>();
  view.backend.getFeature = async (id) => {
    // Hold the final read after the 0x02 flash command.
    if (id === 0xf9 && view.commands.includes(2)) {
      view.backend.getFeature = read;
      return pending.promise;
    }
    return read(id);
  };
  let saving!: Promise<boolean>;
  await act(async () => { saving = view.session.saveRemap(DEFAULT_BUTTON_REMAP); });
  await act(async () => view.reconnect());
  expect(view.session.phase).toBe("ready");
  await act(async () => {
    pending.resolve(await read(0xf9));
    expect(await saving).toBe(false);
  });
  await view.unmount();
});
