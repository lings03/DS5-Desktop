import { EVENT_SETTINGS_CHANGED, desktopApi, onDesktopEvent, type DesktopSettings } from "./api";

/** Where the desktop-only settings live; the dev mock swaps in an in-memory one. */
export interface DesktopSettingsBackend {
  get(): Promise<DesktopSettings>;
  set(settings: DesktopSettings): Promise<DesktopSettings>;
  /** The tray can change autostart too. */
  subscribe(listener: (settings: DesktopSettings) => void): () => void;
  previewFlyout(): Promise<void>;
}

export const tauriSettingsBackend: DesktopSettingsBackend = {
  get: desktopApi.getSettings,
  set: desktopApi.setSettings,
  subscribe: (listener) => onDesktopEvent<DesktopSettings>(EVENT_SETTINGS_CHANGED, listener),
  previewFlyout: desktopApi.previewFlyout,
};
