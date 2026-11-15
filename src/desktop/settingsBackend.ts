import { EVENT_SETTINGS_CHANGED, desktopApi, onDesktopEvent, type DesktopSettings } from "./api";

/** Where the desktop-only settings live; the dev mock swaps in an in-memory one. */
export interface DesktopSettingsBackend {
  get(): Promise<DesktopSettings>;
  /**
   * Changes only the fields in `patch` and resolves with all settings. A
   * partial write cannot undo a change made elsewhere meanwhile (the tray's
   * pause item, autostart).
   */
  set(patch: Partial<DesktopSettings>): Promise<DesktopSettings>;
  /** The tray can change autostart and the profile pause too. */
  subscribe(listener: (settings: DesktopSettings) => void): () => void;
  previewFlyout(): Promise<void>;
}

export const tauriSettingsBackend: DesktopSettingsBackend = {
  get: desktopApi.getSettings,
  set: desktopApi.setSettings,
  subscribe: (listener) => onDesktopEvent<DesktopSettings>(EVENT_SETTINGS_CHANGED, listener),
  previewFlyout: desktopApi.previewFlyout,
};
