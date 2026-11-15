import { useTranslation } from "react-i18next";
import { useDevice } from "@/device/DeviceContext";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";

/** Saved USB settings that wait for the dongle to re-enumerate. */
export function PendingReconnectNotice() {
  const { t } = useTranslation();
  const device = useDevice();
  if (device.pendingUsbFields.length === 0 || !device.connected) {
    return null;
  }
  const fields = device.pendingUsbFields.map((field) => t(`dongle.${field}.label`)).join(t("common.listSeparator"));
  return (
    <Notice
      tone="warning"
      live
      title={t("usb.pendingTitle")}
      actions={
        <Button
          size="sm"
          onClick={() => void device.reconnectUsb()}
          loading={device.busy === "reconnecting"}
          disabled={device.phase !== "ready" || (device.busy !== null && device.busy !== "reconnecting")}
        >
          {t("usb.reconnectNow")}
        </Button>
      }
    >
      {t("usb.pendingBody", { fields })}
    </Notice>
  );
}
