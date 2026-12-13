/**
 * Pure rules for editing game profiles: the draft a profile is edited in,
 * list operations, client-side checks, reading the backend's validation
 * message, and what the engine state means for one profile. No React, no
 * backend, so all of it is testable on its own.
 */
import {
  BUTTON_REMAP_COUNT,
  SHORTCUT_COUNT,
  SHORTCUT_DISABLED,
  SHORTCUT_SIZE,
  createDefaultShortcutSlots,
  createDisabledShortcut,
  isShortcutDisabled,
  type ShortcutAction,
  type ShortcutSlot,
} from "@/protocol/buttons";
import { allSlotsValid } from "@/editors/shortcuts/shortcutModel";
import { changedMappings } from "@/editors/remap/remapModel";
import {
  MAX_EXECUTABLES_PER_PROFILE,
  MAX_PROFILE_NAME_LENGTH,
  type GameProfile,
  type ProfileConfig,
  type ProfileEngineState,
  type ProfileIdentity,
} from "@/desktop/profilesApi";

// ---- Draft ------------------------------------------------------------------

/** A profile as the editor holds it: tables decoded for the existing editors. */
export interface ProfileDraft {
  id: string;
  /** Not in the saved document yet. */
  isNew: boolean;
  name: string;
  enabled: boolean;
  executables: string[];
  identity: ProfileIdentity;
  /** Custom remap table, or null for "use the global mapping". */
  remap: number[] | null;
  /** Custom shortcut slots, or null for "use the global shortcuts". */
  shortcuts: ShortcutSlot[] | null;
  /**
   * The custom tables while "use global" is selected, so switching back and
   * forth does not lose them. Never saved.
   */
  stash: { remap: number[] | null; shortcuts: ShortcutSlot[] | null };
}

export type DraftField = "name" | "enabled" | "executables" | "identity" | "remap" | "shortcuts";

/** Decodes 9 x 7 bytes without rejecting invalid slots (the editor shows their problem). */
export function slotsFromBytes(bytes: readonly (readonly number[])[]): ShortcutSlot[] {
  return Array.from({ length: SHORTCUT_COUNT }, (_, index) => {
    const slot = bytes[index];
    if (!slot || slot.length !== SHORTCUT_SIZE || slot[0] === SHORTCUT_DISABLED) {
      return createDisabledShortcut();
    }
    return {
      triggerA: slot[0],
      triggerB: slot[1],
      action: slot[2] as ShortcutAction,
      payload: [slot[3], slot[4], slot[5]],
      flags: slot[6],
    };
  });
}

/** Encodes slots as the backend stores them: 9 arrays of 7 bytes (report 0xFB layout). */
export function slotsToBytes(slots: readonly ShortcutSlot[]): number[][] {
  return Array.from({ length: SHORTCUT_COUNT }, (_, index) => {
    const slot = slots[index] ?? createDisabledShortcut();
    const normalized = isShortcutDisabled(slot) ? createDisabledShortcut() : slot;
    return [
      normalized.triggerA,
      normalized.triggerB,
      normalized.action,
      normalized.payload[0],
      normalized.payload[1],
      normalized.payload[2],
      normalized.flags,
    ];
  });
}

export function profileToDraft(profile: GameProfile): ProfileDraft {
  const remap = profile.remap ? [...profile.remap] : null;
  const shortcuts = profile.shortcuts ? slotsFromBytes(profile.shortcuts) : null;
  return {
    id: profile.id,
    isNew: false,
    name: profile.name,
    enabled: profile.enabled,
    executables: [...profile.executables],
    identity: profile.identity,
    remap,
    shortcuts,
    stash: { remap: null, shortcuts: null },
  };
}

export function draftToProfile(draft: ProfileDraft): GameProfile {
  return {
    id: draft.id,
    name: draft.name.trim(),
    enabled: draft.enabled,
    executables: draft.executables.map((entry) => entry.trim()).filter(Boolean),
    identity: draft.identity,
    remap: draft.remap ? [...draft.remap] : null,
    shortcuts: draft.shortcuts ? slotsToBytes(draft.shortcuts) : null,
  };
}

/** A new, unsaved profile. */
export function newDraft(id: string): ProfileDraft {
  return {
    id,
    isNew: true,
    name: "",
    enabled: true,
    executables: [],
    identity: "native",
    remap: null,
    shortcuts: null,
    stash: { remap: null, shortcuts: null },
  };
}

/** Fields of the draft that differ from the saved profile (every field for a new one). */
export function draftChanges(draft: ProfileDraft, saved: GameProfile | null): DraftField[] {
  const next = draftToProfile(draft);
  if (draft.isNew || !saved) {
    return ["name", "enabled", "executables", "identity", "remap", "shortcuts"];
  }
  const fields: DraftField[] = [];
  if (next.name !== saved.name) fields.push("name");
  if (next.enabled !== saved.enabled) fields.push("enabled");
  if (!sameJson(next.executables, saved.executables)) fields.push("executables");
  if (next.identity !== saved.identity) fields.push("identity");
  if (!sameJson(next.remap, saved.remap)) fields.push("remap");
  // Compared normalized: any disabled slot (0xFF first) encodes as the editor writes it.
  if (!sameJson(next.shortcuts, saved.shortcuts ? slotsToBytes(slotsFromBytes(saved.shortcuts)) : null)) {
    fields.push("shortcuts");
  }
  return fields;
}

function sameJson(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Switches the remap part between "global" (null) and "custom", keeping the custom table aside. */
export function withCustomRemap(draft: ProfileDraft, custom: boolean, start: () => readonly number[]): ProfileDraft {
  if (custom) {
    if (draft.remap) return draft;
    const table = draft.stash.remap ?? [...start()];
    return { ...draft, remap: table, stash: { ...draft.stash, remap: null } };
  }
  if (!draft.remap) return draft;
  return { ...draft, remap: null, stash: { ...draft.stash, remap: draft.remap } };
}

export function withCustomShortcuts(
  draft: ProfileDraft,
  custom: boolean,
  start: () => readonly ShortcutSlot[],
): ProfileDraft {
  if (custom) {
    if (draft.shortcuts) return draft;
    const slots = draft.stash.shortcuts ?? start().map(cloneSlot);
    return { ...draft, shortcuts: slots, stash: { ...draft.stash, shortcuts: null } };
  }
  if (!draft.shortcuts) return draft;
  return { ...draft, shortcuts: null, stash: { ...draft.stash, shortcuts: draft.shortcuts } };
}

function cloneSlot(slot: ShortcutSlot): ShortcutSlot {
  return { ...slot, payload: [...slot.payload] as [number, number, number] };
}

/** Where a new custom table starts: the global one when the dongle is connected, else empty. */
export function startingRemap(global: readonly number[] | null): number[] {
  return global && global.length >= BUTTON_REMAP_COUNT
    ? [...global]
    : Array.from({ length: BUTTON_REMAP_COUNT }, (_, index) => index);
}

export function startingShortcuts(global: readonly ShortcutSlot[] | null): ShortcutSlot[] {
  return global && global.length === SHORTCUT_COUNT ? global.map(cloneSlot) : createDefaultShortcutSlots();
}

// ---- Executables -----------------------------------------------------------------

/** "path": anything with a slash or backslash, matched as that exact file. */
export function executableKind(entry: string): "name" | "path" {
  return /[\\/]/.test(entry) ? "path" : "name";
}

export function executableFileName(entry: string): string {
  const parts = entry.trim().split(/[\\/]/);
  return parts[parts.length - 1] || entry.trim();
}

/** The backend matches names case-insensitively; paths too (Windows). */
function executableKey(entry: string): string {
  return entry.trim().replace(/\//g, "\\").toLowerCase();
}

export function hasExeExtension(entry: string): boolean {
  return /\.exe$/i.test(entry.trim());
}

/** Adds an executable unless it is empty or already listed. */
export function addExecutable(list: readonly string[], value: string): { list: string[]; added: boolean } {
  const entry = value.trim().replace(/^"(.*)"$/, "$1").trim();
  if (!entry || list.some((existing) => executableKey(existing) === executableKey(entry))) {
    return { list: [...list], added: false };
  }
  return { list: [...list, entry], added: true };
}

export function removeExecutable(list: readonly string[], index: number): string[] {
  return list.filter((_, i) => i !== index);
}

/**
 * A profile name from a window title. "Document - App" titles name the app
 * last, so that part is used; without a title, the file name without ".exe".
 */
export function nameFromTitle(title: string, exeName: string): string {
  const parts = title.split(/\s+[-–—|]\s+/).map((part) => part.trim()).filter(Boolean);
  const base = parts[parts.length - 1] || executableFileName(exeName).replace(/\.exe$/i, "");
  return base.slice(0, MAX_PROFILE_NAME_LENGTH);
}

export function filterRunningApps<T extends { exeName: string; title: string; path: string | null }>(
  apps: readonly T[],
  query: string,
): T[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...apps];
  return apps.filter(
    (app) =>
      app.exeName.toLowerCase().includes(needle) ||
      app.title.toLowerCase().includes(needle) ||
      (app.path?.toLowerCase().includes(needle) ?? false),
  );
}

// ---- Client-side checks -----------------------------------------------------------------

export interface DraftIssue {
  field: DraftField | "general";
  /** i18n key. */
  key: string;
  values?: Record<string, unknown>;
  /** The executable entry the issue is about. */
  entry?: string;
  /** Blocks saving; otherwise only a hint. */
  blocking: boolean;
}

export function checkDraft(draft: ProfileDraft): DraftIssue[] {
  const issues: DraftIssue[] = [];
  const name = draft.name.trim();
  if (!name) {
    issues.push({ field: "name", key: "profiles.issues.nameEmpty", blocking: true });
  } else if (name.length > MAX_PROFILE_NAME_LENGTH) {
    issues.push({ field: "name", key: "profiles.issues.nameTooLong", values: { max: MAX_PROFILE_NAME_LENGTH }, blocking: true });
  }
  const executables = draft.executables.map((entry) => entry.trim()).filter(Boolean);
  for (const entry of executables) {
    if (!hasExeExtension(entry)) {
      issues.push({ field: "executables", key: "profiles.issues.exeExtension", entry, values: { entry }, blocking: true });
    }
  }
  if (executables.length > MAX_EXECUTABLES_PER_PROFILE) {
    issues.push({
      field: "executables",
      key: "profiles.issues.tooManyExecutables",
      values: { max: MAX_EXECUTABLES_PER_PROFILE },
      blocking: true,
    });
  }
  if (executables.length === 0) {
    issues.push({ field: "executables", key: "profiles.issues.noExecutables", blocking: false });
  }
  if (draft.shortcuts && !allSlotsValid(draft.shortcuts)) {
    issues.push({ field: "shortcuts", key: "profiles.issues.shortcutsIncomplete", blocking: true });
  }
  if (draft.identity === "native" && !draft.remap && !draft.shortcuts) {
    issues.push({ field: "general", key: "profiles.issues.doesNothing", blocking: false });
  }
  return issues;
}

export function canSave(issues: readonly DraftIssue[]): boolean {
  return !issues.some((issue) => issue.blocking);
}

// ---- Backend validation message ----------------------------------------------------------

export interface BackendIssue {
  /** Index in the document that was sent, or null for document-level problems. */
  index: number | null;
  field: DraftField | "general";
  /** The executable the problem names, when it names one. */
  entry?: string;
  /** The backend's own text for this entry (English, technical). */
  message: string;
}

const ISSUE_START = /; (?=profiles\[\d+\]|exitGraceSeconds |version |\d+ profiles )/;
const PROFILE_ISSUE = /^profiles\[(\d+)\](?: \("(?:[^"\\]|\\.)*"\))?: ([\s\S]*)$/;
const EXECUTABLE_ISSUE = /^executable "((?:[^"\\]|\\.)*)": ([\s\S]*)$/;

/**
 * Splits `setProfileConfig`'s rejection (`profiles[2] ("Elden Ring"): remap[5]
 * = 30 exceeds 27; ...`) into one issue per entry.
 */
export function parseBackendIssues(message: string): BackendIssue[] {
  return message
    .split(ISSUE_START)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part): BackendIssue => {
      const match = PROFILE_ISSUE.exec(part);
      if (!match) {
        return { index: null, field: "general", message: part };
      }
      const index = Number(match[1]);
      const rest = match[2];
      const executable = EXECUTABLE_ISSUE.exec(rest);
      if (executable) {
        return { index, field: "executables", entry: unescapeRust(executable[1]), message: executable[2] };
      }
      return { index, field: fieldOf(rest), message: rest };
    });
}

function fieldOf(problem: string): DraftField | "general" {
  if (/^name\b/.test(problem)) return "name";
  if (/^\d+ executables\b/.test(problem)) return "executables";
  if (/^remap\b/.test(problem)) return "remap";
  if (/^shortcuts\b/.test(problem)) return "shortcuts";
  return "general";
}

function unescapeRust(text: string): string {
  return text.replace(/\\(["\\])/g, "$1");
}

// ---- List operations ---------------------------------------------------------------------

/** Moves the profile at `index` by `delta` places; out-of-range moves return the same order. */
export function moveProfile(profiles: readonly GameProfile[], index: number, delta: number): GameProfile[] {
  const target = index + delta;
  if (index < 0 || index >= profiles.length || target < 0 || target >= profiles.length || delta === 0) {
    return [...profiles];
  }
  const next = [...profiles];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return next;
}

/** A copy right below the original, with a new id and name. */
export function duplicateProfile(
  profiles: readonly GameProfile[],
  index: number,
  id: string,
  name: (original: string) => string,
): GameProfile[] {
  const original = profiles[index];
  if (!original) return [...profiles];
  const copy: GameProfile = {
    ...original,
    id,
    name: name(original.name).slice(0, MAX_PROFILE_NAME_LENGTH),
    executables: [...original.executables],
    remap: original.remap ? [...original.remap] : null,
    shortcuts: original.shortcuts ? original.shortcuts.map((slot) => [...slot]) : null,
  };
  const next = [...profiles];
  next.splice(index + 1, 0, copy);
  return next;
}

export function removeProfile(profiles: readonly GameProfile[], id: string): GameProfile[] {
  return profiles.filter((profile) => profile.id !== id);
}

/** Replaces the profile with the same id, or appends a new one. */
export function upsertProfile(profiles: readonly GameProfile[], profile: GameProfile): GameProfile[] {
  const index = profiles.findIndex((existing) => existing.id === profile.id);
  if (index < 0) return [...profiles, profile];
  const next = [...profiles];
  next[index] = profile;
  return next;
}

export function setProfileEnabled(profiles: readonly GameProfile[], id: string, enabled: boolean): GameProfile[] {
  return profiles.map((profile) => (profile.id === id ? { ...profile, enabled } : profile));
}

export function withProfiles(config: ProfileConfig, profiles: GameProfile[]): ProfileConfig {
  return { ...config, profiles };
}

/** Short, unique profile id. */
export function newProfileId(existing: readonly { id: string }[], random: () => number = Math.random): string {
  const taken = new Set(existing.map((profile) => profile.id));
  for (;;) {
    const id = `p-${Math.floor(random() * 36 ** 8).toString(36).padStart(8, "0")}`;
    if (!taken.has(id)) return id;
  }
}

// ---- Summary and live state ---------------------------------------------------------------

export interface ProfileSummary {
  identity: Exclude<ProfileIdentity, "native"> | null;
  /** Buttons that send something other than themselves; null = global mapping. */
  remapChanges: number | null;
  /** Shortcut slots in use; null = global shortcuts. */
  shortcutSlots: number | null;
}

export function summarizeProfile(profile: GameProfile): ProfileSummary {
  return {
    identity: profile.identity === "native" ? null : profile.identity,
    remapChanges: profile.remap ? changedMappings(profile.remap).length : null,
    shortcutSlots: profile.shortcuts ? profile.shortcuts.filter((slot) => slot[0] !== SHORTCUT_DISABLED).length : null,
  };
}

export type LiveBadge =
  /** Its game runs and the PC sees the emulated model. */
  | { kind: "emulating"; model: Exclude<ProfileIdentity, "native"> }
  /** Its game runs; the controller already is the wanted model (or not known yet). */
  | { kind: "running" }
  /** The game exited; the identity is held for the exit grace. */
  | { kind: "lingering" }
  /** Its buttons / shortcuts are in use (game window in front). */
  | { kind: "mapping" };

export function liveBadges(state: ProfileEngineState | null, profileId: string): LiveBadge[] {
  // Firmware without the runtime profile applies nothing, so nothing is "live".
  if (!state || !state.enabled || state.paused || state.firmware === "unsupported") return [];
  const badges: LiveBadge[] = [];
  if (state.identityProfileId === profileId) {
    if (state.identityLingering) {
      badges.push({ kind: "lingering" });
    } else if (state.desired.identity) {
      badges.push({ kind: "emulating", model: state.desired.identity });
    } else {
      badges.push({ kind: "running" });
    }
  }
  if (state.mappingProfileId === profileId && (state.desired.remap || state.desired.shortcuts)) {
    badges.push({ kind: "mapping" });
  }
  return badges;
}

/** The option equal to the controller's real model changes nothing for this controller. */
export function identityIsNoOp(identity: ProfileIdentity, controller: Exclude<ProfileIdentity, "native"> | null): boolean {
  return identity !== "native" && controller !== null && identity === controller;
}

/**
 * The remap table the dongle applies to input reports right now when a
 * profile's remap overlay is active, or null when the stored table applies
 * (or the overlay's content is not known: the engine is about to clear it).
 */
export function activeOverlayRemap(state: ProfileEngineState | null, config: ProfileConfig | null): number[] | null {
  if (!state || !config || !state.applied.remap || !state.desired.remap || !state.mappingProfileId) {
    return null;
  }
  const profile = config.profiles.find((entry) => entry.id === state.mappingProfileId);
  return profile?.remap && profile.remap.length >= BUTTON_REMAP_COUNT ? profile.remap : null;
}

/** The profile whose mapping replaces the global table / slots right now, if any. */
export function overridingProfile(
  state: ProfileEngineState | null,
  part: "remap" | "shortcuts",
): { id: string; name: string } | null {
  if (!state || !state.mappingProfileId || !state.applied[part]) return null;
  return { id: state.mappingProfileId, name: state.mappingProfileName ?? state.mappingProfileId };
}

export const EXIT_GRACE_PRESETS: readonly number[] = [0, 5, 10, 15, 30, 60, 120, 300, 600];

export function exitGraceOptions(current: number): number[] {
  return EXIT_GRACE_PRESETS.includes(current)
    ? [...EXIT_GRACE_PRESETS]
    : [...EXIT_GRACE_PRESETS, current].sort((a, b) => a - b);
}
