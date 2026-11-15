import { useEffect, useRef } from "react";
import { RotateCw, Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/ui/Button";
import { cx } from "@/ui/cx";

export interface UnsavedBarProps {
  /** Number of changed fields / slots / buttons. */
  count: number;
  saving: boolean;
  onSave: () => void;
  onDiscard: () => void;
  /** Why saving is not possible right now (invalid draft, no dongle); disables the button. */
  blockedReason?: string | null;
  /** Replaces the "n unsaved changes" text. */
  message?: string;
  /** Replaces "Apply & save" and its hint (saving somewhere other than the dongle). */
  saveLabel?: string;
  saveHint?: string;
}

/**
 * The staged-edit bar: appears once there is something to apply. Ctrl+S
 * applies, like any desktop editor.
 */
export function UnsavedBar({
  count,
  saving,
  onSave,
  onDiscard,
  blockedReason = null,
  message,
  saveLabel,
  saveHint,
}: UnsavedBarProps) {
  const { t } = useTranslation();
  const visible = count > 0;
  const saveRef = useRef(onSave);

  useEffect(() => {
    saveRef.current = onSave;
  }, [onSave]);

  useEffect(() => {
    if (!visible || blockedReason || saving) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        saveRef.current();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [visible, blockedReason, saving]);

  if (!visible) {
    return null;
  }

  return (
    <div className="action-bar" role="region" aria-label={t("staged.barLabel")}>
      <div className="action-bar-text" aria-live="polite">
        <span className="changed-dot" aria-hidden="true" />
        <span>
          <strong>{message ?? t("staged.unsavedCount", { count })}</strong>
          {blockedReason ? <span className="action-bar-sub">{blockedReason}</span> : null}
        </span>
      </div>
      <div className="action-bar-actions">
        <Button variant="subtle" icon={Undo2} onClick={onDiscard} disabled={saving}>
          {t("staged.discard")}
        </Button>
        <Button
          variant="primary"
          onClick={onSave}
          loading={saving}
          disabled={Boolean(blockedReason)}
          title={blockedReason ?? saveHint ?? t("staged.saveHint")}
        >
          {saveLabel ?? t("staged.save")}
        </Button>
      </div>
    </div>
  );
}

/** After a save that only takes effect once the dongle re-enumerates. */
export function ReconnectBar({
  fields,
  busy,
  onReconnect,
  onDismiss,
}: {
  fields: string[];
  busy: boolean;
  onReconnect: () => void;
  onDismiss: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={cx("action-bar", "action-bar-info")} role="region" aria-label={t("usb.barLabel")}>
      <div className="action-bar-text" aria-live="polite">
        <RotateCw size={16} aria-hidden="true" className="action-bar-icon" />
        <span>
          <strong>{t("usb.savedNeedsReconnect")}</strong>
          <span className="action-bar-sub">{t("usb.fieldsWaiting", { fields: fields.join(t("common.listSeparator")) })}</span>
        </span>
      </div>
      <div className="action-bar-actions">
        <Button variant="subtle" onClick={onDismiss} disabled={busy}>
          {t("usb.later")}
        </Button>
        <Button variant="primary" onClick={onReconnect} loading={busy}>
          {t("usb.reconnectNow")}
        </Button>
      </div>
    </div>
  );
}
