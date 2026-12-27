import { describe, expect, test } from "bun:test";
import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import type { DesktopSettings } from "../src/desktop/api";
import { UpdatesProvider, useUpdates, type UpdatesState } from "../src/desktop/Updates";
import type { DesktopUpdate, FirmwareInstall, FirmwareProgress, FirmwareTarget, UpdatesBackend } from "../src/desktop/updatesApi";
import { FirmwarePanel } from "../src/pages/firmware/FirmwarePage";
import { DesktopUpdates } from "../src/pages/settings/DesktopUpdates";
import { testI18n, useDom } from "./setup/dom";

const connected: FirmwareTarget = {
  version: "v0.8.1-lings.1", channel: "fixed", deviceId: "hid-1", board: "pico2W", canReboot: true, bootloader: null,
};

function Consumer({ render }: { render: (state: UpdatesState) => ReactNode }) {
  return render(useUpdates()!);
}

async function mount(render: (state: UpdatesState) => ReactNode, blocked: UpdatesState["blocked"] = null) {
  const i18n = await testI18n("en");
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const installs: FirmwareInstall[] = [];
  const downloads: string[] = [];
  const restarts: string[] = [];
  let acknowledgements = 0;
  let emitDesktop: (status: DesktopUpdate) => void;
  let emit: (p: FirmwareProgress) => void;
  const backend: UpdatesBackend = {
    subscribeDesktop: (fn) => { emitDesktop = fn; return () => {}; },
    acknowledgeDesktop: async () => { acknowledgements++; },
    desktopStatus: async () => ({ phase: "idle", latest: null, available: false, error: null, lastChecked: null }),
    checkDesktop: async () => ({ phase: "idle", latest: "1.4.1", available: true, error: null, lastChecked: Date.now() }),
    downloadDesktop: async (version) => {
      downloads.push(version);
      return { phase: "ready", latest: version, available: true, error: null, lastChecked: Date.now() };
    },
    installDesktop: async (version) => { restarts.push(version); },
    target: async () => connected,
    subscribeFirmware: (fn) => { emit = fn; return () => {}; },
    firmwareProgress: async () => ({ phase: "idle", error: null }),
    checkFirmware: async (channel, onHistory) => {
      onHistory(channel === "fixed" ? [
        "<!-- lang=zh -->", "## v0.8.1-lings.2", "- **新增** 电量灯条",
        "<!-- lang=en -->", "## v0.8.1-lings.2", "- **New** Battery colours",
        "## v0.8.1-lings.1", "- **Fixed** Old issue",
      ].join("\n") : null);
      return { version: channel === "fixed" ? "v0.8.1-lings.2" : "v0.8.0", boards: ["pico2W", "waveshare"] };
    },
    installFirmware: async (request) => { installs.push(request); },
    cancelFirmware: async () => emit({ phase: "cancelled", error: null }),
  };
  await act(async () => root.render(
    <I18nextProvider i18n={i18n}>
      <UpdatesProvider backend={backend} blocked={blocked}>
        <Consumer render={render} />
      </UpdatesProvider>
    </I18nextProvider>,
  ));
  const find = (label: string, selector = "button") =>
    [...container.querySelectorAll<HTMLButtonElement>(selector)].find((el) => el.textContent === label)!;
  const progress = (phase: FirmwareProgress["phase"]) => act(async () => emit({ phase, error: null }));
  const unmount = async () => { await act(async () => root.unmount()); container.remove(); };
  const desktopProgress = (phase: DesktopUpdate["phase"], upgrade?: DesktopUpdate["upgrade"]) => act(async () => {
    emitDesktop({ phase, latest: "1.4.1", available: true, error: null, lastChecked: Date.now(), upgrade });
  });
  return { container, find, installs, unmount, progress, desktopProgress, downloads, restarts, acknowledged: () => acknowledgements };
}

describe("Desktop updates", () => {
  useDom();

  test("only a completed upgrade shows missed versions, once, with the full history available later", async () => {
    const settings = { updateChecks: true, autoInstall: true, updateIntervalDays: 3 } as DesktopSettings;
    const view = await mount((updates) => (
      <DesktopUpdates updates={updates} desktop={{ settings, available: true, update: () => {}, previewFlyout: () => {} }} />
    ));
    expect(view.container.querySelector("dialog")).toBeNull();
    const upgrade = { from: "1.2.0", to: "1.2.2" };
    await view.desktopProgress("idle", upgrade);
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    const versions = () => [...view.container.querySelectorAll("dialog h3")].map((h) => h.textContent);
    expect(versions()).toEqual(["v1.2.2", "v1.2.1"]);
    expect(view.acknowledged()).toBe(0);
    await act(async () => view.find("Got it").click());
    expect(view.acknowledged()).toBe(1);
    await view.desktopProgress("idle", upgrade);
    expect(view.container.querySelector("dialog")).toBeNull();
    await act(async () => view.find("Update history").click());
    expect(versions()).toEqual(["v1.2.2", "v1.2.1", "v1.2.0", "v1.1.1", "v1.1.0"]);
    await act(async () => view.find("Got it").click());
    expect(view.acknowledged()).toBe(1);
    await view.unmount();
  });

  test("switching firmware confirms the exact source, board and release before install", async () => {
    const view = await mount((updates) => <FirmwarePanel updates={updates} target={connected} />);
    expect(view.container.querySelector("select")).toBeNull();
    expect(view.container.textContent).toContain("Pico 2 W");
    const changes = () => view.container.querySelector("#firmware-target + #firmware-changes")!.textContent;
    expect(changes()).toContain("Battery colours");
    expect(changes()).not.toContain("Old issue");
    await act(async () => view.find("Original").click());
    expect(changes()).not.toContain("Battery colours");
    expect(changes()).toContain("Remap buttons");
    await act(async () => view.find("Switch firmware").click());
    expect(view.installs).toHaveLength(0);
    expect(view.container.querySelector("dialog")!.textContent).toContain("v0.8.0");
    await act(async () => view.find("Switch firmware", "dialog button").click());
    expect(view.installs).toEqual([{ deviceId: "hid-1", board: "pico2W", channel: "original", version: "v0.8.0" }]);
    await view.unmount();
  });

  test("the latest firmware still shows its own summary without an install action", async () => {
    const target = { ...connected, version: "v0.8.1-lings.2" };
    const view = await mount((updates) => <FirmwarePanel updates={updates} target={target} />);
    expect(view.container.querySelector("#firmware-changes")!.textContent).toContain("Battery colours");
    expect(view.find("Update firmware")).toBeUndefined();
    expect(view.installs).toEqual([]);
    await view.unmount();
  });

  test("a preview ahead of the published revision offers an explicit downgrade", async () => {
    const preview = { ...connected, version: "v0.8.1-lings.19-preview" };
    const view = await mount((updates) => <FirmwarePanel updates={updates} target={preview} />);
    expect(view.find("Downgrade firmware").disabled).toBe(false);
    expect(view.installs).toHaveLength(0);
    await view.unmount();
  });

  test("RP2350 requires a model and cannot select Pico W", async () => {
    const target: FirmwareTarget = {
      deviceId: "rom-1", version: null, board: null, channel: null, bootloader: "rp2350", canReboot: false,
    };
    const view = await mount((updates) => <FirmwarePanel updates={updates} target={target} />);
    const select = view.container.querySelector("select")!;
    expect([...select.options].map((el) => el.value)).toEqual(["", "pico2W", "waveshare"]);
    expect(view.find("Update firmware").disabled).toBe(true);
    await act(async () => { select.value = "waveshare"; select.dispatchEvent(new Event("change", { bubbles: true })); });
    expect(view.find("Update firmware").disabled).toBe(false);
    await view.unmount();
  });

  test("unsaved edits block flashing, and only the wait for BOOTSEL can be cancelled", async () => {
    const view = await mount((updates) => <FirmwarePanel updates={updates} target={connected} />, "unsaved");
    expect(view.find("Update firmware").disabled).toBe(true);
    await view.progress("waiting");
    expect(view.container.querySelector("dialog")!.textContent).toContain("BOOTSEL");
    await act(async () => view.find("Cancel", "dialog button").click());
    expect(view.container.querySelector("dialog")).toBeNull();
    await view.progress("writing");
    expect(view.container.querySelector("dialog button")).toBeNull();
    await view.unmount();
  });

  test("manual checks work when the schedule is off and never start an installation", async () => {
    const settings = { updateChecks: false, autoInstall: false, updateIntervalDays: 7 } as DesktopSettings;
    const patches: Partial<DesktopSettings>[] = [];
    const view = await mount((updates) => (
      <DesktopUpdates updates={updates} desktop={{ settings, available: true, update: (p) => patches.push(p), previewFlyout: () => {} }} />
    ));
    const select = view.container.querySelector("select")!;
    expect(select.disabled).toBe(false);
    expect(select.value).toBe("0");
    expect(select.options[0].textContent).toBe("Off");
    expect([...select.options].map((el) => el.value)).toEqual(["0", "1", "3", "7", "14", "30"]);
    expect(view.container.querySelectorAll('[role="switch"]')).toHaveLength(1);
    for (const value of ["3", "0"]) {
      await act(async () => { select.value = value; select.dispatchEvent(new Event("change", { bubbles: true })); });
    }
    expect(patches).toEqual([{ updateChecks: true, updateIntervalDays: 3 }, { updateChecks: false, autoInstall: false }]);
    await act(async () => view.find("Check for updates").click());
    expect(view.container.textContent).toContain("1.4.1");
    expect(view.find("Download update").disabled).toBe(false);
    expect(view.downloads).toEqual([]);
    expect(view.restarts).toEqual([]);
    expect(view.container.querySelector("dialog")).toBeNull();
    await act(async () => view.find("Download update").click());
    expect(view.downloads).toEqual(["1.4.1"]);
    expect(view.restarts).toEqual([]);
    expect(view.container.textContent).toContain("Version 1.4.1 is ready");
    expect(view.container.querySelector("dialog")).toBeNull();
    await act(async () => view.find("Restart now").click());
    expect(view.restarts).toEqual(["1.4.1"]);
    expect(view.downloads).toHaveLength(1);
    expect(view.find("Restart now").disabled).toBe(true);
    expect(view.container.querySelector("dialog")).toBeNull();
    await view.unmount();
  });

  test("a background download stays inline and cannot restart over unsaved edits", async () => {
    const settings = { updateChecks: true, autoInstall: true, updateIntervalDays: 3 } as DesktopSettings;
    const view = await mount((updates) => (
      <DesktopUpdates updates={updates} desktop={{ settings, available: true, update: () => {}, previewFlyout: () => {} }} />
    ), "unsaved");
    expect(view.container.querySelector("select")!.value).toBe("3");
    await view.desktopProgress("downloading");
    expect(view.find("Check for updates").disabled).toBe(true);
    expect(view.find("Download update").disabled).toBe(true);
    expect(view.find("Restart now")).toBeUndefined();
    expect(view.container.querySelector("dialog")).toBeNull();
    await view.desktopProgress("ready");
    expect(view.find("Restart now").disabled).toBe(true);
    await act(async () => view.find("Restart now").click());
    expect(view.restarts).toEqual([]);
    await view.desktopProgress("installing");
    expect(view.container.querySelector("dialog")).toBeNull();
    await view.unmount();
  });
});
