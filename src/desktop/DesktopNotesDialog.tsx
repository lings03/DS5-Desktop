import { useEffect, useState } from "react";
import { Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import en from "../../docs/updates/en.md?raw";
import fr from "../../docs/updates/fr.md?raw";
import ru from "../../docs/updates/ru.md?raw";
import zh from "../../docs/updates/zh.md?raw";
import { Button } from "@/ui/Button";
import { Dialog } from "@/ui/Dialog";
import { ExternalLink } from "@/ui/ExternalLink";
import { LINKS } from "./links";
import { ReleaseNotesList } from "./ReleaseNotesList";
import { changesSince, notesLanguage } from "./releaseNotes";
import type { DesktopUpgrade } from "./updatesApi";

const history = { en, fr, ru, zh };

/** A tray update must not show or focus a window. Wait until the user opens it. */
export function DesktopNotesDialog({ upgrade, onClose }: {
  upgrade: DesktopUpgrade | null;
  onClose(): void;
}) {
  const { t, i18n } = useTranslation();
  const [opened, setOpened] = useState(() => !upgrade || (document.visibilityState !== "hidden" && document.hasFocus()));
  useEffect(() => {
    if (opened) return;
    const onFocus = () => { if (document.visibilityState !== "hidden") setOpened(true); };
    const onShow = () => { if (document.hasFocus()) onFocus(); };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onShow);
    onShow();
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, [opened]);
  if (!opened) return null;

  const language = notesLanguage(i18n.resolvedLanguage);
  const releases = changesSince(history[language], upgrade?.to ?? null, upgrade?.from ?? null);
  return (
    <Dialog
      className="desktop-notes-dialog"
      size="md"
      title={
        <span className="label-with-icon">
          <Sparkles size={18} aria-hidden="true" />
          {t(upgrade ? "updates.notes.desktop" : "updates.notes.history")}
        </span>
      }
      description={upgrade && t(upgrade.from ? "updates.notes.upgraded" : "updates.notes.current", { ...upgrade })}
      onClose={onClose}
      actions={
        <>
          <ExternalLink href={`${LINKS.client}/blob/master/docs/updates/${language}.md`} showIcon>
            {t("updates.notes.full")}
          </ExternalLink>
          <Button variant="primary" onClick={onClose} data-autofocus="">{t("updates.notes.done")}</Button>
        </>
      }
    >
      <ReleaseNotesList releases={releases} />
    </Dialog>
  );
}
