import type { ReactNode } from "react";
import { ArrowRight, Unplug } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import { useDevice } from "@/device/DeviceContext";
import { Button } from "@/ui/Button";
import { EmptyState } from "@/ui/EmptyState";
import { Notice } from "@/ui/Notice";
import { Spinner } from "@/ui/Spinner";

/**
 * The states around an editor page: nothing to edit yet, loading, and a
 * dongle that went away while edits were pending (they stay; the editor is
 * read-only until it is back).
 */
export function DeviceGate({
  hasDraft,
  dirtyCount,
  children,
}: {
  hasDraft: boolean;
  dirtyCount: number;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const { navigate } = useApp();
  const device = useDevice();
  const waiting = device.phase === "connecting" || device.phase === "loading" || device.phase === "reconnecting";

  if (!hasDraft) {
    if (waiting) {
      return (
        <div className="loading-block" role="status">
          <Spinner size={18} />
          <span>{t(device.phase === "reconnecting" ? "status.reconnecting" : "status.reading")}</span>
        </div>
      );
    }
    if (device.connected && device.loadError) {
      return (
        <Notice
          tone="danger"
          title={t("errors.readFailed")}
          actions={
            <Button size="sm" onClick={() => void device.reload()} loading={device.busy === "reloading"}>
              {t("common.retry")}
            </Button>
          }
        >
          {device.loadError}
        </Notice>
      );
    }
    return (
      <EmptyState
        icon={Unplug}
        title={t("gate.noControllerTitle")}
        actions={
          <Button variant="secondary" icon={ArrowRight} onClick={() => navigate("overview")}>
            {t("gate.howToConnect")}
          </Button>
        }
      >
        {t("gate.noControllerBody")}
      </EmptyState>
    );
  }

  return (
    <>
      {!device.connected ? (
        <Notice tone={waiting ? "info" : "warning"} live title={t(waiting ? "status.reconnecting" : "gate.disconnectedTitle")}>
          {dirtyCount > 0 ? t("gate.keptEdits", { count: dirtyCount }) : t("gate.readOnly")}
        </Notice>
      ) : null}
      {children}
    </>
  );
}
