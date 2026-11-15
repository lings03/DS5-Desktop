import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/ui/Dialog";
import { onDesktopEvent } from "./api";
import { isDesktopRuntime } from "./runtime";

export const EVENT_QUIT_REQUESTED = "ds5://quit-requested";

/**
 * Desktop: tells the backend whether there are unsaved edits, and answers its
 * "quit with unsaved edits?" request. Returns the dialog to render (or null).
 * The browser build guards with `beforeunload` instead.
 */
export function useQuitGuard(dirty: boolean) {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const desktop = isDesktopRuntime();

  useEffect(() => {
    if (!desktop) return;
    void invoke("set_unsaved_changes", { unsaved: dirty }).catch(() => undefined);
  }, [desktop, dirty]);

  useEffect(() => {
    if (!desktop) return;
    return onDesktopEvent<null>(EVENT_QUIT_REQUESTED, () => setAsking(true));
  }, [desktop]);

  if (!asking) {
    return null;
  }
  return (
    <ConfirmDialog
      title={t("quit.title")}
      confirmLabel={t("quit.confirm")}
      cancelLabel={t("quit.cancel")}
      tone="danger"
      onConfirm={() => void invoke("quit_app").catch(() => undefined)}
      onCancel={() => {
        setAsking(false);
        // Re-arms the question for the next Quit.
        void invoke("set_unsaved_changes", { unsaved: dirty }).catch(() => undefined);
      }}
    >
      {t("quit.body")}
    </ConfirmDialog>
  );
}
