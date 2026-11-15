import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { ProfilesBackend } from "@/desktop/profilesBackend";
import type { ProfileConfig, ProfileEngineState, RunningApp } from "@/desktop/profilesApi";
import { activeOverlayRemap, draftChanges, parseBackendIssues, type BackendIssue, type ProfileDraft } from "./profileModel";

export type SaveResult =
  | { ok: true; config: ProfileConfig }
  | { ok: false; message: string; issues: BackendIssue[] };

export interface ProfilesContextValue {
  /** A backend exists (desktop app, or the dev mock). False in the browser build. */
  available: boolean;
  /** The saved document; null while loading (or unavailable). */
  config: ProfileConfig | null;
  /** Engine state; null until known. */
  state: ProfileEngineState | null;
  loadError: string | null;
  /** A save is in flight. */
  saving: boolean;
  /** Validates and saves the whole document (the stored one is unchanged on failure). */
  save(next: ProfileConfig): Promise<SaveResult>;
  setPaused(paused: boolean): Promise<void>;
  resumeIdentity(): Promise<void>;
  listRunningApps(): Promise<RunningApp[]>;
  pickExecutable(title?: string, filterName?: string): Promise<string | null>;

  /**
   * The profile being edited. It lives here, not in the page, so leaving the
   * page never drops it (the sidebar marks it, quitting asks first).
   */
  draft: ProfileDraft | null;
  /** The draft differs from the saved profile (a new profile always does). */
  draftDirty: boolean;
  /** Problems the backend reported for the draft on its last save. */
  draftIssues: BackendIssue[];
  editDraft(draft: ProfileDraft | null): void;
  setDraftIssues(issues: BackendIssue[]): void;
}

const ProfilesContext = createContext<ProfilesContextValue | null>(null);

const UNAVAILABLE: ProfilesContextValue = {
  available: false,
  config: null,
  state: null,
  loadError: null,
  saving: false,
  save: async () => ({ ok: false, message: "unavailable", issues: [] }),
  setPaused: async () => undefined,
  resumeIdentity: async () => undefined,
  listRunningApps: async () => [],
  pickExecutable: async () => null,
  draft: null,
  draftDirty: false,
  draftIssues: [],
  editDraft: () => undefined,
  setDraftIssues: () => undefined,
};

export function ProfilesProvider({ backend, children }: { backend: ProfilesBackend | null; children: ReactNode }) {
  const [config, setConfig] = useState<ProfileConfig | null>(null);
  const [state, setState] = useState<ProfileEngineState | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [draft, setDraft] = useState<ProfileDraft | null>(null);
  const [draftIssues, setDraftIssues] = useState<BackendIssue[]>([]);
  const saves = useRef(0);

  useEffect(() => {
    if (!backend) {
      return;
    }
    let active = true;
    const offConfig = backend.subscribeConfig((next) => {
      if (active) {
        setConfig(next);
      }
    });
    const offState = backend.subscribeState((next) => {
      if (active) {
        setState(next);
      }
    });
    backend
      .getConfig()
      .then((value) => {
        if (active) {
          setConfig((current) => current ?? value);
          setLoadError(null);
        }
      })
      .catch((cause) => active && setLoadError(String(cause)));
    backend
      .getState()
      .then((value) => active && setState((current) => current ?? value))
      .catch(() => undefined);
    return () => {
      active = false;
      offConfig();
      offState();
    };
  }, [backend]);

  const save = useCallback(
    async (next: ProfileConfig): Promise<SaveResult> => {
      if (!backend) {
        return { ok: false, message: "unavailable", issues: [] };
      }
      saves.current += 1;
      setSaving(true);
      try {
        const saved = await backend.setConfig(next);
        setConfig(saved);
        return { ok: true, config: saved };
      } catch (cause) {
        const message = typeof cause === "string" ? cause : cause instanceof Error ? cause.message : String(cause);
        return { ok: false, message, issues: parseBackendIssues(message) };
      } finally {
        saves.current -= 1;
        if (saves.current === 0) {
          setSaving(false);
        }
      }
    },
    [backend],
  );

  const editDraft = useCallback((next: ProfileDraft | null) => {
    setDraft(next);
    if (!next) {
      setDraftIssues([]);
    }
  }, []);

  const draftDirty = useMemo(() => {
    if (!draft) return false;
    const saved = config?.profiles.find((profile) => profile.id === draft.id) ?? null;
    return draftChanges(draft, saved).length > 0;
  }, [config, draft]);

  const value = useMemo<ProfilesContextValue>(() => {
    if (!backend) {
      return UNAVAILABLE;
    }
    return {
      available: true,
      config,
      state,
      loadError,
      saving,
      save,
      setPaused: (paused) => backend.setPaused(paused),
      resumeIdentity: () => backend.resumeIdentity(),
      listRunningApps: () => backend.listRunningApps(),
      pickExecutable: (title, filterName) => backend.pickExecutable(title, filterName),
      draft,
      draftDirty,
      draftIssues,
      editDraft,
      setDraftIssues,
    };
  }, [backend, config, draft, draftDirty, draftIssues, editDraft, loadError, save, saving, state]);

  return <ProfilesContext.Provider value={value}>{children}</ProfilesContext.Provider>;
}

export function useProfiles(): ProfilesContextValue {
  return useContext(ProfilesContext) ?? UNAVAILABLE;
}

/** The remap table a profile overlay applies to input right now, or null (see activeOverlayRemap). */
export function useOverlayRemap(): number[] | null {
  const { state, config } = useProfiles();
  return useMemo(() => activeOverlayRemap(state, config), [config, state]);
}
