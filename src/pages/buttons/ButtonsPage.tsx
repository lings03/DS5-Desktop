import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { UnsavedBar } from "@/components/UnsavedBar";
import { useDevice, useDrafts } from "@/device/DeviceContext";
import { RemapEditor } from "@/editors/remap/RemapEditor";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import { Page } from "@/ui/Page";
import { toast } from "@/ui/toast";
import { DeviceGate } from "@/pages/shared/DeviceGate";
import { ProfileOverrideNotice } from "@/pages/shared/ProfileOverrideNotice";

/** The global button remap: the remap editor bound to the table stored on the dongle. */
export function ButtonsPage() {
  const { t } = useTranslation();
  const device = useDevice();
  const { remap } = useDrafts();
  const realModel = device.identity?.real ?? null;
  const [model, setModel] = useState<ControllerModel>(realModel ?? "dualsense");
  const saving = device.busy === "savingRemap";
  const editable = remap.editable && device.phase === "ready" && !saving;

  useEffect(() => {
    if (realModel) {
      setModel(realModel);
    }
  }, [realModel]);

  const save = async () => {
    if (remap.draft && (await device.saveRemap(remap.draft))) {
      toast.success(t("staged.saved"), { id: "remap-saved" });
    }
  };

  return (
    <Page
      title={t("buttonsPage.title")}
      description={t("buttonsPage.description")}
      wide
      footer={
        <UnsavedBar
          count={remap.changed.length}
          saving={saving}
          onSave={() => void save()}
          onDiscard={remap.discard}
          blockedReason={remap.editable ? null : t("staged.blockedDisconnected")}
        />
      }
    >
      <ProfileOverrideNotice part="remap" />
      <DeviceGate hasDraft={remap.draft !== null} dirtyCount={remap.changed.length}>
        {remap.draft ? (
          <RemapEditor
            value={remap.draft}
            onChange={remap.edit}
            model={model}
            onModelChange={setModel}
            input={editable ? device.controllerInput : null}
            disabled={!editable}
          />
        ) : null}
      </DeviceGate>
    </Page>
  );
}
