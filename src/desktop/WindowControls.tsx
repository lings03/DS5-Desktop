import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Window as TauriWindow } from "@tauri-apps/api/window";

export type MainWindow = Pick<TauriWindow, "minimize" | "toggleMaximize" | "isMaximized" | "close">;

export function WindowControls({ main }: { main: MainWindow }) {
  const { t } = useTranslation();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    // Dragging, double-clicking the logo, and Win+Arrow also change this state.
    const sync = () => void main.isMaximized().then(setMaximized);
    sync();
    window.addEventListener("resize", sync);
    return () => window.removeEventListener("resize", sync);
  }, [main]);

  const minimize = t("window.minimize");
  const toggle = t(maximized ? "window.restore" : "window.maximize");
  const close = t("common.close");
  return (
    <div className="window-controls" data-tauri-drag-region>
      <button type="button" title={minimize} aria-label={minimize} onClick={() => void main.minimize()}>
        <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6.5h10" /></svg>
      </button>
      <button type="button" title={toggle} aria-label={toggle} onClick={() => void main.toggleMaximize()}>
        <svg viewBox="0 0 12 12" aria-hidden="true">
          {maximized ? (
            <>
              <path d="M3.5 3.5V2a1 1 0 0 1 1-1h5.5a1 1 0 0 1 1 1v5.5a1 1 0 0 1-1 1H8.5" />
              <rect x="1" y="3.5" width="7.5" height="7.5" rx="1" />
            </>
          ) : <rect x="1.5" y="1.5" width="9" height="9" rx="1" />}
        </svg>
      </button>
      {/* close() goes through the existing close-to-tray and unsaved-edits handler. */}
      <button type="button" className="window-close" title={close} aria-label={close} onClick={() => void main.close()}>
        <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 1l10 10M11 1 1 11" /></svg>
      </button>
    </div>
  );
}
