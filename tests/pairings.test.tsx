import { beforeEach, expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { AppContext } from "../src/app/AppContext";
import { Sidebar } from "../src/app/Sidebar";
import type { PairingAction } from "../src/desktop/api";
import { DesktopTransport } from "../src/desktop/desktopTransport";
import { DeviceProvider } from "../src/device/DeviceContext";
import type { DeviceSource, DeviceSourceHandlers } from "../src/device/sources";
import { PairingsPage } from "../src/pages/pairings/PairingsPage";
import { ProfilesProvider } from "../src/profiles/ProfilesContext";
import { DEFAULT_BUTTON_REMAP, createDefaultShortcutSlots, encodeShortcutSlots } from "../src/protocol/buttons";
import { DEFAULT_CONFIG, encodeConfigBody } from "../src/protocol/config";
import { decodeDongleStatus, type DonglePairings } from "../src/protocol/status";
import { testI18n, useDom } from "./setup/dom";

useDom();
beforeEach(() => localStorage.clear());

const live = [1, 2, 3, 4, 5, 6];
const offline = [10, 11, 12, 13, 14, 15];
const list = { active: live, saved: [offline, live], capacity: 4, busy: false };

async function mount(shell: DeviceSource["shell"] = "desktop") {
  const reports: Record<number, number[]> = {
    0xf7: [0xf7, ...encodeConfigBody(DEFAULT_CONFIG)],
    0xf8: [0xf8, 0x31],
    0xfa: [0xfa, ...DEFAULT_BUTTON_REMAP],
    0xfb: [0xfb, ...encodeShortcutSlots(createDefaultShortcutSlots())],
  };
  const transport = new DesktopTransport({ productId: 0x0ce6, productName: "Test" }, {
    getFeature: async (id) => reports[id],
    setFeature: async () => { throw new Error("Raw writes must not manage pairings"); },
    startInputReports: async () => {},
    stopInputReports: async () => {},
    onInputReport: () => () => {},
  });
  const status = decodeDongleStatus(Uint8Array.of(0xc4, 0x80, 1, 11, 9, 0, 0, 0xff, 0, 0, 0, 1))!;
  const sent: [PairingAction, number[]][] = [];
  let handlers!: DeviceSourceHandlers;
  const source: DeviceSource = {
    shell, supported: true, pollsStatus: false,
    start(next) {
      handlers = next;
      next.attach({
        transport, status: { ...status, pairings: list },
        managePairing: async (action, address) => { sent.push([action, address]); },
      });
      return () => {};
    },
  };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const i18n = await testI18n("zh");
  await act(async () => root.render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ theme: "light", resolvedTheme: "light", setTheme() {}, route: "pairings", navigate() {} }}>
        <ProfilesProvider backend={null}>
          <DeviceProvider source={source}>
            <Sidebar route="pairings" onNavigate={() => {}} />
            {shell === "desktop" && <PairingsPage />}
          </DeviceProvider>
        </ProfilesProvider>
      </AppContext.Provider>
    </I18nextProvider>,
  ));
  const click = (label: string, selector = ".pairing-actions > button") => act(async () => {
    [...container.querySelectorAll<HTMLButtonElement>(selector)].find((b) => b.textContent === label)!.click();
  });
  return {
    container, sent, click,
    update: (pairings: DonglePairings | null, realEdge = true) => act(() => handlers.status({
      ...status, pairings, link: { ...status.link!, realEdge, emulated: realEdge },
    })),
    detach: () => act(() => handlers.detach(false)),
    unmount() { act(() => root.unmount()); container.remove(); },
  };
}

test("Desktop lists actual saved addresses, puts the physical model first and removes only after confirmation", async () => {
  const view = await mount();
  const { container } = view;
  expect(container.querySelector('a[href="#/pairings"]')?.textContent).toBe("手柄管理");
  expect(container.querySelector(".pairing-capacity")?.textContent).toBe("2 / 4");
  const rows = container.querySelectorAll(".setting-row");
  expect(rows[0].textContent).toContain("DualSense Edge");
  expect(rows[0].textContent).toContain("01:02:03:04:05:06");
  expect(rows[1].textContent).toContain("0A:0B:0C:0D:0E:0F");
  expect(rows[1].querySelectorAll(".pairing-actions button")).toHaveLength(1);
  expect(rows[1].querySelector(".pairing-edit")).toBeTruthy();
  await view.click("删除配对");
  expect(container.querySelector("dialog")?.textContent).toContain("0A:0B:0C:0D:0E:0F");
  await view.click("取消", "dialog button");
  expect(view.sent).toEqual([]);
  await view.click("删除配对");
  await view.click("删除配对", "dialog button");
  expect(view.sent).toEqual([["remove", offline]]);
  view.update({ ...list, saved: [live] });
  expect(container.querySelector(".pairing-capacity")?.textContent).toBe("1 / 4");
  expect(container.textContent).not.toContain("0A:0B:0C:0D:0E:0F");
  view.unmount();
});

test("the physical model and factory finish survive a controller change and a Desktop restart", async () => {
  const view = await mount();
  const titles = (root: HTMLElement) =>
    [...root.querySelectorAll(".setting-row-label")].map((node) => node.textContent);
  expect(titles(view.container)).toEqual(["DualSense Edge", "无线手柄"]);
  view.update({ ...list, colorCode: "00" });
  expect(view.container.querySelector(".status-card-title")?.textContent).toBe("DualSense Edge 白色");
  view.update({ ...list, active: offline, colorCode: "14" }, false);
  expect(titles(view.container)).toEqual(["DualSense 5 绿色", "DualSense Edge 白色"]);
  view.update({ ...list, active: offline }, false);
  expect(titles(view.container)[0]).toBe("DualSense 5 绿色");
  view.unmount();
  const next = await mount();
  expect(titles(next.container)).toEqual(["DualSense Edge 白色", "DualSense 5 绿色"]);
  next.unmount();
});

test("offline nicknames and manual colors stay local, follow the address and can be reset", async () => {
  const view = await mount();
  const { container } = view;
  const edit = (index: number) => act(() => container.querySelectorAll<HTMLButtonElement>(".pairing-edit")[index].click());
  const save = () => act(() => {
    container.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  });
  edit(1);
  const name = container.querySelector<HTMLInputElement>("dialog input")!;
  const color = container.querySelector<HTMLSelectElement>("dialog select")!;
  act(() => {
    name.value = "  客厅  ";
    name.dispatchEvent(new InputEvent("input", { bubbles: true }));
    color.value = "green";
    color.dispatchEvent(new Event("change", { bubbles: true }));
  });
  save();
  expect(container.querySelector("dialog")).toBeNull();
  expect(container.querySelectorAll(".setting-row-label")[1].textContent).toBe("客厅");
  view.update({ ...list, active: offline, colorCode: "01" }, false);
  expect(container.querySelector(".status-card-title")?.textContent).toBe("客厅");
  expect(container.querySelector(".setting-row-description")?.textContent).toContain("DualSense 5 绿色");
  edit(0);
  await view.click("恢复默认", "dialog button");
  await view.click("取消", "dialog button");
  expect(container.querySelector(".setting-row-label")?.textContent).toBe("客厅");
  edit(0);
  expect(container.querySelector<HTMLInputElement>("dialog input")!.value).toBe("客厅");
  await view.click("恢复默认", "dialog button");
  save();
  expect(container.querySelector(".setting-row-label")?.textContent).toBe("DualSense 5 黑色");
  expect(view.sent).toEqual([]);
  view.unmount();
});

test("disconnect and unpair address the live controller and a link change cancels confirmation", async () => {
  const view = await mount();
  await view.click("取消绑定");
  view.update({ ...list, active: offline });
  expect(view.container.querySelector("dialog")).toBeNull();
  expect(view.sent).toEqual([]);
  await view.click("断开连接");
  await view.click("断开连接", "dialog button");
  await view.click("取消绑定");
  await view.click("取消绑定", "dialog button");
  expect(view.sent).toEqual([["disconnect", offline], ["unpair", offline]]);
  view.update({ ...list, busy: true });
  expect(view.container.querySelector(".pairing-actions button:enabled")).toBeNull();
  view.detach();
  expect(view.container.querySelector(".pairing-capacity")).toBeNull();
  view.unmount();
});

test("old firmware is distinct from an empty list, and the web shell has no entry", async () => {
  const desktop = await mount();
  desktop.update(null);
  expect(desktop.container.textContent).toContain("当前固件不支持手柄管理");
  expect(desktop.container.querySelector(".pairing-actions")).toBeNull();
  desktop.update({ ...list, saved: [], active: null });
  expect(desktop.container.textContent).toContain("0 / 4");
  desktop.unmount();
  const web = await mount("web");
  expect(web.container.querySelector('a[href="#/pairings"]')).toBeNull();
  web.unmount();
});
