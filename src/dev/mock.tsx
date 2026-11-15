/**
 * Development-only fake dongle. Loaded from main.tsx behind
 * `import.meta.env.DEV`, so a production build cannot contain or enable it.
 *
 * Turn on: open the dev server with `?mock` (or `?mock=<scenario id>`; add
 * `&shell=web` for the browser flow). The choice is remembered in
 * localStorage; `?mock=off` turns it off. In `bun tauri dev`, run
 * `localStorage.setItem("ds5-mock", "ds-80")` in the dev tools and reload.
 */
import type { AppEnvironment } from "@/App";
import type { DesktopSettings } from "@/desktop/api";
import type { DesktopSettingsBackend } from "@/desktop/settingsBackend";
import type { DeviceSource, DeviceSourceHandlers } from "@/device/sources";
import { toast } from "@/ui/toast";
import { DevPanel } from "./DevPanel";
import { MockTransport, createMockDongleState, type MockDongleState } from "./mockFirmware";
import { findScenario, type Scenario } from "./scenarios";

const MOCK_KEY = "ds5-mock";
const SHELL_KEY = "ds5-mock-shell";

export class MockController {
  scenario: Scenario;
  readonly state: MockDongleState = createMockDongleState();
  private handlers: DeviceSourceHandlers | null = null;
  private transport: MockTransport | null = null;
  private readonly listeners = new Set<() => void>();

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

  attach() {
    if (!this.handlers || !this.scenario.connected) {
      return;
    }
    this.transport?.markClosed();
    this.transport = new MockTransport(this.scenario.productId, this.scenario, this.state, {
      onReconnect: () => this.simulateReconnect(),
    });
    this.handlers.attach({ transport: this.transport, status: this.shell === "desktop" ? this.scenario.status : null });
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
      this.handlers?.status(this.scenario.status);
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

  press(buttons: number[]) {
    this.transport?.press(buttons);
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

function mockSettingsBackend(): DesktopSettingsBackend {
  let settings: DesktopSettings = {
    autostart: true,
    startMinimized: true,
    closeToTray: true,
    notifyConnected: true,
    notifyDisconnected: true,
    notifyLowBattery: true,
    notifyChargeComplete: false,
  };
  const listeners = new Set<(value: DesktopSettings) => void>();
  return {
    get: async () => settings,
    set: async (next) => {
      settings = { ...next };
      listeners.forEach((listener) => listener(settings));
      return settings;
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    previewFlyout: async () => {
      toast("Mock: the desktop app would show a notification now.");
    },
  };
}

/** The mock environment, or null when mock mode is off. */
export function setupMock(): AppEnvironment | null {
  const params = new URLSearchParams(window.location.search);
  const requested = params.get("mock");
  if (requested === "off") {
    localStorage.removeItem(MOCK_KEY);
    localStorage.removeItem(SHELL_KEY);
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
  return {
    source: mockSource(controller),
    settingsBackend: shell === "desktop" ? mockSettingsBackend() : null,
    devTools: <DevPanel controller={controller} />,
  };
}

export const MOCK_STORAGE_KEYS = { scenario: MOCK_KEY, shell: SHELL_KEY };
