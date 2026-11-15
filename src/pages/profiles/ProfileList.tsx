import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ArrowDown, ArrowUp, Copy, Gamepad2, Keyboard, Layers, Plus, SlidersHorizontal, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { GameProfile, ProfileConfig, ProfileEngineState } from "@/desktop/profilesApi";
import {
  duplicateProfile,
  executableFileName,
  liveBadges,
  moveProfile,
  removeProfile,
  setProfileEnabled,
  summarizeProfile,
  withProfiles,
  newProfileId,
  type BackendIssue,
  type LiveBadge,
} from "@/profiles/profileModel";
import { useProfiles } from "@/profiles/ProfilesContext";
import { Button } from "@/ui/Button";
import { ConfirmDialog } from "@/ui/Dialog";
import { EmptyState } from "@/ui/EmptyState";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Switch } from "@/ui/Switch";
import { cx } from "@/ui/cx";
import { modelName } from "./profileText";

type Translate = (key: string, values?: Record<string, unknown>) => string;

export interface ProfileListProps {
  config: ProfileConfig;
  onAdd: () => void;
  onEdit: (profile: GameProfile) => void;
}

/** The profiles in priority order, with their live state and the list actions (saved at once). */
export function ProfileList({ config, onAdd, onEdit }: ProfileListProps) {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const [issues, setIssues] = useState<{ message: string; list: BackendIssue[]; ids: string[] } | null>(null);
  const [pendingDelete, setPendingDelete] = useState<GameProfile | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  /** Where keyboard focus goes once the saved list has the row at `index`. */
  const focusAfter = useRef<{ id: string; control: string; index: number } | null>(null);
  const rows = useRef(new Map<string, HTMLLIElement>());
  const list = config.profiles;

  // Keeps keyboard focus on the moved row once the saved order arrives. A
  // control that became disabled (moved to the top or bottom) hands focus to
  // the other arrow, else to the name.
  useEffect(() => {
    const target = focusAfter.current;
    if (!target || list[target.index]?.id !== target.id) return;
    focusAfter.current = null;
    const row = rows.current.get(target.id);
    const fallback = target.control === "up" ? "down" : target.control === "down" ? "up" : "edit";
    const candidates = [target.control, fallback, "edit"]
      .map((name) => row?.querySelector<HTMLElement>(`[data-control="${name}"]`))
      .filter((node): node is HTMLElement => Boolean(node) && !node!.hasAttribute("disabled"));
    candidates[0]?.focus();
  });

  const commit = async (next: GameProfile[]) => {
    if (profiles.saving) {
      // One list change at a time; the next click works on the saved order.
      return false;
    }
    const sent = withProfiles(config, next);
    const result = await profiles.save(sent);
    if (result.ok) {
      setIssues(null);
      return true;
    }
    setIssues({ message: result.message, list: result.issues, ids: sent.profiles.map((profile) => profile.id) });
    return false;
  };

  const move = (index: number, delta: number, control: string) => {
    const profile = list[index];
    const target = index + delta;
    if (!profile || target < 0 || target >= list.length) return;
    focusAfter.current = { id: profile.id, control, index: target };
    setAnnouncement(t("profiles.list.moved", { name: profile.name, position: target + 1, count: list.length }));
    void commit(moveProfile(list, index, delta));
  };

  const onRowKeyDown = (event: KeyboardEvent, index: number) => {
    if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
    event.preventDefault();
    const control = (event.target as HTMLElement).closest<HTMLElement>("[data-control]")?.dataset.control ?? "edit";
    move(index, event.key === "ArrowUp" ? -1 : 1, control);
  };

  const duplicate = (index: number) => {
    const id = newProfileId(list);
    focusAfter.current = { id, control: "edit", index: index + 1 };
    void commit(duplicateProfile(list, index, id, (name) => t("profiles.list.copyName", { name })));
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    setDeleting(true);
    const ok = await commit(removeProfile(list, pendingDelete.id));
    setDeleting(false);
    if (ok) setPendingDelete(null);
  };

  const issueFor = (id: string) => {
    if (!issues) return [];
    const index = issues.ids.indexOf(id);
    return issues.list.filter((issue) => issue.index === index);
  };
  const generalIssues = issues?.list.filter((issue) => issue.index === null) ?? [];

  if (list.length === 0) {
    return (
      <section className="card">
        <EmptyState
          icon={Layers}
          title={t("profiles.list.emptyTitle")}
          actions={
            <Button variant="primary" icon={Plus} onClick={onAdd}>
              {t("profiles.list.add")}
            </Button>
          }
        >
          <p>{t("profiles.list.emptyBody")}</p>
        </EmptyState>
      </section>
    );
  }

  return (
    <Group
      title={t("profiles.list.title")}
      description={t("profiles.list.priority")}
      icon={Layers}
      flush
      id="profiles-list"
      actions={
        <Button variant="primary" size="sm" icon={Plus} onClick={onAdd}>
          {t("profiles.list.add")}
        </Button>
      }
    >
      {issues ? (
        <Notice tone="danger" title={t("profiles.list.saveFailedTitle")} className="profile-list-notice">
          {generalIssues.length > 0 || issues.list.length === 0 ? (
            <span className="selectable">{generalIssues.map((issue) => issue.message).join("; ") || issues.message}</span>
          ) : (
            t("profiles.list.saveFailedRows")
          )}
        </Notice>
      ) : null}
      <ol className="profile-list" aria-label={t("profiles.list.title")}>
        {list.map((profile, index) => (
          <ProfileRow
            key={profile.id}
            ref={(node) => {
              if (node) rows.current.set(profile.id, node);
              else rows.current.delete(profile.id);
            }}
            profile={profile}
            index={index}
            count={list.length}
            state={profiles.state}
            issues={issueFor(profile.id)}
            t={t}
            onEdit={() => onEdit(profile)}
            onToggle={(enabled) => void commit(setProfileEnabled(list, profile.id, enabled))}
            onMove={(delta, control) => move(index, delta, control)}
            onDuplicate={() => duplicate(index)}
            onDelete={() => setPendingDelete(profile)}
            onKeyDown={(event) => onRowKeyDown(event, index)}
          />
        ))}
      </ol>
      <p className="visually-hidden" role="status" aria-live="polite">
        {announcement}
      </p>
      {pendingDelete ? (
        <ConfirmDialog
          title={t("profiles.list.deleteTitle", { name: pendingDelete.name })}
          confirmLabel={t("profiles.list.deleteConfirm")}
          cancelLabel={t("profiles.common.cancel")}
          tone="danger"
          busy={deleting}
          onConfirm={() => void confirmDelete()}
          onCancel={() => setPendingDelete(null)}
        >
          {t("profiles.list.deleteBody")}
        </ConfirmDialog>
      ) : null}
    </Group>
  );
}

interface ProfileRowProps {
  profile: GameProfile;
  index: number;
  count: number;
  state: ProfileEngineState | null;
  issues: BackendIssue[];
  t: Translate;
  onEdit: () => void;
  onToggle: (enabled: boolean) => void;
  onMove: (delta: number, control: string) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onKeyDown: (event: KeyboardEvent) => void;
  ref?: (node: HTMLLIElement | null) => void;
}

const VISIBLE_EXECUTABLES = 3;

function ProfileRow({
  profile,
  index,
  count,
  state,
  issues,
  t,
  onEdit,
  onToggle,
  onMove,
  onDuplicate,
  onDelete,
  onKeyDown,
  ref,
}: ProfileRowProps) {
  const summary = summarizeProfile(profile);
  const badges = profile.enabled ? liveBadges(state, profile.id) : [];
  const nameId = `profile-${profile.id}-name`;
  const shown = profile.executables.slice(0, VISIBLE_EXECUTABLES);
  const hidden = profile.executables.length - shown.length;
  const effects: Array<{ key: string; icon: typeof Gamepad2; label: string }> = [];
  if (summary.identity) {
    effects.push({ key: "identity", icon: Gamepad2, label: t("profiles.list.emulates", { model: modelName(summary.identity, t) }) });
  }
  if (summary.remapChanges !== null) {
    effects.push({
      key: "remap",
      icon: SlidersHorizontal,
      label:
        summary.remapChanges === 0 ? t("profiles.list.customButtonsNone") : t("profiles.list.customButtons", { count: summary.remapChanges }),
    });
  }
  if (summary.shortcutSlots !== null) {
    effects.push({ key: "shortcuts", icon: Keyboard, label: t("profiles.list.customShortcuts", { count: summary.shortcutSlots }) });
  }

  return (
    <li
      ref={ref}
      className={cx("profile-row", !profile.enabled && "is-off", badges.length > 0 && "is-live", issues.length > 0 && "has-issue")}
      onKeyDown={onKeyDown}
      aria-labelledby={nameId}
    >
      <span className="profile-rank tabular" aria-hidden="true">
        {index + 1}
      </span>
      <div className="profile-main">
        <div className="profile-title">
          <button type="button" id={nameId} className="profile-name" data-control="edit" onClick={onEdit}>
            {profile.name}
          </button>
          {!profile.enabled ? <Tag>{t("profiles.list.disabledTag")}</Tag> : null}
          {badges.map((badge) => (
            <LiveTag key={badge.kind} badge={badge} t={t} />
          ))}
        </div>
        <p className="profile-exes">
          {profile.executables.length === 0 ? (
            <span className="profile-exes-none">{t("profiles.list.noPrograms")}</span>
          ) : (
            <>
              {shown.map((entry, i) => (
                <span key={`${entry}-${i}`} className="profile-exe mono" title={entry}>
                  {executableFileName(entry)}
                </span>
              ))}
              {hidden > 0 ? <span className="profile-exes-more">{t("profiles.list.moreExecutables", { count: hidden })}</span> : null}
            </>
          )}
        </p>
        <ul className="profile-effects" aria-label={t("profiles.list.effects")}>
          {effects.length === 0 ? (
            <li className="profile-effect is-none">{t("profiles.list.doesNothing")}</li>
          ) : (
            effects.map(({ key, icon: Icon, label }) => (
              <li key={key} className="profile-effect">
                <Icon size={13} aria-hidden="true" />
                {label}
              </li>
            ))
          )}
        </ul>
        {issues.length > 0 ? (
          <p className="field-error selectable" role="alert">
            {issues.map((issue) => (issue.entry ? `${issue.entry}: ${issue.message}` : issue.message)).join("; ")}
          </p>
        ) : null}
      </div>
      <div className="profile-side">
        <Switch
          checked={profile.enabled}
          onChange={onToggle}
          aria-label={t("profiles.list.enable", { name: profile.name })}
        />
        <div className="profile-tools">
          <Button
            size="sm"
            variant="subtle"
            iconOnly
            icon={ArrowUp}
            data-control="up"
            aria-label={t("profiles.list.moveUp", { name: profile.name })}
            title={`${t("profiles.list.moveUp", { name: profile.name })} (Alt+↑)`}
            disabled={index === 0}
            onClick={() => onMove(-1, "up")}
          />
          <Button
            size="sm"
            variant="subtle"
            iconOnly
            icon={ArrowDown}
            data-control="down"
            aria-label={t("profiles.list.moveDown", { name: profile.name })}
            title={`${t("profiles.list.moveDown", { name: profile.name })} (Alt+↓)`}
            disabled={index === count - 1}
            onClick={() => onMove(1, "down")}
          />
          <Button
            size="sm"
            variant="subtle"
            iconOnly
            icon={Copy}
            data-control="duplicate"
            aria-label={t("profiles.list.duplicate", { name: profile.name })}
            title={t("profiles.list.duplicate", { name: profile.name })}
            onClick={onDuplicate}
          />
          <Button
            size="sm"
            variant="subtle"
            iconOnly
            icon={Trash2}
            className="btn-danger-subtle"
            data-control="delete"
            aria-label={t("profiles.list.delete", { name: profile.name })}
            title={t("profiles.list.delete", { name: profile.name })}
            onClick={onDelete}
          />
        </div>
      </div>
    </li>
  );
}

export function LiveTag({ badge, t }: { badge: LiveBadge; t: Translate }) {
  switch (badge.kind) {
    case "emulating":
      return (
        <Tag tone="success">
          <span className="live-dot" aria-hidden="true" />
          {t("profiles.live.emulating", { model: modelName(badge.model, t) })}
        </Tag>
      );
    case "running":
      return (
        <Tag tone="success">
          <span className="live-dot" aria-hidden="true" />
          {t("profiles.live.running")}
        </Tag>
      );
    case "lingering":
      return <Tag tone="warning">{t("profiles.live.lingering")}</Tag>;
    case "mapping":
      return (
        <Tag tone="info">
          <span className="live-dot" aria-hidden="true" />
          {t("profiles.live.mapping")}
        </Tag>
      );
  }
}
