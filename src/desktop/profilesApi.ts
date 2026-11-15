import { invoke } from "@tauri-apps/api/core";
import type { DesktopSettings } from "./api";

/**
 * Per-game profiles: typed wrappers for the desktop backend. Command and event
 * names are the contract with src-tauri/src/commands.rs and
 * src-tauri/src/profiles/ (store.rs: document, engine.rs: state). Listen to the
 * events with `onDesktopEvent` from ./api.
 *
 * How it behaves (Rust side):
 * - Identity follows *running*: the first enabled profile (list order) whose
 *   identity is not "native" and one of whose executables is running. It is an
 *   override only if it differs from the physical controller. After the last
 *   matching process exits it is held for `exitGraceSeconds`. Window focus
 *   never changes the identity (every change re-enumerates the USB device).
 * - Mapping (remap / shortcuts) follows the *foreground* window's process once
 *   it has been stable for ~800 ms. A part the foreground profile leaves `null`
 *   is cleared on the dongle, so its stored (global) table applies.
 * - Nothing is sent to firmware without the extended status (status version
 *   >= 1): `state.firmware` is then "unsupported".
 * - Flap breaker: an override that is lost while its game is still running is
 *   re-applied at most twice within five minutes; if it is lost again, identity
 *   switching is suspended (mapping keeps working) until
 *   `resumeProfileIdentity()`, un-pausing, or an app restart. Starting a game
 *   again is not counted.
 * - The webview cannot send runtime commands itself; these are the only entry
 *   points.
 */

/** Emitted with a {@link ProfileEngineState} whenever the engine state changes. */
export const EVENT_PROFILES_STATE = "ds5://profiles-state";
/** Emitted with the saved {@link ProfileConfig} after `setProfileConfig` succeeded. */
export const EVENT_PROFILES_CONFIG = "ds5://profiles-config";

export const PROFILE_SCHEMA_VERSION = 1;
export const REMAP_LENGTH = 28;
/** Highest remap target value (the firmware's "unmapped"). */
export const REMAP_TARGET_MAX = 27;
export const SHORTCUT_SLOTS = 9;
export const SHORTCUT_SLOT_BYTES = 7;
export const MAX_PROFILES = 256;
export const MAX_EXECUTABLES_PER_PROFILE = 64;
export const MAX_PROFILE_ID_LENGTH = 64;
export const MAX_PROFILE_NAME_LENGTH = 128;
export const MAX_EXIT_GRACE_SECONDS = 600;
export const DEFAULT_EXIT_GRACE_SECONDS = 10;

/** Model the PC sees while the profile's game runs. "native": no override. */
export type ProfileIdentity = "native" | "dualsense" | "dualsenseEdge";

export interface GameProfile {
  /** Unique, non-empty, at most 64 characters (trimmed on save). */
  id: string;
  /** Non-empty, at most 128 characters (trimmed on save). */
  name: string;
  enabled: boolean;
  /**
   * Executable file names ("eldenring.exe", matched case-insensitively, no
   * implicit ".exe") or full paths (anything with "\" or "/", matched as that
   * exact file). Trimmed, empty entries dropped, duplicates removed on save.
   */
  executables: string[];
  identity: ProfileIdentity;
  /** 28 remap targets (report 0xFA layout, each 0..27), or null for the stored table. */
  remap: number[] | null;
  /** 9 slots x 7 bytes (report 0xFB layout), or null for the stored slots. */
  shortcuts: number[][] | null;
}

export interface ProfileConfig {
  /** Schema version; send {@link PROFILE_SCHEMA_VERSION}. */
  version: number;
  /** Master switch for per-game switching. */
  enabled: boolean;
  /** How long an identity override outlives the game's last process (0..600). */
  exitGraceSeconds: number;
  /** Priority order: the first matching profile wins. */
  profiles: GameProfile[];
}

export type FirmwareSupport = "unknown" | "supported" | "unsupported";

export type SuspendReason = "identityFlapping";

export interface OverlayParts {
  /** Identity override ("dualsense" | "dualsenseEdge"), or null for none. */
  identity: Exclude<ProfileIdentity, "native"> | null;
  remap: boolean;
  shortcuts: boolean;
}

export interface ProfileEngineState {
  /** `ProfileConfig.enabled`. */
  enabled: boolean;
  /** Master pause (tray item / `setProfilesPaused`); persisted in the desktop settings. */
  paused: boolean;
  /** Identity switching stopped by the flap breaker; null when running normally. */
  suspended: SuspendReason | null;
  /** "unknown" while no dongle / no status; "unsupported" for firmware without the runtime profile. */
  firmware: FirmwareSupport;
  devicePresent: boolean;
  /** Physical controller model, when the firmware reports a connected controller. */
  controller: Exclude<ProfileIdentity, "native"> | null;
  /** Profile the identity follows (its game running, or within the exit grace). */
  identityProfileId: string | null;
  identityProfileName: string | null;
  /** The identity profile's processes exited; held for the exit grace. */
  identityLingering: boolean;
  /** Profile the mapping follows (foreground). */
  mappingProfileId: string | null;
  mappingProfileName: string | null;
  /** Debounced foreground executable (lower case), while any profile has a mapping. */
  foreground: string | null;
  /** What the engine wants on the dongle. */
  desired: OverlayParts;
  /** What the dongle reports (or what was written since its last status). */
  applied: OverlayParts;
}

/** A process with a visible top-level window, for "add from running apps". */
export interface RunningApp {
  /** File name in its original case, e.g. "EldenRing.exe". */
  exeName: string;
  /** Full image path, or null when the process could not be opened (protected / elevated). */
  path: string | null;
  /** Title of its first visible window. */
  title: string;
}

/** Desktop settings fields added for per-game profiles (on top of `DesktopSettings`). */
export interface ProfileDesktopSettings {
  /** Flyouts for profile activated / deactivated / switching suspended. Default true. */
  notifyProfileSwitch: boolean;
  /** Master pause. Default false. */
  profilesPaused: boolean;
}

export type DesktopSettingsWithProfiles = DesktopSettings & ProfileDesktopSettings;

/**
 * New optional `ShellStrings` fields (send them with `setShellStrings`; English
 * is used for any that are missing). `{name}` and `{model}` are placeholders.
 */
export interface ProfileShellStrings {
  /** Tray check item. "Pause per-game switching" */
  trayPauseProfiles: string;
  /** Tray status line, nothing active. "No game profile active" */
  trayProfileNone: string;
  /** "Profile: {name}" */
  trayProfileActive: string;
  /** "Profile: {name} (as {model})"; {model} is modelDualSense / modelDualSenseEdge. */
  trayProfileEmulating: string;
  /** "Per-game switching paused" */
  trayProfilePaused: string;
  /** ProfileConfig.enabled is false. "Per-game switching off" */
  trayProfileDisabled: string;
  /** Flap breaker tripped. "Model switching suspended (switched too often)" */
  trayProfileSuspended: string;
  /** Firmware without runtime-profile support. "Per-game profiles need newer dongle firmware" */
  trayProfileUnsupported: string;
}

/**
 * New `FlyoutPayload.kind` values. Their payloads also carry `profileName`
 * (string | null) and `emulatedModel` ("dualsense" | "dualsense-edge" | null,
 * null for a mapping-only profile). Shown only while `notifyProfileSwitch` is on.
 * - profileActivated: a profile took effect (identity override, or a mapping
 *   profile that differs from the last one announced).
 * - profileDeactivated: an identity override ended (exit grace over, paused).
 * - profileSwitchingSuspended: the flap breaker stopped identity switching.
 */
export type ProfileFlyoutKind = "profileActivated" | "profileDeactivated" | "profileSwitchingSuspended";

export interface ProfileFlyoutFields {
  profileName: string | null;
  emulatedModel: "dualsense" | "dualsense-edge" | null;
}

export const profilesApi = {
  /** The stored document (validated and normalised). */
  getConfig: () => invoke<ProfileConfig>("get_profile_config"),
  /**
   * Validates and saves the whole document; resolves with the normalised
   * result. Rejects with a message naming every bad entry, e.g.
   * `profiles[2] ("Elden Ring"): remap[5] = 30 exceeds 27`; the stored
   * document is then unchanged.
   */
  setConfig: (config: ProfileConfig) => invoke<ProfileConfig>("set_profile_config", { config }),
  /** Current engine state; later changes arrive as {@link EVENT_PROFILES_STATE}. */
  getState: () => invoke<ProfileEngineState>("get_profile_state"),
  /**
   * Pauses / resumes per-game switching (same as the tray item). Pausing
   * clears the dongle's overlay; un-pausing also lifts a flap suspension.
   * Resolves with the saved desktop settings; the engine state follows by event.
   */
  setPaused: (paused: boolean) => invoke<DesktopSettingsWithProfiles>("set_profiles_paused", { paused }),
  /** Re-enables identity switching after a flap suspension. */
  resumeIdentity: () => invoke<void>("resume_profile_identity"),
  /** Processes with a visible top-level window, deduplicated, this app excluded, sorted by name. */
  listRunningApps: () => invoke<RunningApp[]>("list_running_apps"),
  /**
   * Native "open file" dialog filtered to .exe. Resolves with the full path,
   * or null when cancelled. `title` / `filterName` are the dialog's (translated) texts.
   */
  pickExecutable: (title?: string, filterName?: string) =>
    invoke<string | null>("pick_executable", { title: title ?? null, filterName: filterName ?? null }),
};
