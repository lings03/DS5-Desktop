import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { AppWindow, ArrowLeft, Copy, FileSearch, FolderOpen, Gamepad2, Keyboard, Plus, SlidersHorizontal, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { UnsavedBar } from "@/components/UnsavedBar";
import { useDevice } from "@/device/DeviceContext";
import type { ProfileIdentity } from "@/desktop/profilesApi";
import { RemapEditor } from "@/editors/remap/RemapEditor";
import { identityRemap } from "@/editors/remap/remapModel";
import { ShortcutsEditor } from "@/editors/shortcuts/ShortcutsEditor";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import { REMAP_REPORT_SIZE, shortcutSlotsEqual } from "@/protocol/buttons";
import {
  addExecutable,
  canSave,
  checkDraft,
  draftChanges,
  draftToProfile,
  executableKind,
  identityIsNoOp,
  liveBadges,
  nameFromTitle,
  executableFileName,
  profileToDraft,
  removeExecutable,
  slotsFromBytes,
  startingRemap,
  startingShortcuts,
  upsertProfile,
  withCustomRemap,
  withCustomShortcuts,
  withProfiles,
  type BackendIssue,
  type DraftIssue,
  type ProfileDraft,
} from "@/profiles/profileModel";
import { useProfiles } from "@/profiles/ProfilesContext";
import { Button } from "@/ui/Button";
import { ConfirmDialog } from "@/ui/Dialog";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { Segmented } from "@/ui/Segmented";
import { SettingRow } from "@/ui/SettingRow";
import { Switch } from "@/ui/Switch";
import { cx } from "@/ui/cx";
import { toast } from "@/ui/toast";
import { LiveTag } from "./ProfileList";
import { ProfileNotices } from "./ProfileNotices";
import { RunningAppPicker } from "./RunningAppPicker";
import { modelName, toControllerModel } from "./profileText";

type Translate = (key: string, values?: Record<string, unknown>) => string;

/** Edits the context's draft; saving writes the whole document with this profile replaced. */
export function ProfileEditor({ draft }: { draft: ProfileDraft }) {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const device = useDevice();
  const [confirmLeave, setConfirmLeave] = useState(false);
  const [rejected, setRejected] = useState<string | null>(null);
  const config = profiles.config;
  const saved = config?.profiles.find((profile) => profile.id === draft.id) ?? null;
  const changes = useMemo(() => draftChanges(draft, saved), [draft, saved]);
  const issues = useMemo(() => checkDraft(draft), [draft]);
  const [nameTouched, setNameTouched] = useState(false);
  // A new profile does not start out scolded: its name error waits until the
  // name was typed in (and emptied), the "changes nothing" hint until a program
  // was added. The save bar still says what is missing.
  const shownIssues = useMemo(
    () =>
      issues.filter((issue) =>
        issue.field === "name"
          ? !draft.isNew || nameTouched
          : issue.key === "profiles.issues.doesNothing"
            ? !draft.isNew || draft.executables.length > 0
            : true,
      ),
    [draft.executables.length, draft.isNew, issues, nameTouched],
  );
  const backendIssues = profiles.draftIssues;
  const dirty = changes.length > 0;
  const blocking = issues.find((issue) => issue.blocking);
  const controller = profiles.state?.controller ?? null;
  const realModel: ControllerModel | null = controller ? toControllerModel(controller) : device.identity?.real ?? null;
  const connected = device.phase === "ready";
  const badges = saved?.enabled ? liveBadges(profiles.state, draft.id) : [];

  const edit = (next: ProfileDraft) => {
    profiles.editDraft(next);
    setRejected(null);
  };

  const save = async (): Promise<boolean> => {
    if (!config || !canSave(issues)) {
      return false;
    }
    const profile = draftToProfile(draft);
    const next = withProfiles(config, upsertProfile(config.profiles, profile));
    const index = next.profiles.findIndex((entry) => entry.id === draft.id);
    const result = await profiles.save(next);
    if (!result.ok) {
      const mine = result.issues.filter((issue) => issue.index === index || issue.index === null);
      profiles.setDraftIssues(mine);
      setRejected(result.issues.length === 0 ? result.message : null);
      return false;
    }
    const stored = result.config.profiles.find((entry) => entry.id === draft.id);
    profiles.setDraftIssues([]);
    if (stored) {
      // Keep the stashed custom tables: switching back to "custom" still finds them.
      profiles.editDraft({ ...profileToDraft(stored), stash: draft.stash });
    }
    toast.success(t("profiles.editor.saved"), { id: "profile-saved" });
    return true;
  };

  const leave = () => {
    if (dirty) {
      setConfirmLeave(true);
    } else {
      profiles.editDraft(null);
    }
  };

  const title = saved?.name || draft.name.trim() || t("profiles.editor.newTitle");
  const blockedReason = !config
    ? t("profiles.loading")
    : blocking
      ? t(blocking.key, blocking.values)
      : null;

  return (
    <Page
      title={title}
      description={t("profiles.editor.description")}
      wide
      leading={
        <Button variant="subtle" size="sm" icon={ArrowLeft} onClick={leave} className="back-button">
          {t("profiles.editor.back")}
        </Button>
      }
      actions={badges.length > 0 ? <div className="tag-row">{badges.map((badge) => <LiveTag key={badge.kind} badge={badge} t={t} />)}</div> : null}
      footer={
        <UnsavedBar
          count={dirty ? Math.max(changes.length, 1) : 0}
          message={draft.isNew ? t("profiles.editor.unsavedNew") : undefined}
          saving={profiles.saving}
          onSave={() => void save()}
          onDiscard={() => setConfirmLeave(true)}
          blockedReason={blockedReason}
          saveLabel={t("profiles.editor.save")}
          saveHint={t("profiles.editor.saveHint")}
        />
      }
    >
      <ProfileNotices compact />
      {backendIssues.length > 0 || rejected ? (
        <Notice tone="danger" live title={t("profiles.editor.rejected")}>
          {t("profiles.editor.rejectedBody")}
          {rejected || backendIssues.some((issue) => issue.field === "general") ? (
            <span className="selectable notice-detail">
              {rejected ?? backendIssues.filter((issue) => issue.field === "general").map((issue) => issue.message).join("; ")}
            </span>
          ) : null}
        </Notice>
      ) : null}
      {shownIssues
        .filter((issue) => issue.field === "general")
        .map((issue) => (
          <Notice key={issue.key} tone="neutral">
            {t(issue.key, issue.values)}
          </Notice>
        ))}

      <Group title={t("profiles.editor.general")} flush id="profile-general">
        <SettingRow
          label={t("profiles.editor.name")}
          layout="inline"
          changed={!draft.isNew && changes.includes("name")}
          control={(ids) => (
            <div className="field-stack">
              <input
                type="text"
                className="text-input profile-name-input"
                value={draft.name}
                maxLength={160}
                placeholder={t("profiles.editor.namePlaceholder")}
                onChange={(event) => {
                  setNameTouched(true);
                  edit({ ...draft, name: event.target.value });
                }}
                aria-labelledby={ids.labelId}
                aria-invalid={fieldIssues(shownIssues, backendIssues, "name").length > 0 || undefined}
                autoFocus={draft.isNew}
                spellCheck={false}
              />
              <FieldErrors issues={shownIssues} backendIssues={backendIssues} field="name" t={t} />
            </div>
          )}
        />
        <SettingRow
          label={t("profiles.editor.enabled")}
          description={t("profiles.editor.enabledHint")}
          changed={!draft.isNew && changes.includes("enabled")}
          control={(ids) => (
            <Switch
              checked={draft.enabled}
              onChange={(enabled) => edit({ ...draft, enabled })}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          )}
        />
      </Group>

      <ExecutablesSection draft={draft} onChange={edit} issues={shownIssues} backendIssues={backendIssues} changed={!draft.isNew && changes.includes("executables")} />

      <IdentitySection
        value={draft.identity}
        onChange={(identity) => edit({ ...draft, identity })}
        controller={controller}
        exitGrace={config?.exitGraceSeconds ?? 0}
        changed={!draft.isNew && changes.includes("identity")}
      />

      <Group
        title={<SectionTitle icon={SlidersHorizontal} label={t("profiles.editor.buttons")} changed={!draft.isNew && changes.includes("remap")} />}
        description={t("profiles.editor.mappingDescription")}
        id="profile-buttons"
        flush
        bare={Boolean(draft.remap)}
        actions={
          <Segmented<"global" | "custom">
            size="sm"
            value={draft.remap ? "custom" : "global"}
            aria-label={t("profiles.editor.buttons")}
            onChange={(mode) => edit(withCustomRemap(draft, mode === "custom", () => startingRemap(device.remap)))}
            options={[
              { value: "global", label: t("profiles.editor.useGlobal") },
              { value: "custom", label: t("profiles.editor.custom") },
            ]}
          />
        }
      >
        {draft.remap ? (
          <div className="profile-table">
            <TableSource
              connected={Boolean(device.remap)}
              onCopy={() => device.remap && edit({ ...draft, remap: [...device.remap] })}
              same={Boolean(device.remap && device.remap.every((value, index) => draft.remap?.[index] === value))}
              t={t}
            />
            <FieldErrors issues={shownIssues} backendIssues={backendIssues} field="remap" t={t} />
            <RemapEditorBound value={draft.remap} onChange={(remap) => edit({ ...draft, remap })} realModel={realModel} />
          </div>
        ) : (
          <p className="profile-global-hint">{t("profiles.editor.globalButtonsHint")}</p>
        )}
      </Group>

      <Group
        title={<SectionTitle icon={Keyboard} label={t("profiles.editor.shortcuts")} changed={!draft.isNew && changes.includes("shortcuts")} />}
        description={t("profiles.editor.mappingDescription")}
        id="profile-shortcuts"
        flush
        bare={Boolean(draft.shortcuts)}
        actions={
          <Segmented<"global" | "custom">
            size="sm"
            value={draft.shortcuts ? "custom" : "global"}
            aria-label={t("profiles.editor.shortcuts")}
            onChange={(mode) => edit(withCustomShortcuts(draft, mode === "custom", () => startingShortcuts(device.shortcuts)))}
            options={[
              { value: "global", label: t("profiles.editor.useGlobalShortcuts") },
              { value: "custom", label: t("profiles.editor.custom") },
            ]}
          />
        }
      >
        {draft.shortcuts ? (
          <div className="profile-table">
            <TableSource
              connected={Boolean(device.shortcuts)}
              onCopy={() => device.shortcuts && edit({ ...draft, shortcuts: startingShortcuts(device.shortcuts) })}
              same={Boolean(device.shortcuts && shortcutSlotsEqual(device.shortcuts, draft.shortcuts))}
              t={t}
            />
            <FieldErrors issues={shownIssues} backendIssues={backendIssues} field="shortcuts" t={t} />
            <ShortcutsEditor
              value={draft.shortcuts}
              onChange={(shortcuts) => edit({ ...draft, shortcuts })}
              input={connected ? device.controllerInput : null}
              changedSlots={changedSlots(draft, saved?.shortcuts ?? null)}
            />
          </div>
        ) : (
          <p className="profile-global-hint">{t("profiles.editor.globalShortcutsHint")}</p>
        )}
      </Group>

      {confirmLeave ? (
        <ConfirmDialog
          title={draft.isNew ? t("profiles.editor.discardTitleNew") : t("profiles.editor.discardTitle", { name: saved?.name ?? title })}
          confirmLabel={t("profiles.editor.discardConfirm")}
          cancelLabel={t("profiles.editor.keepEditing")}
          tone="danger"
          alternative={
            canSave(issues) && config
              ? {
                  label: t("profiles.editor.saveAndLeave"),
                  loading: profiles.saving,
                  onSelect: () =>
                    void save().then((ok) => {
                      setConfirmLeave(false);
                      if (ok) profiles.editDraft(null);
                    }),
                }
              : undefined
          }
          onConfirm={() => {
            setConfirmLeave(false);
            profiles.editDraft(null);
          }}
          onCancel={() => setConfirmLeave(false)}
        >
          {t("profiles.editor.discardBody")}
        </ConfirmDialog>
      ) : null}
    </Page>
  );
}

function changedSlots(draft: ProfileDraft, saved: number[][] | null): ReadonlySet<number> | undefined {
  if (!draft.shortcuts || draft.isNew) return undefined;
  const before = saved ? slotsFromBytes(saved) : null;
  const set = new Set<number>();
  draft.shortcuts.forEach((slot, index) => {
    if (!before || !shortcutSlotsEqual([slot], [before[index]])) set.add(index);
  });
  return set;
}

function SectionTitle({ icon: Icon, label, changed }: { icon: typeof Gamepad2; label: string; changed: boolean }) {
  const { t } = useTranslation();
  return (
    <span className="label-with-icon">
      <Icon size={15} aria-hidden="true" />
      {label}
      {changed ? (
        <span className="changed-dot" title={t("profiles.editor.changedSection")}>
          <span className="visually-hidden">{t("profiles.editor.changedSection")}</span>
        </span>
      ) : null}
    </span>
  );
}

function fieldIssues(issues: readonly DraftIssue[], backend: readonly BackendIssue[], field: string) {
  return [
    ...issues.filter((issue) => issue.field === field && !issue.entry),
    ...backend.filter((issue) => issue.field === field && !issue.entry),
  ];
}

function FieldErrors({
  issues,
  backendIssues,
  field,
  t,
}: {
  issues: readonly DraftIssue[];
  backendIssues: readonly BackendIssue[];
  field: string;
  t: Translate;
}) {
  const local = issues.filter((issue) => issue.field === field && !issue.entry);
  const backend = backendIssues.filter((issue) => issue.field === field && !issue.entry);
  if (local.length === 0 && backend.length === 0) return null;
  return (
    <div className="field-messages">
      {local.map((issue) => (
        <p key={issue.key} className={issue.blocking ? "field-error" : "field-hint"}>
          {t(issue.key, issue.values)}
        </p>
      ))}
      {backend.map((issue, index) => (
        <p key={`b-${index}`} className="field-error selectable" role="alert">
          {t("profiles.issues.backend", { message: issue.message })}
        </p>
      ))}
    </div>
  );
}

/** "Started from the global table" / "Copy from global". */
function TableSource({ connected, same, onCopy, t }: { connected: boolean; same: boolean; onCopy: () => void; t: Translate }) {
  return (
    <div className="table-source">
      <span className="muted">{connected ? t("profiles.editor.customHint") : t("profiles.editor.customHintOffline")}</span>
      <Button
        size="sm"
        variant="subtle"
        icon={Copy}
        onClick={onCopy}
        disabled={!connected || same}
        title={connected ? t("profiles.editor.copyFromGlobalHint") : t("profiles.editor.copyNeedsDongle")}
      >
        {t("profiles.editor.copyFromGlobal")}
      </Button>
    </div>
  );
}

function RemapEditorBound({
  value,
  onChange,
  realModel,
}: {
  value: number[];
  onChange: (next: number[]) => void;
  realModel: ControllerModel | null;
}) {
  const device = useDevice();
  const [model, setModel] = useState<ControllerModel>(realModel ?? "dualsense");
  useEffect(() => {
    if (realModel) setModel(realModel);
  }, [realModel]);
  return (
    <RemapEditor
      value={value}
      inherited={device.remap ?? identityRemap(REMAP_REPORT_SIZE)}
      onChange={onChange}
      model={model}
      onModelChange={setModel}
      input={device.phase === "ready" ? device.controllerInput : null}
    />
  );
}

// ---- Executables -------------------------------------------------------------------

function ExecutablesSection({
  draft,
  onChange,
  issues,
  backendIssues,
  changed,
}: {
  draft: ProfileDraft;
  onChange: (draft: ProfileDraft) => void;
  issues: readonly DraftIssue[];
  backendIssues: readonly BackendIssue[];
  changed: boolean;
}) {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const [typed, setTyped] = useState("");
  const [picking, setPicking] = useState(false);
  const [browsing, setBrowsing] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const id = useId();
  const draftRef = useRef(draft);
  draftRef.current = draft;

  const add = (entry: string, suggestedName?: string) => {
    const current = draftRef.current;
    const result = addExecutable(current.executables, entry);
    if (!result.added) {
      if (entry.trim()) setNote(t("profiles.editor.alreadyListed", { entry: entry.trim() }));
      return false;
    }
    setNote(null);
    const name = current.name.trim() ? current.name : suggestedName ?? current.name;
    const next = { ...current, executables: result.list, name };
    draftRef.current = next;
    onChange(next);
    return true;
  };

  const addTyped = () => {
    if (add(typed)) setTyped("");
    inputRef.current?.focus();
  };

  const browse = async () => {
    setBrowsing(true);
    try {
      const path = await profiles.pickExecutable(t("profiles.editor.browseTitle"), t("profiles.editor.browseFilter"));
      if (path) add(path, nameFromTitle("", executableFileName(path)));
    } catch (cause) {
      toast.error(String(cause), { id: "pick-executable" });
    } finally {
      setBrowsing(false);
    }
  };

  const entryIssues = (entry: string) => [
    ...issues.filter((issue) => issue.field === "executables" && issue.entry === entry).map((issue) => t(issue.key, issue.values)),
    ...backendIssues
      .filter((issue) => issue.field === "executables" && issue.entry === entry.trim())
      .map((issue) => t("profiles.issues.backend", { message: issue.message })),
  ];

  return (
    <Group
      title={<SectionTitle icon={AppWindow} label={t("profiles.editor.programs")} changed={changed} />}
      description={t("profiles.editor.programsDescription")}
      id="profile-programs"
    >
      <div className="exe-editor">
        {draft.executables.length > 0 ? (
          <ul className="exe-list" aria-label={t("profiles.editor.programs")}>
            {draft.executables.map((entry, index) => {
              const kind = executableKind(entry);
              const problems = entryIssues(entry);
              return (
                <li key={`${entry}-${index}`} className={cx("exe-row", problems.length > 0 && "has-issue")}>
                  <span className="exe-row-main">
                    <span className="exe-value mono selectable" title={entry}>
                      {entry}
                    </span>
                    <Tag tone="neutral" title={t(kind === "path" ? "profiles.editor.byPathHint" : "profiles.editor.byNameHint")}>
                      {t(kind === "path" ? "profiles.editor.byPath" : "profiles.editor.byName")}
                    </Tag>
                    <Button
                      size="sm"
                      variant="subtle"
                      iconOnly
                      icon={X}
                      aria-label={t("profiles.editor.remove", { entry })}
                      title={t("profiles.editor.remove", { entry })}
                      onClick={() => onChange({ ...draft, executables: removeExecutable(draft.executables, index) })}
                    />
                  </span>
                  {problems.map((problem) => (
                    <span key={problem} className="field-error" role="alert">
                      {problem}
                    </span>
                  ))}
                </li>
              );
            })}
          </ul>
        ) : null}

        <div className="exe-add">
          <Button icon={Plus} variant={draft.executables.length === 0 ? "primary" : "secondary"} onClick={() => setPicking(true)}>
            {t("profiles.editor.addRunning")}
          </Button>
          <Button icon={FolderOpen} onClick={() => void browse()} loading={browsing}>
            {t("profiles.editor.browse")}
          </Button>
          <div className="exe-type">
            <label htmlFor={`${id}-typed`} className="visually-hidden">
              {t("profiles.editor.typeLabel")}
            </label>
            <input
              ref={inputRef}
              id={`${id}-typed`}
              type="text"
              className="text-input mono"
              value={typed}
              placeholder={t("profiles.editor.typePlaceholder")}
              onChange={(event) => {
                setTyped(event.target.value);
                setNote(null);
              }}
              onKeyDown={(event: KeyboardEvent) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  addTyped();
                }
              }}
              spellCheck={false}
              autoComplete="off"
            />
            <Button icon={Plus} onClick={addTyped} disabled={!typed.trim()}>
              {t("profiles.editor.add")}
            </Button>
          </div>
        </div>
        {note ? (
          <p className="field-hint" role="status">
            {note}
          </p>
        ) : null}
        <FieldErrors issues={issues} backendIssues={backendIssues} field="executables" t={t} />
        <p className="form-hint exe-help">
          <FileSearch size={14} aria-hidden="true" />
          <span>{t("profiles.editor.programsHelp")}</span>
        </p>
      </div>
      {picking ? (
        <RunningAppPicker
          isAdded={(entry) => !addExecutable(draftRef.current.executables, entry).added}
          onAdd={(entry, app) => add(entry, nameFromTitle(app.title, app.exeName))}
          onClose={() => setPicking(false)}
        />
      ) : null}
    </Group>
  );
}

// ---- Identity -------------------------------------------------------------------------

const IDENTITIES: readonly ProfileIdentity[] = ["native", "dualsense", "dualsenseEdge"];

function IdentitySection({
  value,
  onChange,
  controller,
  exitGrace,
  changed,
}: {
  value: ProfileIdentity;
  onChange: (identity: ProfileIdentity) => void;
  controller: Exclude<ProfileIdentity, "native"> | null;
  exitGrace: number;
  changed: boolean;
}) {
  const { t } = useTranslation();
  const refs = useRef<Array<HTMLButtonElement | null>>([]);
  const index = IDENTITIES.indexOf(value);

  const onKeyDown = (event: KeyboardEvent, from: number) => {
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = (from + step + IDENTITIES.length) % IDENTITIES.length;
    refs.current[next]?.focus();
    onChange(IDENTITIES[next]);
  };

  const label = (identity: ProfileIdentity): ReactNode =>
    identity === "native" ? t("profiles.editor.identityNative") : modelName(identity, t);
  const hint = (identity: ProfileIdentity) =>
    t(
      identity === "native"
        ? "profiles.editor.identityNativeHint"
        : identity === "dualsense"
          ? "profiles.editor.identityDualSenseHint"
          : "profiles.editor.identityEdgeHint",
    );

  return (
    <Group
      title={<SectionTitle icon={Gamepad2} label={t("profiles.editor.identity")} changed={changed} />}
      description={t("profiles.editor.identityDescription")}
      id="profile-identity"
    >
      <div className="identity-choices" role="radiogroup" aria-label={t("profiles.editor.identity")}>
        {IDENTITIES.map((identity, i) => {
          const checked = identity === value;
          const noOp = identityIsNoOp(identity, controller);
          return (
            <button
              key={identity}
              ref={(node) => {
                refs.current[i] = node;
              }}
              type="button"
              role="radio"
              aria-checked={checked}
              tabIndex={i === (index >= 0 ? index : 0) ? 0 : -1}
              className={cx("identity-choice", checked && "is-checked")}
              onClick={() => onChange(identity)}
              onKeyDown={(event) => onKeyDown(event, i)}
            >
              <span className="identity-choice-title">
                <span className="identity-radio" aria-hidden="true" />
                {label(identity)}
              </span>
              <span className="identity-choice-hint">{hint(identity)}</span>
              {noOp ? <Tag tone="neutral">{t("profiles.editor.noChange")}</Tag> : null}
            </button>
          );
        })}
      </div>
      <p className="form-hint identity-note">
        {value !== "native" && !identityIsNoOp(value, controller)
          ? t("profiles.editor.identityNote", { count: exitGrace })
          : t("profiles.editor.identityNoteNative")}
      </p>
    </Group>
  );
}
