import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/ui/Button";
import { Dialog } from "@/ui/Dialog";
import { Spinner } from "@/ui/Spinner";
import { toast } from "@/ui/toast";
import { flashing, updateErrorKey, type DesktopUpdate, type FirmwareInstall, type FirmwareProgress, type UpdatesBackend } from "./updatesApi";

export interface UpdatesState {
  backend: UpdatesBackend;
  desktop: DesktopUpdate | null;
  firmware: FirmwareProgress | null;
  blocked: "unsaved" | "busy" | null;
  dismissFirmwareResult(): void;
  checkDesktop(): Promise<void>;
  downloadDesktop(version: string): Promise<void>;
  installDesktop(version: string): Promise<void>;
  installFirmware(target: FirmwareInstall, canReboot: boolean): Promise<void>;
}

const UpdatesContext = createContext<UpdatesState | null>(null);

export function useUpdates() {
  return useContext(UpdatesContext);
}

/** Stay mounted across navigation, including a BOOTSEL disconnect and a tray restore. */
export function UpdatesProvider({ backend, blocked, children }: {
  backend: UpdatesBackend | null;
  blocked: UpdatesState["blocked"];
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [desktop, setDesktop] = useState<DesktopUpdate | null>(null);
  const [firmware, setFirmware] = useState<FirmwareProgress | null>(null);
  const [autoReboot, setAutoReboot] = useState(false);
  useEffect(() => {
    if (!backend) return;
    let active = true;
    const offDesktop = backend.subscribeDesktop(setDesktop);
    const offFirmware = backend.subscribeFirmware(setFirmware);
    void backend.desktopStatus().then((value) => active && setDesktop((current) => current ?? value)).catch(() => undefined);
    void backend.firmwareProgress().then((value) => active && setFirmware((current) => current ?? value)).catch(() => undefined);
    return () => {
      active = false;
      offDesktop();
      offFirmware();
    };
  }, [backend]);

  if (!backend) return children;

  const desktopError = async (cause: unknown) => {
    // A timer can win the lock, or a blocked restart can leave the download ready.
    const status = await backend.desktopStatus().catch(() => null);
    setDesktop({
      latest: null, available: false, lastChecked: null, phase: "error", ...status,
      error: status?.error ?? String(cause),
    });
  };
  const state: UpdatesState = {
    backend, desktop, firmware, blocked,
    dismissFirmwareResult() {
      if (!flashing(firmware)) setFirmware({ phase: "idle", error: null });
    },
    async checkDesktop() {
      setDesktop((current) => current && { ...current, phase: "checking", error: null });
      await backend.checkDesktop().then(setDesktop, desktopError);
    },
    async downloadDesktop(version) {
      setDesktop((current) => current && { ...current, phase: "downloading", error: null });
      await backend.downloadDesktop(version).then(setDesktop, desktopError);
    },
    async installDesktop(version) {
      if (blocked || desktop?.phase !== "ready" || desktop.latest !== version) return;
      setDesktop((current) => current && { ...current, phase: "installing", error: null });
      await backend.installDesktop(version).catch(desktopError);
    },
    async installFirmware(target, canReboot) {
      if (blocked) return;
      setAutoReboot(canReboot);
      setFirmware({ phase: "downloading", error: null });
      try {
        await backend.installFirmware(target);
        setFirmware({ phase: "written", error: null });
      } catch (cause) {
        setFirmware({ phase: String(cause) === "cancelled" ? "cancelled" : "error", error: String(cause) });
      }
    },
  };

  const cancel = () => void backend.cancelFirmware().catch((cause) => toast.error(t(updateErrorKey(cause))));

  return (
    <UpdatesContext.Provider value={state}>
      {children}
      {firmware && flashing(firmware) && (
        <Dialog
          title={t("updates.firmware.title")}
          actions={firmware.phase === "waiting" && <Button onClick={cancel}>{t("updates.cancel")}</Button>}
        >
          <div className="label-with-icon" role="status">
            <Spinner />
            {t(`updates.progress.${firmware.phase}`)}
          </div>
          <p className="form-hint">
            {t(firmware.phase === "waiting" && !autoReboot ? "updates.firmware.waitingHelp" : "updates.firmware.doNotDisconnect")}
          </p>
        </Dialog>
      )}
    </UpdatesContext.Provider>
  );
}
