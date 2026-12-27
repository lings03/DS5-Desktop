import { useState } from "react";
import { Bluetooth, BluetoothConnected, Gamepad2, Trash2, Unplug } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import type { ManagePairing, PairingAction } from "@/desktop/api";
import { useUpdates } from "@/desktop/Updates";
import { useDevice } from "@/device/DeviceContext";
import { modelKey } from "@/device/identity";
import { DeviceGate } from "@/pages/shared/DeviceGate";
import type { DonglePairings } from "@/protocol/status";
import { Button } from "@/ui/Button";
import { ConfirmDialog } from "@/ui/Dialog";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { SettingRow } from "@/ui/SettingRow";

function mac(address: number[]) {
  return address.map((byte) => byte.toString(16).padStart(2, "0")).join(":").toUpperCase();
}

export function PairingsPage() {
  const { t } = useTranslation();
  const { navigate } = useApp();
  const updates = useUpdates();
  const { phase, status, managePairing } = useDevice();
  return (
    <Page title={t("pairings.title")} description={t("pairings.description")}>
      <DeviceGate hasDraft={phase === "ready"} dirtyCount={0}>
        {!status ? (
          <Notice live>{t("status.reading")}</Notice>
        ) : status.pairings && managePairing ? (
          <PairingList list={status.pairings} manage={managePairing} />
        ) : (
          <Notice
            tone="warning"
            actions={updates && <Button onClick={() => navigate("firmware")}>{t("updates.firmware.title")}</Button>}
          >
            {t("pairings.unsupported")}
          </Notice>
        )}
      </DeviceGate>
    </Page>
  );
}

function PairingList({ list, manage }: { list: DonglePairings; manage: ManagePairing }) {
  const { t } = useTranslation();
  const { busy, identity } = useDevice();
  const { active, saved, capacity } = list;
  const activeMac = active && mac(active);
  const storedAddresses = new Set(saved.map(mac));
  const rows = active ? [active, ...saved.filter((address) => mac(address) !== activeMac)] : saved;
  const disabled = !!busy || list.busy;

  return (
    <>
      <Group
        id="paired-controllers" title={t("pairings.saved")} icon={Gamepad2} flush
        actions={
          <div className="pairing-capacity" aria-live="polite">
            <span>{saved.length} / {capacity}</span>
            <span className="pairing-meter" aria-hidden="true">
              {Array.from({ length: capacity }, (_, i) => <i key={i} className={i < saved.length ? "filled" : ""} />)}
            </span>
          </div>
        }
      >
        {rows.length === 0 && <p className="card-padded">{t("pairings.empty")}</p>}
        {rows.map((address) => {
          const id = mac(address);
          const online = id === activeMac;
          const stored = storedAddresses.has(id);
          const actions: PairingAction[] = [];
          if (online) actions.push("disconnect");
          if (stored) actions.push(online ? "unpair" : "remove");
          return (
            <SettingRow
              key={id}
              label={online && identity ? t(modelKey(identity.real)) : t("pairings.controller")}
              tags={
                <>
                  <Tag tone={online ? "success" : "neutral"} icon={online ? BluetoothConnected : undefined}>
                    {t(online ? "status.connected" : "status.notConnected")}
                  </Tag>
                  {!stored && !list.busy && <Tag tone="warning">{t("pairings.unsaved")}</Tag>}
                </>
              }
              description={<span className="mono selectable">{id}</span>}
              control={({ descriptionId }) => (
                <div className="pairing-actions">
                  {actions.map((action) => (
                    <PairingButton key={action} action={action} address={address} manage={manage}
                      disabled={disabled} descriptionId={descriptionId} />
                  ))}
                </div>
              )}
            />
          );
        })}
      </Group>
      <Notice icon={Bluetooth} live>{list.busy ? t("pairings.closing") : t("pairings.hint")}</Notice>
    </>
  );
}

// A change of address, action or USB session invalidates an open confirmation.
function PairingButton({ action, address, manage, disabled, descriptionId }: {
  action: PairingAction;
  address: number[];
  manage: ManagePairing;
  disabled: boolean;
  descriptionId: string;
}) {
  const { t } = useTranslation();
  const [pending, setPending] = useState<{ manage: ManagePairing } | null>(null);
  const label = t(`pairings.${action}`);
  return (
    <>
      <Button icon={action === "disconnect" ? Unplug : Trash2} disabled={disabled} aria-describedby={descriptionId}
        onClick={() => setPending({ manage })}>
        {label}
      </Button>
      {pending?.manage === manage && !disabled && (
        <ConfirmDialog
          title={t(`pairings.confirm.${action}`, { address: mac(address) })}
          tone={action === "disconnect" ? "primary" : "danger"}
          confirmLabel={label}
          cancelLabel={t("updates.cancel")}
          onCancel={() => setPending(null)}
          onConfirm={() => {
            setPending(null);
            void manage(action, address);
          }}
        >
          {t(`pairings.effect.${action}`)}
        </ConfirmDialog>
      )}
    </>
  );
}
