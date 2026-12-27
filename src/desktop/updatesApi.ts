import { Channel, invoke } from "@tauri-apps/api/core";
import { onDesktopEvent } from "./api";

export interface DesktopUpgrade {
  from: string | null;
  to: string;
}

export interface DesktopUpdate {
  upgrade?: DesktopUpgrade | null;
  latest: string | null;
  available: boolean;
  lastChecked: number | null;
  phase: "idle" | "checking" | "downloading" | "ready" | "installing" | "error";
  error: string | null;
}

export type FirmwareChannel = "fixed" | "original";
export type Board = "picoW" | "pico2W" | "waveshare";

export interface FirmwareTarget {
  deviceId: string | null;
  version: string | null;
  channel: FirmwareChannel | null;
  board: Board | null;
  canReboot: boolean;
  bootloader: "rp2040" | "rp2350" | null;
}

export interface FirmwareRelease {
  version: string;
  boards: Board[];
}

export interface FirmwareInstall {
  deviceId: string;
  version: string;
  channel: FirmwareChannel;
  board: Board;
}

export interface FirmwareProgress {
  phase: "idle" | "downloading" | "rebooting" | "waiting" | "writing" | "written" | "error" | "cancelled";
  error: string | null;
}

export function flashing(progress: FirmwareProgress | null): boolean {
  return !!progress && ["downloading", "rebooting", "waiting", "writing"].includes(progress.phase);
}

/** Only pass release identifiers. Rust selects the asset, verifies it and locates the device. */
export const tauriUpdates = {
  desktopStatus: () => invoke<DesktopUpdate>("desktop_update_status"),
  acknowledgeDesktop: () => invoke<void>("acknowledge_desktop_update"),
  checkDesktop: () => invoke<DesktopUpdate>("check_desktop_update"),
  downloadDesktop: (version: string) => invoke<DesktopUpdate>("download_desktop_update", { version }),
  installDesktop: (version: string) => invoke<void>("install_desktop_update", { version }),
  subscribeDesktop: (fn: (status: DesktopUpdate) => void) => onDesktopEvent("ds5://desktop-update", fn),
  target: () => invoke<FirmwareTarget>("firmware_target"),
  checkFirmware: (channel: FirmwareChannel, onHistory: (notes: string | null) => void) => {
    const history = new Channel<string | null>();
    history.onmessage = onHistory;
    return invoke<FirmwareRelease>("check_firmware_update", { channel, history });
  },
  installFirmware: (target: FirmwareInstall) => invoke<void>("install_firmware", { ...target }),
  cancelFirmware: () => invoke<void>("cancel_firmware_update"),
  firmwareProgress: () => invoke<FirmwareProgress>("firmware_progress"),
  subscribeFirmware: (fn: (status: FirmwareProgress) => void) => onDesktopEvent("ds5://firmware-update", fn),
};

export type UpdatesBackend = typeof tauriUpdates;

export function updateErrorKey(error: unknown): string {
  const code = String(error);
  const known = [
    "network", "release", "integrity", "busy", "changed", "incompatible", "ambiguous",
    "timeout", "write", "install", "cancelled", "unavailable",
  ];
  return `updates.errors.${known.includes(code) ? code : "unknown"}`;
}
