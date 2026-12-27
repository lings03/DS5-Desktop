import { expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { AppContext } from "../src/app/AppContext";
import { DesktopTransport } from "../src/desktop/desktopTransport";
import { DeviceProvider } from "../src/device/DeviceContext";
import type { DeviceSource } from "../src/device/sources";
import { DonglePage } from "../src/pages/dongle/DonglePage";
import { ProfilesProvider } from "../src/profiles/ProfilesContext";
import { DEFAULT_BUTTON_REMAP, createDefaultShortcutSlots, encodeShortcutSlots } from "../src/protocol/buttons";
import { DEFAULT_CONFIG, encodeConfigBody, type ConfigBody } from "../src/protocol/config";
import { testI18n, useDom } from "./setup/dom";

useDom();

async function mount(legacy: boolean, preset: Partial<ConfigBody> = {}) {
  const config = encodeConfigBody({ ...DEFAULT_CONFIG, speakerScale: 30, speakerGain: 3, lockVolume: 2, ...preset });
  if (legacy) config.fill(0, 41);
  const reports: Record<number, number[]> = {
    0xf7: [0xf7, ...config],
    0xf8: [0xf8, ...new TextEncoder().encode(legacy ? "v0.8.1-lings.20" : "v0.8.1-lings.22")],
    0xf9: [0xf9, 0xc4, 0x80, 1, 1, 9, 0, 0, 0xff, 0, 0, 0, 1],
    0xfa: [0xfa, ...DEFAULT_BUTTON_REMAP],
    0xfb: [0xfb, ...encodeShortcutSlots(createDefaultShortcutSlots())],
  };
  const commands: number[] = [];
  const transport = new DesktopTransport({ productId: 0x0ce6, productName: "Test" }, {
    getFeature: async (id) => reports[id],
    setFeature: async (id, data) => {
      expect(id).toBe(0xf6);
      commands.push(data[0]);
      if (data[0] === 1) reports[0xf7] = [0xf7, ...data.slice(1)];
    },
    startInputReports: async () => {},
    stopInputReports: async () => {},
    onInputReport: () => () => {},
  });
  const source: DeviceSource = {
    shell: "desktop", supported: true, pollsStatus: false,
    start(handlers) {
      handlers.attach({ transport, status: null });
      return () => {};
    },
  };
  const container = document.createElement("div");
  const root = createRoot(container);
  const i18n = await testI18n("zh");
  await act(async () => root.render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ theme: "light", resolvedTheme: "light", setTheme() {}, route: "dongle", navigate() {} }}>
        <ProfilesProvider backend={null}>
          <DeviceProvider source={source}><DonglePage /></DeviceProvider>
        </ProfilesProvider>
      </AppContext.Provider>
    </I18nextProvider>,
  ));
  const setting = (label: string) => [...container.querySelectorAll(".setting-row-label")]
    .find((el) => el.textContent === label)!.closest(".setting-row")!;
  const row = setting("内置扬声器音量");
  const click = (name: string) => act(async () => {
    [...container.querySelectorAll("button")].find((button) => button.textContent === name)!.click();
  });
  return { setting, row, commands, reports, click, unmount: () => act(() => root.unmount()) };
}

test("warn only when ignoring game volume, including before save", async () => {
  const page = await mount(false);
  const select = page.setting("忽略音量调节").querySelector("select")!;
  const warning = () => select.closest(".setting-row")!.querySelector(".notice-warning");
  const choose = (value: string) => act(() => {
    select.value = value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(warning()).toBeNull();
  await choose("1");
  expect(warning()?.textContent).toBe("选择此项可能导致部分游戏无法调用手柄扬声器。");
  await choose("0");
  expect(warning()).toBeNull();
  await choose("1");
  await page.click("应用并保存");
  expect(warning()?.textContent).toContain("无法调用手柄扬声器");
  await choose("2");
  expect(warning()).toBeNull();
  await page.unmount();
});

test("dismissals survive remounts until each warning condition changes, without a device write", async () => {
  const preset = { lockVolume: 1, audioBufferLength: 24 } as const;
  const first = await mount(false, preset);
  const volume = first.setting("忽略音量调节");
  const buffer = first.setting("音频缓冲");
  const dismiss = (row: Element) => act(() => {
    const notice = row.querySelector(".notice-warning")!;
    const close = notice.querySelector<HTMLButtonElement>('button[aria-label="关闭此提示"]')!;
    expect(notice.firstElementChild).toBe(close);
    close.click();
  });
  await dismiss(volume);
  expect(volume.querySelector(".notice-warning")).toBeNull();
  expect(buffer.textContent).toContain("开启单包");
  await dismiss(buffer);
  expect(first.commands).toEqual([]);
  await first.unmount();

  const next = await mount(false, { ...preset, speakerScale: 65 });
  const lock = next.setting("忽略音量调节");
  const low = next.setting("音频缓冲");
  expect(lock.querySelector(".notice-warning")).toBeNull();
  expect(low.querySelector(".notice-warning")).toBeNull();
  const select = lock.querySelector("select")!;
  for (const value of ["2", "1"]) {
    await act(() => {
      select.value = value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
  }
  expect(lock.textContent).toContain("无法调用手柄扬声器");
  expect(low.querySelector(".notice-warning")).toBeNull();
  const toggle = next.setting("单包音频").querySelector<HTMLButtonElement>('[role="switch"]')!;
  await act(() => toggle.click());
  await act(() => toggle.click());
  expect(low.textContent).toContain("开启单包");
  await next.click("开启单包");
  expect(toggle.getAttribute("aria-checked")).toBe("true");
  expect(low.querySelector(".notice-warning")).toBeNull();
  expect(next.commands).toEqual([]);
  await next.unmount();
});

test("the slider and number box show the saved percentage and restore to full volume", async () => {
  const page = await mount(false);
  const slider = page.row.querySelector<HTMLInputElement>('input[type="range"]')!;
  const input = page.row.querySelector<HTMLInputElement>(".number-input")!;
  expect(slider.value).toBe("30");
  expect(input.value).toBe("30");
  expect([slider.min, slider.max, slider.step]).toEqual(["0", "100", "1"]);
  await page.click("恢复默认值");
  expect(slider.value).toBe("100");
  expect(input.value).toBe("100");
  expect(page.commands).toEqual([]);
  await page.click("应用并保存");
  expect(page.commands).toEqual([1, 2]);
  expect(page.reports[0xf7].slice(42, 44)).toEqual([100, 1]);
  await page.unmount();
});

test("firmware .20 cannot acquire the volume slider by restoring defaults", async () => {
  const page = await mount(true);
  expect(page.row.textContent).toContain("当前固件不支持");
  await page.click("恢复默认值");
  expect(page.row.querySelector("input")).toBeNull();
  await page.click("应用并保存");
  expect(page.reports[0xf7].slice(42, 44)).toEqual([0, 0]);
  await page.unmount();
});
