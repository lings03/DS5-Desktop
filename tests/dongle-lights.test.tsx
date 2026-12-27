import { expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { AppContext } from "../src/app/AppContext";
import { createMockDongleState, MockTransport } from "../src/dev/mockFirmware";
import { findScenario } from "../src/dev/scenarios";
import { DeviceProvider } from "../src/device/DeviceContext";
import type { DeviceSource } from "../src/device/sources";
import { DonglePage } from "../src/pages/dongle/DonglePage";
import { ProfilesProvider } from "../src/profiles/ProfilesContext";
import { testI18n, useDom } from "./setup/dom";

useDom();

async function mount(legacy = false) {
  const state = createMockDongleState();
  if (legacy) state.ram.lightbarBattery = null;
  const transport = new MockTransport(0x0ce6, findScenario("ds-80"), state, { onReconnect() {} });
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
  // The page shows config before the remaining HID reports finish loading.
  for (let i = 0; i < 40 && !container.querySelector("#dongle-lights .setting-row:not(.is-disabled)"); ++i) {
    await act(async () => { await Bun.sleep(25); });
  }
  const lights = container.querySelector("#dongle-lights")!;
  const toggle = (label: string) => [...lights.querySelectorAll(".setting-row-label")]
    .find((el) => el.textContent === label)?.closest(".setting-row")?.querySelector<HTMLButtonElement>('[role="switch"]');
  const click = (label: string) => act(async () => {
    [...container.querySelectorAll("button")].find((button) => button.textContent === label)!.click();
  });
  return { state, lights, toggle, click, unmount: () => act(() => root.unmount()) };
}

test("battery colours leave the white lights independent and preserve the manual settings", async () => {
  const page = await mount();
  try {
    const auto = page.toggle("游戏外用灯条显示电量")!;
    const players = page.toggle("用玩家指示灯显示电量")!;
    const fixed = page.lights.querySelector<HTMLInputElement>('input[type="color"]')!;
    expect(auto.getAttribute("aria-checked")).toBe("true");
    expect([...page.lights.querySelectorAll(".lightbar-battery-guide li")].map((li) => li.textContent))
      .toEqual(["红色 0–20%", "黄色 21–50%", "蓝色 51–80%", "绿色 81–100%"]);
    expect(fixed.disabled).toBe(true);
    expect(page.toggle("锁定灯条颜色")!.disabled).toBe(true);
    expect(players.disabled).toBe(false);
    await act(() => players.click());
    await act(() => auto.click());
    expect(fixed.disabled).toBe(false);
    expect(players.getAttribute("aria-checked")).toBe("true");
    await page.click("应用并保存");
    for (let i = 0; i < 40 && page.state.flash.lightbarBattery; ++i) {
      await act(async () => { await Bun.sleep(25); });
    }
    expect(page.state.flash.lightbarBattery).toBe(false);
    expect(page.state.flash.playerLightBattery).toBe(true);
    expect(page.state.flash.lightbarColor).toBe(0xffd700);
  } finally {
    await page.unmount();
  }
});

test("restoring defaults on older firmware keeps manual RGB available", async () => {
  const page = await mount(true);
  try {
    await page.click("恢复默认值");
    expect(page.lights.textContent).toContain("当前固件不支持");
    expect(page.toggle("游戏外用灯条显示电量")).toBeNull();
    expect(page.lights.querySelector<HTMLInputElement>('input[type="color"]')!.disabled).toBe(false);
  } finally {
    await page.unmount();
  }
});
