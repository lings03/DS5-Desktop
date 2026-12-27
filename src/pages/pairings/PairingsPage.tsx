import { useId, useState } from "react";
import { Bluetooth, BluetoothConnected, Gamepad2, Pencil, Trash2, Unplug } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import type { ManagePairing, PairingAction } from "@/desktop/api";
import { useUpdates } from "@/desktop/Updates";
import { useDevice } from "@/device/DeviceContext";
import { COLORS, mac, type ColorChoice } from "@/device/controllerNames";
import { DeviceGate } from "@/pages/shared/DeviceGate";
import type { DonglePairings } from "@/protocol/status";
import { Button } from "@/ui/Button";
import { ConfirmDialog, Dialog } from "@/ui/Dialog";
import { Group } from "@/ui/Group";
import { Notice, Tag } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";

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
  const { busy, controllerNames } = useDevice();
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
          const controller = controllerNames.get(id);
          const online = id === activeMac;
          const stored = storedAddresses.has(id);
          const actions: PairingAction[] = [];
          if (online) actions.push("disconnect");
          if (stored) actions.push(online ? "unpair" : "remove");
          return (
            <SettingRow
              key={id}
              label={controller.title}
              tags={
                <>
                  <ControllerEditor address={id} disabled={disabled} />
                  <Tag tone={online ? "success" : "neutral"} icon={online ? BluetoothConnected : undefined}>
                    {t(online ? "status.connected" : "status.notConnected")}
                  </Tag>
                  {!stored && !list.busy && <Tag tone="warning">{t("pairings.unsaved")}</Tag>}
                </>
              }
              description={
                <>
                  {controller.nickname && <span>{controller.defaultName(controller.color)} · </span>}
                  <span className="mono selectable">{id}</span>
                </>
              }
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

function ControllerEditor({ address, disabled }: { address: string; disabled: boolean }) {
  const { t } = useTranslation();
  const { controllerNames } = useDevice();
  const controller = controllerNames.get(address);
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [color, setColor] = useState<ColorChoice>("auto");
  const [failed, setFailed] = useState(false);
  const form = useId();
  const edit = t("pairings.edit", { name: controller.title });
  const auto = controller.automatic ? t("pairings.detected", { color: controller.automatic }) : t("common.auto");

  return (
    <>
      <Button
        icon={Pencil} iconOnly size="sm" variant="subtle" className="pairing-edit"
        title={edit} aria-label={edit} disabled={disabled}
        onClick={() => {
          setName(controller.nickname);
          setColor(controller.color);
          setFailed(false);
          setOpen(true);
        }}
      />
      {open && !disabled && (
        <Dialog
          title={t("pairings.editTitle")}
          description={address}
          onClose={() => setOpen(false)}
          actions={
            <>
              <Button variant="subtle" onClick={() => { setName(""); setColor("auto"); }}>{t("pairings.reset")}</Button>
              <Button onClick={() => setOpen(false)}>{t("updates.cancel")}</Button>
              <Button type="submit" form={form} variant="primary">{t("pairings.save")}</Button>
            </>
          }
        >
          <form id={form} className="pairing-editor" onSubmit={(event) => {
            event.preventDefault();
            if (controllerNames.save(address, name, color)) setOpen(false);
            else setFailed(true);
          }}>
            <label>
              <span className="field-label">{t("pairings.nickname")}</span>
              <input
                className="text-input" data-autofocus="" value={name} maxLength={32} autoComplete="off"
                onInput={(event) => setName(event.currentTarget.value)} placeholder={controller.defaultName(color)}
              />
            </label>
            <label>
              <span className="field-label">{t("pairings.color")}</span>
              <Select<ColorChoice>
                block value={color} onChange={setColor}
                options={[
                  { value: "auto", label: auto },
                  { value: "none", label: t("pairings.noColor") },
                  ...COLORS.map((value) => ({ value, label: t(`pairings.colors.${value}`) })),
                ]}
              />
            </label>
            <p className="form-hint">{t("pairings.localHelp")}</p>
            {failed && <Notice tone="danger" live>{t("pairings.nameFailed")}</Notice>}
          </form>
        </Dialog>
      )}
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
