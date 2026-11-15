import { useCallback, useEffect, useId, useMemo, useState } from "react";
import { AppWindow, Check, RefreshCw, Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { RunningApp } from "@/desktop/profilesApi";
import { filterRunningApps } from "@/profiles/profileModel";
import { useProfiles } from "@/profiles/ProfilesContext";
import { Button } from "@/ui/Button";
import { Dialog } from "@/ui/Dialog";
import { Spinner } from "@/ui/Spinner";
import { cx } from "@/ui/cx";

export interface RunningAppPickerProps {
  /** Entries already in the profile (exact strings), to mark them as added. */
  isAdded: (entry: string) => boolean;
  /** `entry` is the file name, or the full path when the user asked for the exact file. */
  onAdd: (entry: string, app: RunningApp) => void;
  onClose: () => void;
}

/** "Add a running app": a searchable list of programs with a visible window. */
export function RunningAppPicker({ isAdded, onAdd, onClose }: RunningAppPickerProps) {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const [apps, setApps] = useState<RunningApp[] | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [usePath, setUsePath] = useState(false);
  const id = useId();

  const load = useCallback(() => {
    setFailed(null);
    setApps(null);
    profiles
      .listRunningApps()
      .then(setApps)
      .catch((cause) => {
        setApps([]);
        setFailed(String(cause));
      });
    // Loads once (and on Refresh): the context value changes with every engine event.
  }, []);

  useEffect(() => load(), [load]);

  const shown = useMemo(() => filterRunningApps(apps ?? [], query), [apps, query]);
  const entryFor = (app: RunningApp) => (usePath && app.path ? app.path : app.exeName);

  return (
    <Dialog
      title={t("profiles.picker.title")}
      description={t("profiles.picker.description")}
      onClose={onClose}
      size="md"
      className="app-picker"
      actions={
        <>
          <Button variant="subtle" icon={RefreshCw} onClick={load} disabled={apps === null}>
            {t("profiles.picker.refresh")}
          </Button>
          <Button variant="primary" onClick={onClose}>
            {t("profiles.picker.done")}
          </Button>
        </>
      }
    >
      <label className="search-field">
        <Search size={14} aria-hidden="true" />
        <span className="visually-hidden">{t("profiles.picker.search")}</span>
        <input
          type="search"
          className="text-input"
          value={query}
          placeholder={t("profiles.picker.searchPlaceholder")}
          onChange={(event) => setQuery(event.target.value)}
          aria-controls={`${id}-list`}
          data-autofocus=""
          spellCheck={false}
        />
      </label>
      <label className="check-row">
        <input type="checkbox" checked={usePath} onChange={(event) => setUsePath(event.target.checked)} />
        <span>
          <span className="check-row-label">{t("profiles.picker.usePath")}</span>
          <span className="check-row-hint">{t("profiles.picker.usePathHint")}</span>
        </span>
      </label>
      <div className="app-list-frame">
        {apps === null ? (
          <div className="loading-block" role="status">
            <Spinner size={16} />
            <span>{t("profiles.picker.loading")}</span>
          </div>
        ) : shown.length === 0 ? (
          <p className="app-list-empty" role="status">
            {failed
              ? t("profiles.picker.failed", { message: failed })
              : apps.length === 0
                ? t("profiles.picker.empty")
                : t("profiles.picker.noMatch", { query: query.trim() })}
          </p>
        ) : (
          <ul className="app-list" id={`${id}-list`} aria-label={t("profiles.picker.title")}>
            {shown.map((app) => {
              const entry = entryFor(app);
              const added = isAdded(entry);
              const pathMissing = usePath && !app.path;
              return (
                <li key={`${app.exeName}-${app.path ?? ""}-${app.title}`}>
                  <button
                    type="button"
                    className={cx("app-item", added && "is-added")}
                    onClick={() => onAdd(entry, app)}
                    disabled={added}
                  >
                    <span className="app-item-icon" aria-hidden="true">
                      {added ? <Check size={16} /> : <AppWindow size={16} />}
                    </span>
                    <span className="app-item-text">
                      <strong>{app.title || app.exeName}</strong>
                      <span className="mono" title={app.path ?? undefined}>
                        {usePath && app.path ? app.path : app.exeName}
                      </span>
                      {pathMissing ? <span className="app-item-note">{t("profiles.picker.noPath")}</span> : null}
                    </span>
                    <span className="app-item-action">{added ? t("profiles.picker.added") : t("profiles.picker.add")}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </Dialog>
  );
}
