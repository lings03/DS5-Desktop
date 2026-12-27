import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DongleStatus } from "../protocol/status";
import type { ProfileFlyoutFields, ProfileFlyoutKind, ProfileShellStrings } from "./profilesApi";

/**
 * Typed wrappers for the desktop backend (src-tauri). Command and event names
 * are the contract with the Rust side; keep them in sync with
 * src-tauri/src/commands.rs and src-tauri/src/device/mod.rs.
 */

export const EVENT_DEVICE_CONNECTED = "ds5://device-connected";
export const EVENT_DEVICE_DISCONNECTED = "ds5://device-disconnected";
export const EVENT_STATUS = "ds5://status";
export const EVENT_INPUT_REPORT = "ds5://input-report";
export const EVENT_FLYOUT_SHOW = "ds5://flyout-show";
export const EVENT_SETTINGS_CHANGED = "ds5://settings-changed";

export interface DesktopDeviceInfo {
  session: number;
  productId: number;
  productName: string;
  firmwareVersion: string;
  /** Status read right after verification, when the dongle answered. */
  status: DongleStatus | null;
}

export type PairingAction = "disconnect" | "remove" | "unpair";
export type ManagePairing = (action: PairingAction, address: number[]) => Promise<void>;

export interface DeviceDisconnectedPayload {
  /** The disconnect followed a reconnect / identity command we sent. */
  expected: boolean;
}

export interface InputReportPayload {
  reportId: number;
  data: number[];
}

export interface DesktopSettings {
  autostart: boolean;
  startMinimized: boolean;
  closeToTray: boolean;
  notifyConnected: boolean;
  notifyDisconnected: boolean;
  notifyLowBattery: boolean;
  notifyChargeComplete: boolean;
  /** Flyouts for game profile activated / deactivated / switching suspended. */
  notifyProfileSwitch: boolean;
  /** Master pause for per-game switching (also in the tray menu). */
  profilesPaused: boolean;
  updateChecks: boolean;
  autoInstall: boolean;
  updateIntervalDays: number;
}

/** Translated strings the Rust side needs for the tray menu and tooltip. */
export interface ShellStrings extends Partial<ProfileShellStrings> {
  appName: string;
  trayOpen: string;
  trayQuit: string;
  trayAutostart: string;
  trayNoController: string;
  modelDualSense: string;
  modelDualSenseEdge: string;
  charging: string;
  full: string;
}

export type FlyoutKind =
  | "connected"
  | "disconnected"
  | "batteryLow"
  | "batteryCritical"
  | "chargeComplete"
  | ProfileFlyoutKind;

export interface FlyoutPayload extends Partial<ProfileFlyoutFields> {
  kind: FlyoutKind;
  /** Physical controller model, when known. */
  model: "dualsense" | "dualsense-edge" | null;
  /** Model the PC sees, when it differs from the physical one. */
  presentedModel: "dualsense" | "dualsense-edge" | null;
  batteryPercent: number | null;
  charging: boolean;
}

export const desktopApi = {
  deviceInfo: () => invoke<DesktopDeviceInfo | null>("device_info"),
  deviceStatus: () => invoke<DongleStatus | null>("device_status"),
  managePairing: (session: number, action: PairingAction, address: number[]) =>
    invoke<void>("manage_pairing", { session, action, address }),
  getFeature: (reportId: number) => invoke<number[]>("get_feature", { reportId }),
  setFeature: (reportId: number, data: number[]) => invoke<void>("set_feature", { reportId, data }),
  startInputReports: () => invoke<void>("start_input_reports"),
  stopInputReports: () => invoke<void>("stop_input_reports"),
  getSettings: () => invoke<DesktopSettings>("get_desktop_settings"),
  /** Merges `patch` into the stored settings (fields left out keep their value). */
  setSettings: (patch: Partial<DesktopSettings>) => invoke<DesktopSettings>("set_desktop_settings", { settings: patch }),
  setShellStrings: (strings: ShellStrings) => invoke<void>("set_shell_strings", { strings }),
  previewFlyout: () => invoke<void>("preview_flyout"),
  flyoutPending: () => invoke<FlyoutPayload | null>("flyout_pending"),
  flyoutReady: (height: number) => invoke<void>("flyout_ready", { height }),
  flyoutDismissed: () => invoke<void>("flyout_dismissed"),
  flyoutClicked: () => invoke<void>("flyout_clicked"),
};

export function onDesktopEvent<T>(event: string, handler: (payload: T) => void): () => void {
  let disposed = false;
  let unlisten: UnlistenFn | null = null;
  void listen<T>(event, (message) => handler(message.payload)).then((fn) => {
    if (disposed) {
      fn();
    } else {
      unlisten = fn;
    }
  });

  return () => {
    disposed = true;
    unlisten?.();
  };
}
