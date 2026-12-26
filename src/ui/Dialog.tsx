import { useEffect, useId, useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./Button";
import { cx } from "./cx";

export interface DialogProps {
  title: ReactNode;
  description?: ReactNode;
  /** Esc, the close button, or the backdrop. Omit during a non-interruptible operation. */
  onClose?: () => void;
  /** Buttons at the bottom, primary last. */
  actions?: ReactNode;
  size?: "sm" | "md";
  className?: string;
  children?: ReactNode;
}

/**
 * A modal dialog on the native <dialog> element: focus stays inside, Esc
 * closes, the page behind is inert. Mount it to open it. The element marked
 * `data-autofocus` gets focus first.
 */
export function Dialog({ title, description, onClose, actions, size = "sm", className, children }: DialogProps) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  const onCloseRef = useRef(onClose);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) {
      return;
    }
    const previous = document.activeElement as HTMLElement | null;
    if (!dialog.open) {
      dialog.showModal?.();
    }
    // showModal focuses the first control (the close button); a dialog that
    // names its default control with data-autofocus gets that one instead.
    dialog.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    return () => {
      dialog.close?.();
      // Back to whatever opened it, if it is still there.
      if (previous?.isConnected) {
        previous.focus({ preventScroll: true });
      }
    };
  }, []);

  return (
    <dialog
      ref={ref}
      className={cx("dialog", `dialog-${size}`, className)}
      aria-labelledby={`${id}-title`}
      aria-describedby={description ? `${id}-description` : undefined}
      onCancel={(event) => {
        event.preventDefault();
        onCloseRef.current?.();
      }}
      onMouseDown={(event) => {
        // A press on the backdrop lands on the <dialog> itself.
        if (event.target === ref.current) {
          onCloseRef.current?.();
        }
      }}
    >
      <div className="dialog-panel">
        <header className="dialog-header">
          <div className="dialog-heading">
            <h2 id={`${id}-title`}>{title}</h2>
            {description ? <p id={`${id}-description`}>{description}</p> : null}
          </div>
          {onClose && <Button variant="subtle" size="sm" iconOnly icon={X} aria-label={t("common.close")} onClick={onClose} />}
        </header>
        {children ? <div className="dialog-body">{children}</div> : null}
        {actions ? <footer className="dialog-actions">{actions}</footer> : null}
      </div>
    </dialog>
  );
}

export interface ConfirmDialogProps {
  title: ReactNode;
  children?: ReactNode;
  confirmLabel: string;
  cancelLabel: string;
  /** "danger" for destructive confirmations (delete, discard). */
  tone?: "primary" | "danger";
  onConfirm: () => void;
  onCancel: () => void;
  /** An extra choice between cancel and confirm, e.g. "Save" in a discard prompt. */
  alternative?: { label: string; onSelect: () => void; loading?: boolean };
  busy?: boolean;
}

export function ConfirmDialog({
  title,
  children,
  confirmLabel,
  cancelLabel,
  tone = "primary",
  onConfirm,
  onCancel,
  alternative,
  busy = false,
}: ConfirmDialogProps) {
  return (
    <Dialog
      title={title}
      onClose={onCancel}
      actions={
        <>
          {/* A destructive choice is never the default one. */}
          <Button variant="subtle" onClick={onCancel} disabled={busy} data-autofocus={tone === "danger" ? "" : undefined}>
            {cancelLabel}
          </Button>
          {alternative ? (
            <Button onClick={alternative.onSelect} loading={alternative.loading} disabled={busy && !alternative.loading}>
              {alternative.label}
            </Button>
          ) : null}
          <Button
            variant={tone}
            onClick={onConfirm}
            loading={busy}
            disabled={alternative?.loading}
            data-autofocus={tone !== "danger" ? "" : undefined}
          >
            {confirmLabel}
          </Button>
        </>
      }
    >
      {children ? <div className="dialog-text">{children}</div> : null}
    </Dialog>
  );
}
