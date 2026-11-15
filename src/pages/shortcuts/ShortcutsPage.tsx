import { useMemo } from "react";
import { ArrowRight } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import { UnsavedBar } from "@/components/UnsavedBar";
import { useDevice, useDrafts } from "@/device/DeviceContext";
import { ShortcutsEditor } from "@/editors/shortcuts/ShortcutsEditor";
import { allSlotsValid } from "@/editors/shortcuts/shortcutModel";
import { SHORTCUT_ACTION_BT_DISCONNECT, isShortcutDisabled } from "@/protocol/buttons";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { toast } from "@/ui/toast";
import { PendingReconnectNotice } from "@/pages/dongle/PendingReconnectNotice";
import { DeviceGate } from "@/pages/shared/DeviceGate";
import { ProfileOverrideNotice } from "@/pages/shared/ProfileOverrideNotice";

/** The global shortcut slots: the shortcuts editor bound to the dongle. */
export function ShortcutsPage() {
  const { t } = useTranslation();
  const { navigate } = useApp();
  const device = useDevice();
  const { shortcuts } = useDrafts();
  const saving = device.busy === "savingShortcuts";
  const editable = shortcuts.editable && device.phase === "ready" && !saving;
  const draft = shortcuts.draft;
  const changedSlots = useMemo(() => new Set(shortcuts.changed.map(Number)), [shortcuts.changed]);

  const config = device.config;
  const keyboardInterface = config ? config.enableKeyboard || config.enableWake || config.sleepOnDock : true;
  const needsKeyboard = draft?.some((slot) => !isShortcutDisabled(slot) && slot.action !== SHORTCUT_ACTION_BT_DISCONNECT);
  const valid = draft ? allSlotsValid(draft) : true;

  const save = async () => {
    if (draft && (await device.saveShortcuts(draft))) {
      toast.success(t("staged.saved"), { id: "shortcuts-saved" });
    }
  };

  return (
    <Page
      title={t("shortcuts.title")}
      description={t("shortcuts.description")}
      wide
      footer={
        <UnsavedBar
          count={shortcuts.changed.length}
          saving={saving}
          onSave={() => void save()}
          onDiscard={shortcuts.discard}
          blockedReason={
            !shortcuts.editable ? t("staged.blockedDisconnected") : valid ? null : t("shortcuts.blockedInvalid")
          }
        />
      }
    >
      <DeviceGate hasDraft={draft !== null} dirtyCount={shortcuts.changed.length}>
        <div className="stack-lg">
          {!keyboardInterface && needsKeyboard ? (
            <Notice
              tone="warning"
              title={t("shortcuts.keyboardOffTitle")}
              actions={
                <Button size="sm" icon={ArrowRight} onClick={() => navigate("dongle")}>
                  {t("nav.dongle")}
                </Button>
              }
            >
              {t("shortcuts.keyboardOffBody")}
            </Notice>
          ) : null}
          <PendingReconnectNotice />
          <ProfileOverrideNotice part="shortcuts" />
          {draft ? (
            <ShortcutsEditor
              value={draft}
              onChange={shortcuts.edit}
              input={editable ? device.controllerInput : null}
              disabled={!editable}
              changedSlots={changedSlots}
            />
          ) : null}
        </div>
      </DeviceGate>
    </Page>
  );
}
