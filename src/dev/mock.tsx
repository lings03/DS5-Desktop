/**
 * Development-only fake dongle. Loaded from main.tsx behind
 * `import.meta.env.DEV`, so a production build cannot contain or enable it.
 *
 * Turn on: open the dev server with `?mock` (or `?mock=<scenario id>`; add
 * `&shell=web` for the browser flow). The choice is remembered in
 * localStorage; `?mock=off` turns it off. `&profiles=<scenario id>` picks a game
 * profile scenario (dev/mockProfiles.ts), which also picks a fitting controller. In `bun tauri dev`, run
 * `localStorage.setItem("ds5-mock", "ds-80")` in the dev tools and reload.
 */
import type { AppEnvironment } from "@/App";
import type { DesktopSettings, ManagePairing } from "@/desktop/api";
import type { DesktopSettingsBackend } from "@/desktop/settingsBackend";
import type { UpdatesBackend } from "@/desktop/updatesApi";
import type { DeviceSource, DeviceSourceHandlers } from "@/device/sources";
import { toast } from "@/ui/toast";
import { DevPanel } from "./DevPanel";
import { MockTransport, createMockDongleState, type MockDongleState } from "./mockFirmware";
import { MockProfiles, PROFILE_SCENARIO_KEY, type SharedSettings } from "./mockProfiles";
import { findScenario, type Scenario } from "./scenarios";

const MOCK_KEY = "ds5-mock";
const SHELL_KEY = "ds5-mock-shell";

export class MockController {
  scenario: Scenario;
  readonly state: MockDongleState = createMockDongleState();
  private handlers: DeviceSourceHandlers | null = null;
  private transport: MockTransport | null = null;
  private readonly active = [0x02, 0x31, 0x55, 0xbc, 0x0d, 0x47];
  private saved = [[0x02, 0x48, 0x32, 0xad, 0xd3, 0x81], this.active, [0x02, 0xc7, 0xed, 0xb8, 0x25, 0x60]];
  private readonly listeners = new Set<() => void>();
  /** The remap table a profile overlay applies, set by the profile mock. */
  overlayRemap: () => readonly number[] | null = () => null;

  constructor(
    scenarioId: string,
    readonly shell: "desktop" | "web",
  ) {
    this.scenario = findScenario(scenarioId);
  }

  get connected() {
    return this.transport !== null;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private changed() {
    this.listeners.forEach((listener) => listener());
  }

  start(handlers: DeviceSourceHandlers) {
    this.handlers = handlers;
    // The browser flow starts unconnected, like a first visit.
    if (this.scenario.connected && this.shell === "desktop") {
      this.attach();
    }
    return () => {
      this.handlers = null;
      this.transport?.markClosed();
      this.transport = null;
    };
  }

  private desktopStatus() {
    const status = this.scenario.status;
    if (!status?.link) return status;
    const colorCode = status.link.emulated ? undefined : status.link.realEdge ? "00" : "14";
    return { ...status, pairings: { capacity: 4, active: this.active, saved: this.saved, busy: false, colorCode } };
  }

  private managePairing: ManagePairing = async (action, address) => {
    if (this.state.failNextWrite) {
      this.state.failNextWrite = false;
      throw new Error("pairingFailed");
    }
    if (action !== "disconnect") this.saved = this.saved.filter((item) => item !== address);
    if (action === "remove") {
      this.handlers?.status(this.desktopStatus()!);
    } else {
      const current = this.transport;
      window.setTimeout(() => { if (current === this.transport) this.detach(false); }, 300);
    }
  };

  attach() {
    if (!this.handlers || !this.scenario.connected) {
      return;
    }
    this.transport?.markClosed();
    this.transport = new MockTransport(this.scenario.productId, this.scenario, this.state, {
      onReconnect: () => this.simulateReconnect(),
    });
    this.handlers.attach({
      transport: this.transport,
      status: this.shell === "desktop" ? this.desktopStatus() : null,
      managePairing: this.shell === "desktop" ? this.managePairing : undefined,
    });
    this.changed();
  }

  detach(expected: boolean) {
    if (!this.transport) {
      return;
    }
    this.transport.markClosed();
    this.transport = null;
    this.handlers?.detach(expected);
    this.changed();
  }

  setScenario(id: string) {
    const previous = this.scenario;
    this.scenario = findScenario(id);
    localStorage.setItem(MOCK_KEY, this.scenario.id);
    const sameDevice =
      previous.connected &&
      this.scenario.connected &&
      previous.productId === this.scenario.productId &&
      previous.firmware === this.scenario.firmware;
    if (sameDevice && this.transport && this.scenario.status && this.shell === "desktop") {
      // Same dongle, new status: like the backend's status event.
      this.handlers?.status(this.desktopStatus()!);
    } else {
      const wasConnected = this.connected;
      this.detach(false);
      if (this.shell === "desktop" || wasConnected) {
        this.attach();
      }
    }
    this.changed();
  }

  simulateReconnect() {
    window.setTimeout(() => this.detach(true), 120);
    window.setTimeout(() => this.attach(), 1400);
  }

  /** Like the firmware: the report carries what each held button is mapped to. */
  press(buttons: number[]) {
    const table = this.overlayRemap() ?? this.state.remap;
    const sent = [...new Set(buttons.map((button) => table[button] ?? button))].filter((button) => button !== 27);
    this.transport?.press(sent);
  }

  failNextWrite() {
    this.state.failNextWrite = true;
    this.changed();
  }
}

function mockSource(controller: MockController): DeviceSource {
  return {
    shell: controller.shell,
    supported: true,
    pollsStatus: controller.shell === "web",
    start: (handlers) => controller.start(handlers),
    request:
      controller.shell === "web"
        ? async () => {
            await new Promise((resolve) => setTimeout(resolve, 300));
            controller.attach();
          }
        : undefined,
  };
}

function mockSettingsBackend(): DesktopSettingsBackend & { shared: SharedSettings } {
  let settings: DesktopSettings = {
    autostart: true,
    startMinimized: true,
    closeToTray: true,
    notifyConnected: true,
    notifyDisconnected: true,
    notifyLowBattery: true,
    notifyChargeComplete: false,
    notifyProfileSwitch: true,
    profilesPaused: false,
    updateChecks: false,
    autoInstall: false,
    updateIntervalDays: 7,
  };
  const listeners = new Set<(value: DesktopSettings) => void>();
  const patch = (next: Partial<DesktopSettings>) => {
    settings = { ...settings, ...next };
    if (!settings.updateChecks) settings.autoInstall = false;
    listeners.forEach((listener) => listener(settings));
    return settings;
  };
  return {
    shared: { get: () => settings, patch },
    get: async () => settings,
    set: async (next) => patch(next),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    previewFlyout: async () => {
      toast("Mock: the desktop app would show a notification now.");
    },
  };
}

/** Show update choices without touching GitHub, USB drives or local executables. */
function mockUpdates(controller: MockController): UpdatesBackend {
  const noEvents = () => () => {};
  const unavailable = async () => { throw "unavailable"; };
  const from = new URLSearchParams(window.location.search).get("updatedFrom");
  let upgrade = from && __APP_VERSION__ ? { from, to: __APP_VERSION__ } : null;
  return {
    desktopStatus: async () => ({ latest: null, available: false, phase: "idle", lastChecked: null, error: null, upgrade }),
    acknowledgeDesktop: async () => { upgrade = null; },
    checkDesktop: async () => ({ latest: "2.0.0", available: true, phase: "idle", lastChecked: Date.now(), error: null }),
    downloadDesktop: async (version) => ({ latest: version, available: true, phase: "ready", lastChecked: Date.now(), error: null }),
    installDesktop: unavailable,
    subscribeDesktop: noEvents,
    target: async () => {
      const { connected, scenario } = controller;
      const legacy = scenario.legacyConfig;
      return {
        deviceId: connected ? scenario.id : null,
        version: connected ? scenario.firmware : null,
        board: connected && !legacy ? "pico2W" : null,
        channel: connected ? legacy ? "original" : "fixed" : null,
        canReboot: connected && !legacy,
        bootloader: null,
      };
    },
    checkFirmware: async (channel, onHistory) => {
      const version = channel === "fixed" ? __SUPPORTED_FIRMWARE__ : "v0.8.0";
      onHistory(channel === "fixed" ? [
        "<!-- lang=zh -->", `## ${version}`,
        "- **新增** 手柄灯条可用红、黄、蓝、绿四档显示电量，游戏仍可接管灯光。",
        "- **新增** 可在 Desktop 查看已配对的手柄，单独断开连接或解除配对。",
        "- **新增** 可单独调低手柄内置扬声器的音量，不影响耳机和振动（Pico W 除外）。",
        "<!-- lang=en -->", `## ${version}`,
        "- **New** Show battery level on the light bar.",
        "- **New** Manage paired controllers and adjust speaker volume.",
      ].join("\n") : null);
      return { version, boards: ["picoW", "pico2W", "waveshare"] };
    },
    installFirmware: unavailable,
    cancelFirmware: unavailable,
    firmwareProgress: async () => ({ phase: "idle", error: null }),
    subscribeFirmware: noEvents,
  };
}

/** The mock environment, or null when mock mode is off. */
export function setupMock(): AppEnvironment | null {
  const params = new URLSearchParams(window.location.search);
  const requested = params.get("mock");
  if (requested === "off") {
    localStorage.removeItem(MOCK_KEY);
    localStorage.removeItem(SHELL_KEY);
    localStorage.removeItem(PROFILE_SCENARIO_KEY);
    return null;
  }
  if (requested !== null) {
    localStorage.setItem(MOCK_KEY, requested || "ds-80");
  }
  const shellParam = params.get("shell");
  if (shellParam === "web" || shellParam === "desktop") {
    localStorage.setItem(SHELL_KEY, shellParam);
  }
  const scenario = localStorage.getItem(MOCK_KEY);
  if (!scenario) {
    return null;
  }
  const shell = localStorage.getItem(SHELL_KEY) === "web" ? "web" : "desktop";
  const controller = new MockController(scenario, shell);
  const settings = mockSettingsBackend();
  const profilesParam = params.get("profiles");
  if (profilesParam) {
    localStorage.setItem(PROFILE_SCENARIO_KEY, profilesParam);
  }
  // The browser flow has no profiles (they need the desktop app), like production.
  const profiles =
    shell === "desktop" ? new MockProfiles(localStorage.getItem(PROFILE_SCENARIO_KEY), controller, settings.shared) : null;
  if (profiles) {
    controller.overlayRemap = () => profiles.overlayRemap();
    if (profiles.scenario.device && profilesParam) {
      controller.setScenario(profiles.scenario.device);
    }
  }
  return {
    source: mockSource(controller),
    settingsBackend: shell === "desktop" ? settings : null,
    updatesBackend: shell === "desktop" ? mockUpdates(controller) : null,
    profilesBackend: profiles?.backend() ?? null,
    devTools: <DevPanel controller={controller} profiles={profiles} />,
  };
}

export const MOCK_STORAGE_KEYS = { scenario: MOCK_KEY, shell: SHELL_KEY, profiles: PROFILE_SCENARIO_KEY };
