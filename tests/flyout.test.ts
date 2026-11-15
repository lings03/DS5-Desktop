import { expect, test } from "bun:test";
import { createInstance } from "i18next";
import { resources } from "../src/i18n/locales";
import { describeFlyout } from "../src/desktop/flyoutContent";
import type { FlyoutPayload } from "../src/desktop/api";

async function translator(language: string) {
  const i18n = createInstance();
  await i18n.init({ resources, lng: language, fallbackLng: "en" });
  return i18n.t.bind(i18n) as (key: string, values?: Record<string, unknown>) => string;
}

const base: FlyoutPayload = {
  kind: "connected",
  model: "dualsense-edge",
  presentedModel: "dualsense",
  batteryPercent: 70,
  charging: true,
};

test("connected flyout names the model, battery and emulated identity", async () => {
  const content = describeFlyout(base, await translator("en"));
  expect(content.title).toBe("DualSense Edge connected");
  expect(content.detail).toBe("Battery 70%, charging · Shown to the PC as DualSense");
});

test("flyout text follows the language", async () => {
  const content = describeFlyout({ ...base, kind: "batteryCritical", charging: false, batteryPercent: 10 }, await translator("zh"));
  expect(content.title).toBe("手柄电量严重不足");
  expect(content.detail).toBe("剩余 10%");
  expect(content.tone).toBe("critical");
});

test("disconnected and charge-complete flyouts", async () => {
  const t = await translator("en");
  expect(describeFlyout({ ...base, kind: "disconnected", model: null, batteryPercent: null }, t).title).toBe(
    "Controller disconnected",
  );
  expect(describeFlyout({ ...base, kind: "chargeComplete" }, t).tone).toBe("good");
});
