import { onDesktopEvent } from "./api";
import {
  EVENT_PROFILES_CONFIG,
  EVENT_PROFILES_STATE,
  profilesApi,
  type ProfileConfig,
  type ProfileEngineState,
  type RunningApp,
} from "./profilesApi";

/**
 * Where game profiles live: the desktop backend, or the dev mock. The browser
 * build has none (profiles need the desktop app to watch running games).
 */
export interface ProfilesBackend {
  getConfig(): Promise<ProfileConfig>;
  /** Rejects with the backend's message (every bad entry, separated by "; "). */
  setConfig(config: ProfileConfig): Promise<ProfileConfig>;
  getState(): Promise<ProfileEngineState>;
  setPaused(paused: boolean): Promise<void>;
  resumeIdentity(): Promise<void>;
  listRunningApps(): Promise<RunningApp[]>;
  pickExecutable(title?: string, filterName?: string): Promise<string | null>;
  subscribeState(listener: (state: ProfileEngineState) => void): () => void;
  subscribeConfig(listener: (config: ProfileConfig) => void): () => void;
}

export const tauriProfilesBackend: ProfilesBackend = {
  getConfig: profilesApi.getConfig,
  setConfig: profilesApi.setConfig,
  getState: profilesApi.getState,
  setPaused: async (paused) => {
    await profilesApi.setPaused(paused);
  },
  resumeIdentity: profilesApi.resumeIdentity,
  listRunningApps: profilesApi.listRunningApps,
  pickExecutable: profilesApi.pickExecutable,
  subscribeState: (listener) => onDesktopEvent<ProfileEngineState>(EVENT_PROFILES_STATE, listener),
  subscribeConfig: (listener) => onDesktopEvent<ProfileConfig>(EVENT_PROFILES_CONFIG, listener),
};
