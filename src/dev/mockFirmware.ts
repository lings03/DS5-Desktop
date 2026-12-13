import {
  CONFIG_BODY_MIN_SIZE,
  CONFIG_BODY_SIZE,
  DEFAULT_CONFIG,
  decodeConfigBody,
  encodeConfigBody,
  type ConfigBody,
} from "@/protocol/config";
import {
  BUTTON_REMAP_COUNT,
  REMAP_REPORT_SIZE,
  REPORT_BUTTON_REMAP,
  REPORT_BUTTON_SHORTCUT,
  SHORTCUT_ACTION_CONSUMER,
  SHORTCUT_ACTION_KEYBOARD,
  SHORTCUT_TRIGGER_DOUBLE_TAP,
  SHORTCUT_TRIGGER_TAP,
  createDefaultShortcutSlots,
  decodeButtonRemap,
  decodeShortcutSlots,
  encodeButtonRemap,
  encodeShortcutSlots,
  type ShortcutSlot,
} from "@/protocol/buttons";
import { STATE_REPORT_ID } from "@/protocol/controllerState";
import { identityRemap } from "@/editors/remap/remapModel";
import type { Ds5Transport, InputReportListener } from "@/protocol/transport";
import { encodeStatusReport, type Scenario } from "./scenarios";

/** State that outlives a (mock) reconnect, like the dongle's flash. */
export interface MockDongleState {
  ram: ConfigBody;
  flash: ConfigBody;
  remap: number[];
  shortcuts: ShortcutSlot[];
  failNextWrite: boolean;
}

export function createMockDongleState(): MockDongleState {
  const config: ConfigBody = { ...DEFAULT_CONFIG, enableKeyboard: true, statusGpioPin: 15 };
  const remap = identityRemap(REMAP_REPORT_SIZE);
  remap[25] = 9; // Left paddle → Cross
  remap[26] = 10; // Right paddle → Circle
  const shortcuts = createDefaultShortcutSlots();
  shortcuts[0] = { triggerA: 20, triggerB: 16, action: SHORTCUT_ACTION_KEYBOARD, payload: [0x08, 0x46, 0], flags: 0 };
  shortcuts[1] = { triggerA: 20, triggerB: 0, action: SHORTCUT_ACTION_CONSUMER, payload: [0xe9, 0, 0], flags: 0 };
  shortcuts[2] = { triggerA: 20, triggerB: 4, action: SHORTCUT_ACTION_CONSUMER, payload: [0xea, 0, 0], flags: 0 };
  shortcuts[3] = { triggerA: 22, triggerB: SHORTCUT_TRIGGER_DOUBLE_TAP, action: SHORTCUT_ACTION_KEYBOARD, payload: [0x08, 0x0a, 0], flags: 0 };
  shortcuts[4] = { triggerA: 17, triggerB: SHORTCUT_TRIGGER_TAP, action: SHORTCUT_ACTION_KEYBOARD, payload: [0, 0x3a, 0], flags: 0x02 };
  return { ram: { ...config }, flash: { ...config }, remap, shortcuts, failNextWrite: false };
}

const REPORT_SET_CONFIG = 0xf6;
const REPORT_GET_CONFIG = 0xf7;
const REPORT_FIRMWARE = 0xf8;
const REPORT_STATUS = 0xf9;

export interface MockTransportHooks {
  /** CMD_RECONNECT_USB: the dongle drops off the bus and comes back. */
  onReconnect(): void;
}

/**
 * A DS5Dongle at the feature-report level, so the real protocol code runs
 * against it. Writes "settle" instantly; reads return the report id first,
 * like Chromium's WebHID.
 */
export class MockTransport implements Ds5Transport {
  readonly kind = "desktop";
  readonly settlesWrites = true;
  readonly productName = "DualSense Wireless Controller";
  private closed = false;
  private readonly listeners = new Set<InputReportListener>();

  constructor(
    readonly productId: number,
    private readonly scenario: Scenario,
    private readonly state: MockDongleState,
    private readonly hooks: MockTransportHooks,
  ) {}

  get opened(): boolean {
    return !this.closed;
  }

  async open(): Promise<void> {
    if (this.closed) {
      throw new Error("deviceClosed");
    }
  }

  async close(): Promise<void> {
    this.markClosed();
  }

  markClosed() {
    this.closed = true;
    this.listeners.clear();
  }

  async receiveFeatureReport(reportId: number): Promise<DataView> {
    await this.latency();
    let payload: Uint8Array;
    switch (reportId) {
      case REPORT_GET_CONFIG: {
        payload = new Uint8Array(63);
        const body = encodeConfigBody(this.state.ram);
        payload.set(this.scenario.legacyConfig ? body.slice(0, CONFIG_BODY_MIN_SIZE) : body);
        break;
      }
      case REPORT_FIRMWARE:
        payload = new TextEncoder().encode(this.scenario.firmware);
        break;
      case REPORT_STATUS:
        payload = encodeStatusReport(this.scenario.status);
        break;
      case REPORT_BUTTON_REMAP:
        payload = padded(encodeButtonRemap(this.scenario.legacyConfig
          ? this.state.remap.slice(0, BUTTON_REMAP_COUNT) : this.state.remap));
        break;
      case REPORT_BUTTON_SHORTCUT:
        payload = padded(encodeShortcutSlots(this.state.shortcuts));
        break;
      default:
        throw new Error(`Mock: report 0x${reportId.toString(16)} is not readable`);
    }
    const bytes = new Uint8Array(payload.length + 1);
    bytes[0] = reportId;
    bytes.set(payload, 1);
    return new DataView(bytes.buffer);
  }

  async sendFeatureReport(reportId: number, data: Uint8Array<ArrayBuffer>): Promise<void> {
    await this.latency();
    if (this.closed) {
      throw new Error("deviceClosed");
    }
    if (this.state.failNextWrite) {
      this.state.failNextWrite = false;
      throw new Error("Mock: simulated write failure (the dongle did not answer)");
    }
    if (reportId === REPORT_BUTTON_REMAP) {
      const table = decodeButtonRemap(data);
      this.state.remap = [...table, ...this.state.remap.slice(table.length)];
      return;
    }
    if (reportId === REPORT_BUTTON_SHORTCUT) {
      this.state.shortcuts = decodeShortcutSlots(data);
      return;
    }
    if (reportId !== REPORT_SET_CONFIG) {
      throw new Error(`Mock: report 0x${reportId.toString(16)} is not writable`);
    }
    switch (data[0]) {
      case 0x01: {
        const body = data.slice(1, 1 + CONFIG_BODY_SIZE);
        // Older firmware copies only the 24 bytes it knows.
        this.state.ram = decodeConfigBody(this.scenario.legacyConfig ? body.slice(0, CONFIG_BODY_MIN_SIZE) : body);
        return;
      }
      case 0x02:
        this.state.flash = { ...this.state.ram };
        return;
      case 0x03:
        this.hooks.onReconnect();
        return;
      case 0x05:
        return;
      default:
        throw new Error(`Mock: unknown command 0x${data[0].toString(16)}`);
    }
  }

  subscribeInputReports(listener: InputReportListener): () => void {
    if (this.closed) {
      return () => undefined;
    }
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /** Simulates holding `buttons` for a moment on the controller. */
  press(buttons: readonly number[]) {
    const emit = (held: readonly number[]) => {
      const view = new DataView(encodeButtons(held).buffer);
      this.listeners.forEach((listener) => listener(STATE_REPORT_ID, view));
    };
    emit(buttons);
    window.setTimeout(() => emit([]), 180);
  }

  private latency() {
    return new Promise((resolve) => window.setTimeout(resolve, 25));
  }
}

function padded(bytes: Uint8Array): Uint8Array {
  const out = new Uint8Array(63);
  out.set(bytes);
  return out;
}

/** USBGetStateData button bytes 7-9 for a set of held source buttons. */
function encodeButtons(buttons: readonly number[]): Uint8Array {
  const data = new Uint8Array(63);
  data.fill(128, 0, 4); // Both sticks centred, including on release.
  const dpad = buttons.find((button) => button <= 7);
  let face = 0;
  let shoulder = 0;
  let system = 0;
  for (const button of buttons) {
    if (button >= 8 && button <= 11) face |= 1 << (button - 8);
    else if (button >= 12 && button <= 19) shoulder |= 1 << (button - 12);
    else if (button >= 20 && button <= 22) system |= 1 << (button - 20);
    else if (button >= 23 && button <= 26) system |= 1 << (button - 19);
  }
  data[7] = (dpad ?? 8) | (face << 4);
  data[8] = shoulder;
  data[9] = system;
  return data;
}
