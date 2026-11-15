/**
 * Development-only stand-in for the Rust profile store and engine, so the
 * Game profiles page can be exercised in a browser. The document lives in
 * memory; the engine state is derived from it, the mock dongle and a fake
 * process list the dev panel controls. Approximates engine.rs, it does not
 * replace it: no lease, no debounce, no flap counting (suspension is a switch).
 */
import type { DesktopSettings } from "@/desktop/api";
import type { ProfilesBackend } from "@/desktop/profilesBackend";
import {
  DEFAULT_EXIT_GRACE_SECONDS,
  MAX_EXECUTABLES_PER_PROFILE,
  MAX_EXIT_GRACE_SECONDS,
  MAX_PROFILES,
  MAX_PROFILE_ID_LENGTH,
  MAX_PROFILE_NAME_LENGTH,
  PROFILE_SCHEMA_VERSION,
  REMAP_LENGTH,
  REMAP_TARGET_MAX,
  SHORTCUT_SLOTS,
  SHORTCUT_SLOT_BYTES,
  type GameProfile,
  type ProfileConfig,
  type ProfileEngineState,
  type ProfileIdentity,
  type RunningApp,
} from "@/desktop/profilesApi";
import type { MockController } from "./mock";

type Model = Exclude<ProfileIdentity, "native">;

export interface ProfileScenario {
  id: string;
  label: string;
  /** Device scenario to switch to (dev/scenarios.ts), so the controller fits the story. */
  device?: string;
  config: () => ProfileConfig;
  running: string[];
  foreground: string | null;
  paused?: boolean;
  suspended?: boolean;
  lingering?: boolean;
}

const identity = () => Array.from({ length: REMAP_LENGTH }, (_, index) => index);
const disabledSlot = () => [0xff, 0, 0, 0, 0, 0, 0];

function sampleProfiles(): GameProfile[] {
  // Shoulders and triggers swapped, so a capture shows whether the overlay is undone.
  const photoshop = identity();
  photoshop[12] = 14; // L1 -> L2
  photoshop[14] = 12; // L2 -> L1
  photoshop[13] = 15; // R1 -> R2
  photoshop[15] = 13; // R2 -> R1
  const forzaShortcuts = Array.from({ length: SHORTCUT_SLOTS }, disabledSlot);
  forzaShortcuts[0] = [20, 0xfd, 0, 0x08, 0x0a, 0, 0]; // PS -> Win + G
  forzaShortcuts[1] = [17, 0xfd, 0, 0x00, 0x46, 0, 0]; // Options -> Print Screen
  return [
    {
      id: "p-elden",
      name: "Elden Ring",
      enabled: true,
      executables: ["eldenring.exe", "start_protected_game.exe"],
      identity: "dualsense",
      remap: null,
      shortcuts: null,
    },
    {
      id: "p-photoshop",
      name: "Photoshop",
      enabled: true,
      executables: ["C:\\Program Files\\Adobe\\Adobe Photoshop 2025\\Photoshop.exe"],
      identity: "native",
      remap: photoshop,
      shortcuts: null,
    },
    {
      id: "p-forza",
      name: "Forza Horizon 5",
      enabled: true,
      executables: ["ForzaHorizon5.exe"],
      identity: "dualsenseEdge",
      remap: null,
      shortcuts: forzaShortcuts,
    },
    {
      id: "p-old",
      name: "Old emulator",
      enabled: false,
      executables: ["retroarch.exe"],
      identity: "dualsense",
      remap: null,
      shortcuts: null,
    },
  ];
}

const document = (profiles: GameProfile[], extra: Partial<ProfileConfig> = {}): ProfileConfig => ({
  version: PROFILE_SCHEMA_VERSION,
  enabled: true,
  exitGraceSeconds: DEFAULT_EXIT_GRACE_SECONDS,
  profiles,
  ...extra,
});

export const PROFILE_SCENARIOS: readonly ProfileScenario[] = [
  { id: "none", label: "No profiles yet", device: "ds-80", config: () => document([]), running: [], foreground: null },
  {
    id: "idle",
    label: "Profiles, none running",
    device: "edge-charging",
    config: () => document(sampleProfiles()),
    running: [],
    foreground: null,
  },
  {
    id: "emulating",
    label: "Elden Ring running (Edge as DualSense)",
    device: "edge-emulated",
    config: () => document(sampleProfiles()),
    running: ["eldenring.exe"],
    foreground: "eldenring.exe",
  },
  {
    id: "lingering",
    label: "Elden Ring just closed (exit grace)",
    device: "edge-emulated",
    config: () => document(sampleProfiles()),
    running: ["eldenring.exe"],
    foreground: null,
    lingering: true,
  },
  {
    id: "mapping",
    label: "Photoshop in front (custom buttons)",
    device: "ds-80",
    config: () => document(sampleProfiles()),
    running: ["photoshop.exe"],
    foreground: "photoshop.exe",
  },
  {
    id: "paused",
    label: "Paused",
    device: "edge-charging",
    config: () => document(sampleProfiles()),
    running: ["eldenring.exe"],
    foreground: "eldenring.exe",
    paused: true,
  },
  {
    id: "off",
    label: "Master switch off",
    device: "ds-80",
    config: () => document(sampleProfiles(), { enabled: false }),
    running: [],
    foreground: null,
  },
  {
    id: "suspended",
    label: "Suspended by the flap breaker",
    device: "edge-charging",
    config: () => document(sampleProfiles()),
    running: ["eldenring.exe"],
    foreground: "eldenring.exe",
    suspended: true,
  },
  {
    id: "unsupported",
    label: "Old firmware (unsupported)",
    device: "legacy",
    config: () => document(sampleProfiles()),
    running: ["eldenring.exe"],
    foreground: null,
  },
];

export const MOCK_RUNNING_APPS: readonly RunningApp[] = [
  { exeName: "chrome.exe", path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", title: "Patch notes – Google Chrome" },
  { exeName: "Discord.exe", path: "C:\\Users\\me\\AppData\\Local\\Discord\\app-1.0.9180\\Discord.exe", title: "#general | DS5Dongle - Discord" },
  { exeName: "eldenring.exe", path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\ELDEN RING\\Game\\eldenring.exe", title: "ELDEN RING™" },
  { exeName: "explorer.exe", path: "C:\\Windows\\explorer.exe", title: "Downloads" },
  { exeName: "ForzaHorizon5.exe", path: "D:\\XboxGames\\Forza Horizon 5\\Content\\ForzaHorizon5.exe", title: "Forza Horizon 5" },
  { exeName: "GameOverlayUI.exe", path: null, title: "Steam Overlay" },
  { exeName: "Photoshop.exe", path: "C:\\Program Files\\Adobe\\Adobe Photoshop 2025\\Photoshop.exe", title: "Untitled-1 @ 66.7% (RGB/8) - Adobe Photoshop" },
  { exeName: "steam.exe", path: "C:\\Program Files (x86)\\Steam\\steam.exe", title: "Steam" },
];

export function findProfileScenario(id: string | null): ProfileScenario {
  return PROFILE_SCENARIOS.find((scenario) => scenario.id === id) ?? PROFILE_SCENARIOS[1];
}

/** Settings fields the profile mock shares with the settings mock (pause lives there). */
export interface SharedSettings {
  get(): DesktopSettings;
  patch(patch: Partial<DesktopSettings>): void;
}

export class MockProfiles {
  scenario: ProfileScenario;
  config: ProfileConfig;
  running: string[];
  foreground: string | null;
  suspended: boolean;
  lingering: boolean;
  private readonly stateListeners = new Set<(state: ProfileEngineState) => void>();
  private readonly configListeners = new Set<(config: ProfileConfig) => void>();
  private readonly panelListeners = new Set<() => void>();
  private last = "";

  constructor(
    scenarioId: string | null,
    private readonly device: MockController,
    private readonly settings: SharedSettings,
  ) {
    this.scenario = findProfileScenario(scenarioId);
    this.config = this.scenario.config();
    this.running = [...this.scenario.running];
    this.foreground = this.scenario.foreground;
    this.suspended = Boolean(this.scenario.suspended);
    this.lingering = Boolean(this.scenario.lingering);
    this.settings.patch({ profilesPaused: Boolean(this.scenario.paused) });
    device.subscribe(() => this.emit());
  }

  setScenario(id: string) {
    this.scenario = findProfileScenario(id);
    localStorage.setItem(PROFILE_SCENARIO_KEY, this.scenario.id);
    this.config = this.scenario.config();
    this.running = [...this.scenario.running];
    this.foreground = this.scenario.foreground;
    this.suspended = Boolean(this.scenario.suspended);
    this.lingering = Boolean(this.scenario.lingering);
    this.settings.patch({ profilesPaused: Boolean(this.scenario.paused) });
    if (this.scenario.device && this.scenario.device !== this.device.scenario.id) {
      this.device.setScenario(this.scenario.device);
    }
    this.configListeners.forEach((listener) => listener(this.config));
    this.emit(true);
  }

  /** Starts or stops the first enabled profile's game. */
  toggleGame() {
    const exe = this.firstGame();
    if (!exe) return;
    if (this.running.includes(exe)) {
      this.running = this.running.filter((name) => name !== exe);
      if (this.foreground === exe) this.foreground = null;
    } else {
      this.running = [...this.running, exe];
      this.lingering = false;
    }
    this.emit(true);
  }

  /** Brings the first game to the front, or this app back. */
  toggleForeground() {
    const exe = this.firstGame();
    this.foreground = this.foreground ? null : exe;
    this.emit(true);
  }

  setSuspended(suspended: boolean) {
    this.suspended = suspended;
    this.emit(true);
  }

  subscribePanel(listener: () => void): () => void {
    this.panelListeners.add(listener);
    return () => {
      this.panelListeners.delete(listener);
    };
  }

  private firstGame(): string | null {
    const profile = this.config.profiles.find((entry) => entry.enabled && entry.executables.length > 0);
    return profile ? fileName(profile.executables[0]).toLowerCase() : null;
  }

  state(): ProfileEngineState {
    const status = this.device.connected ? this.device.scenario.status : null;
    const present = this.device.connected;
    const firmware: ProfileEngineState["firmware"] = !status
      ? "unknown"
      : status.source === "extended" && status.statusVersion >= 1
        ? "supported"
        : "unsupported";
    const link = status?.link ?? null;
    const controller: Model | null = link?.controllerConnected ? (link.realEdge ? "dualsenseEdge" : "dualsense") : null;
    const paused = this.settings.get().profilesPaused;
    const active = this.config.enabled && !paused;
    const enabled = this.config.profiles.filter((profile) => profile.enabled);
    const matches = (profile: GameProfile, exe: string | null) =>
      exe !== null && profile.executables.some((entry) => fileName(entry).toLowerCase() === exe);

    const holder = active
      ? enabled.find((profile) => profile.identity !== "native" && this.running.some((exe) => matches(profile, exe)))
      : undefined;
    const mapping = active
      ? enabled.find((profile) => (profile.remap || profile.shortcuts) && matches(profile, this.foreground))
      : undefined;

    let desiredIdentity: Model | null = null;
    if (holder && !this.suspended && holder.identity !== "native") {
      desiredIdentity = controller === null ? null : holder.identity === controller ? null : holder.identity;
    }
    const sends = present && firmware === "supported";
    const desired = { identity: desiredIdentity, remap: Boolean(mapping?.remap), shortcuts: Boolean(mapping?.shortcuts) };
    return {
      enabled: this.config.enabled,
      paused,
      suspended: this.suspended ? "identityFlapping" : null,
      firmware,
      devicePresent: present,
      controller,
      identityProfileId: holder?.id ?? null,
      identityProfileName: holder?.name ?? null,
      identityLingering: Boolean(holder) && this.lingering,
      mappingProfileId: mapping?.id ?? null,
      mappingProfileName: mapping?.name ?? null,
      foreground: this.config.profiles.some((profile) => profile.remap || profile.shortcuts) ? this.foreground : null,
      desired,
      applied: sends ? { ...desired } : { identity: null, remap: false, shortcuts: false },
    };
  }

  /** The remap the mock dongle applies to input right now (overlay, else stored). */
  overlayRemap(): number[] | null {
    const state = this.state();
    if (!state.applied.remap) return null;
    return this.config.profiles.find((profile) => profile.id === state.mappingProfileId)?.remap ?? null;
  }

  emit(panel = false) {
    const state = this.state();
    const key = JSON.stringify(state);
    if (key !== this.last) {
      this.last = key;
      this.stateListeners.forEach((listener) => listener(state));
    }
    if (panel) {
      this.panelListeners.forEach((listener) => listener());
    }
  }

  backend(): ProfilesBackend {
    return {
      getConfig: async () => structuredClone(this.config),
      setConfig: async (next) => {
        await delay(120);
        const normalized = validate(next);
        this.config = normalized;
        this.configListeners.forEach((listener) => listener(structuredClone(normalized)));
        this.emit(true);
        return structuredClone(normalized);
      },
      getState: async () => this.state(),
      setPaused: async (paused) => {
        await delay(60);
        if (!paused) {
          this.suspended = false;
        }
        this.settings.patch({ profilesPaused: paused });
        this.emit(true);
      },
      resumeIdentity: async () => {
        await delay(60);
        this.suspended = false;
        this.emit(true);
      },
      listRunningApps: async () => {
        await delay(250);
        return MOCK_RUNNING_APPS.map((app) => ({ ...app }));
      },
      pickExecutable: async () => {
        await delay(300);
        return "C:\\Games\\Hollow Knight Silksong\\Hollow Knight Silksong.exe";
      },
      subscribeState: (listener) => {
        this.stateListeners.add(listener);
        return () => {
          this.stateListeners.delete(listener);
        };
      },
      subscribeConfig: (listener) => {
        this.configListeners.add(listener);
        return () => {
          this.configListeners.delete(listener);
        };
      },
    };
  }
}

export const PROFILE_SCENARIO_KEY = "ds5-mock-profiles";

function delay(ms: number) {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function fileName(entry: string): string {
  const parts = entry.split(/[\\/]/);
  return parts[parts.length - 1] ?? entry;
}

/** A TypeScript copy of store.rs `normalize`, close enough to show its messages in the UI. */
function validate(config: ProfileConfig): ProfileConfig {
  const errors: string[] = [];
  if (config.version > PROFILE_SCHEMA_VERSION) {
    errors.push(`version ${config.version} is newer than this app understands (${PROFILE_SCHEMA_VERSION})`);
  }
  if (config.exitGraceSeconds > MAX_EXIT_GRACE_SECONDS) {
    errors.push(`exitGraceSeconds ${config.exitGraceSeconds} exceeds ${MAX_EXIT_GRACE_SECONDS}`);
  }
  if (config.profiles.length > MAX_PROFILES) {
    errors.push(`${config.profiles.length} profiles exceed the limit of ${MAX_PROFILES}`);
  }
  const profiles: GameProfile[] = [];
  config.profiles.forEach((profile, index) => {
    const shortName = profile.name.trim().slice(0, 40);
    const label = shortName ? `profiles[${index}] (${JSON.stringify(shortName)})` : `profiles[${index}]`;
    const problem = profileProblem(profile);
    if (typeof problem === "string") {
      errors.push(`${label}: ${problem}`);
    } else if (profiles.some((existing) => existing.id === problem.id)) {
      errors.push(`${label}: duplicate id`);
    } else {
      profiles.push(problem);
    }
  });
  if (errors.length > 0) {
    throw errors.join("; ");
  }
  return { version: PROFILE_SCHEMA_VERSION, enabled: config.enabled, exitGraceSeconds: config.exitGraceSeconds, profiles };
}

function profileProblem(profile: GameProfile): string | GameProfile {
  const id = profile.id.trim();
  if (!id) return "id is empty";
  if (id.length > MAX_PROFILE_ID_LENGTH) return `id is longer than ${MAX_PROFILE_ID_LENGTH} characters`;
  const name = profile.name.trim();
  if (!name) return "name is empty";
  if (name.length > MAX_PROFILE_NAME_LENGTH) return `name is longer than ${MAX_PROFILE_NAME_LENGTH} characters`;
  const executables: string[] = [];
  for (const raw of profile.executables) {
    const entry = raw.trim();
    if (!entry) continue;
    const isPath = /[\\/]/.test(entry);
    if (isPath && /[\\/]$/.test(entry)) return `executable ${JSON.stringify(entry)}: is a directory, not a program`;
    if (isPath ? /[<>"|?*]/.test(entry) : /[<>:"|?*]/.test(entry)) {
      return `executable ${JSON.stringify(entry)}: contains characters that are not valid in a ${isPath ? "path" : "file name"}`;
    }
    if (!executables.some((existing) => existing.toLowerCase() === entry.toLowerCase())) executables.push(entry);
  }
  if (executables.length > MAX_EXECUTABLES_PER_PROFILE) {
    return `${executables.length} executables exceed the limit of ${MAX_EXECUTABLES_PER_PROFILE}`;
  }
  if (profile.remap) {
    if (profile.remap.length !== REMAP_LENGTH) return `remap has ${profile.remap.length} entries, expected ${REMAP_LENGTH}`;
    const bad = profile.remap.findIndex((value) => value > REMAP_TARGET_MAX);
    if (bad >= 0) return `remap[${bad}] = ${profile.remap[bad]} exceeds ${REMAP_TARGET_MAX}`;
  }
  if (profile.shortcuts) {
    if (profile.shortcuts.length !== SHORTCUT_SLOTS) return `shortcuts has ${profile.shortcuts.length} slots, expected ${SHORTCUT_SLOTS}`;
    const bad = profile.shortcuts.findIndex((slot) => slot.length !== SHORTCUT_SLOT_BYTES);
    if (bad >= 0) return `shortcuts[${bad}] has ${profile.shortcuts[bad].length} bytes, expected ${SHORTCUT_SLOT_BYTES}`;
  }
  return { ...profile, id, name, executables };
}
