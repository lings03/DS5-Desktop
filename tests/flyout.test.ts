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

test("profile flyouts name the profile and what the PC sees", async () => {
  const t = await translator("en");
  const profile = { ...base, kind: "profileActivated" as const, profileName: "Elden Ring", emulatedModel: "dualsense" as const };
  expect(describeFlyout(profile, t)).toMatchObject({
    title: "Elden Ring: profile on",
    detail: "Shown to the PC as DualSense",
    tone: "neutral",
  });
  expect(describeFlyout({ ...profile, emulatedModel: null }, t).detail).toBe("Its own buttons and shortcuts are in use.");
  expect(describeFlyout({ ...profile, kind: "profileDeactivated" }, t)).toMatchObject({
    title: "Elden Ring: profile off",
    detail: "The PC sees the DualSense Edge again.",
  });
  expect(describeFlyout({ ...profile, kind: "profileDeactivated", model: null }, t).detail).toBe(
    "The controller is back to its own model.",
  );
  const suspended = describeFlyout({ ...base, kind: "profileSwitchingSuspended", profileName: null, emulatedModel: null }, t);
  expect(suspended.tone).toBe("warning");
  expect(suspended.title).toBe("Model switching stopped");
});

test("profile flyouts in every language, and payloads without the profile fields", async () => {
  for (const language of ["zh", "fr", "ru"]) {
    const t = await translator(language);
    const content = describeFlyout({ ...base, kind: "profileActivated", profileName: "Forza", emulatedModel: "dualsense-edge" }, t);
    expect(content.title).toContain("Forza");
    expect(content.detail).toContain("DualSense Edge");
  }
  // An older backend without profileName still renders.
  const t = await translator("en");
  expect(describeFlyout({ ...base, kind: "profileActivated" }, t).title).toBe("Controller: profile on");
});
