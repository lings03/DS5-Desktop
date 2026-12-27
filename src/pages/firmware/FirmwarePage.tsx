import { useEffect, useState } from "react";
import { Cpu, Download, RefreshCw, Usb } from "lucide-react";
import { useTranslation } from "react-i18next";
import { LINKS } from "@/desktop/links";
import type { UpdatesState } from "@/desktop/Updates";
import { flashing, updateErrorKey, type Board, type FirmwareChannel, type FirmwareRelease, type FirmwareTarget } from "@/desktop/updatesApi";
import { useDevice } from "@/device/DeviceContext";
import { Button } from "@/ui/Button";
import { ConfirmDialog } from "@/ui/Dialog";
import { EmptyState } from "@/ui/EmptyState";
import { ExternalLink } from "@/ui/ExternalLink";
import { Group } from "@/ui/Group";
import { Notice, SettingWarning, Tag } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { Segmented } from "@/ui/Segmented";
import { Select } from "@/ui/Select";
import { SettingRow } from "@/ui/SettingRow";
import { Spinner } from "@/ui/Spinner";

const BOARDS: Record<Board, string> = {
  picoW: "Pico W",
  pico2W: "Pico 2 W",
  waveshare: "Waveshare RP2350B-Plus-W",
};

export function FirmwarePage({ updates }: { updates: UpdatesState }) {
  const { t } = useTranslation();
  const { phase, firmwareVersion } = useDevice();
  const [target, setTarget] = useState<FirmwareTarget | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const { backend, firmware } = updates;
  const updating = flashing(firmware);
  const scan = () => {
    updates.dismissFirmwareResult();
    setTarget(null);
    setRefresh((n) => n + 1);
  };

  // A BOOTSEL drive can appear without a HID event. Refresh also covers that case.
  useEffect(() => {
    if (updating) return;
    setError(null);
    if (phase !== "ready" && phase !== "idle") {
      setTarget(null);
      return;
    }
    let active = true;
    void backend.target().then(
      (value) => active && setTarget(value),
      (cause) => active && setError(updateErrorKey(cause)),
    );
    return () => { active = false; };
  }, [backend, phase, firmwareVersion, refresh, updating]);

  return (
    <Page
      title={t("updates.firmware.title")}
      description={t("updates.firmware.description")}
      actions={
        <Button icon={RefreshCw} loading={!target && !error} onClick={scan}>
          {t("updates.firmware.refresh")}
        </Button>
      }
    >
      {firmware?.phase === "written" && <Notice live tone="success">{t("updates.firmware.written")}</Notice>}
      {firmware?.phase === "cancelled" && <Notice live>{t("updates.errors.cancelled")}</Notice>}
      {firmware?.phase === "error" && !error && <Notice live tone="danger">{t(updateErrorKey(firmware.error))}</Notice>}
      {error ? (
        <Notice live tone="danger">{t(error)}</Notice>
      ) : target?.deviceId ? (
        <FirmwarePanel key={target.deviceId} target={target} updates={updates} />
      ) : target ? (
        <EmptyState icon={Usb} title={t("updates.firmware.none")}>{t("updates.firmware.connect")}</EmptyState>
      ) : (
        <div className="loading-block"><Spinner />{t("status.reading")}</div>
      )}
    </Page>
  );
}

export function FirmwarePanel({ updates, target }: { updates: UpdatesState; target: FirmwareTarget }) {
  const { t } = useTranslation();
  const [channel, setChannel] = useState<FirmwareChannel>(target.channel ?? "fixed");
  const [manual, setManual] = useState<Board | "">("");
  const detected = target.board ?? (target.bootloader === "rp2040" ? "picoW" : null);
  const board = detected ?? manual;
  const candidates = (Object.keys(BOARDS) as Board[]).filter((id) => target.bootloader !== "rp2350" || id !== "picoW");
  const current = target.channel ? t(`updates.firmware.${target.channel}`) : t("common.unknown");
  const source = channel === "fixed" ? LINKS.firmware : LINKS.upstreamFirmware;

  return (
    <>
      <Group title={t("updates.firmware.device")} icon={Usb} flush id="firmware-device">
        <SettingRow
          label={target.bootloader ? "BOOTSEL" : t("about.firmwareVersion")}
          tags={!target.bootloader && <Tag tone={target.channel ? "info" : "neutral"}>{current}</Tag>}
          description={!target.canReboot && !target.bootloader && t("updates.firmware.manual")}
          control={() => <span className="mono selectable">{target.bootloader?.toUpperCase() ?? target.version ?? t("common.unknown")}</span>}
        />
        <SettingRow
          label={t("updates.firmware.board")}
          description={!detected && t(target.bootloader ? "updates.firmware.sharedChip" : "updates.firmware.identify")}
          control={(ids) => detected ? <strong>{BOARDS[detected]}</strong> : (
            <Select<Board | "">
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
              value={manual}
              onChange={setManual}
              options={[
                { value: "", label: t("updates.firmware.choose"), disabled: true },
                ...candidates.map((id) => ({ value: id, label: BOARDS[id] })),
              ]}
            />
          )}
        />
      </Group>
      <Group
        title={t("updates.firmware.target")}
        icon={Cpu}
        id="firmware-target"
        flush
        actions={<ExternalLink href={`${source}/releases/latest`} showIcon>{source.split("/").slice(-2).join("/")}</ExternalLink>}
      >
        <SettingRow
          label={t("updates.firmware.channel")}
          description={t(channel === "fixed" ? "updates.firmware.fixedHelp" : "updates.firmware.originalHelp")}
          control={(ids) => (
            <Segmented<FirmwareChannel>
              value={channel}
              options={[
                { value: "fixed", label: t("updates.firmware.fixed") },
                { value: "original", label: t("updates.firmware.original") },
              ]}
              onChange={setChannel}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          )}
        />
        <ReleaseRow key={channel} updates={updates} target={target} channel={channel} board={board} />
      </Group>
    </>
  );
}

// A local preview can be ahead of GitHub's rolling release. Keep rollback
// explicit and compare the numeric fork revision as well as the base version.
function olderBuild(candidate: string, installed: string) {
  const parts = (value: string) => /^v?(\d+)\.(\d+)\.(\d+)(?:-lings\.(\d+))?(?:-preview)?$/.exec(value)
    ?.slice(1).map((part) => Number(part ?? 0));
  const a = parts(candidate);
  const b = parts(installed);
  if (!a || !b) return false;
  const difference = a.findIndex((part, index) => part !== b[index]);
  return difference >= 0 && a[difference] < b[difference];
}

/** Keyed by channel. A late check from the previous source cannot enable installing the wrong version. */
function ReleaseRow({ updates, target, channel, board }: {
  updates: UpdatesState;
  target: FirmwareTarget;
  channel: FirmwareChannel;
  board: Board | "";
}) {
  const { t } = useTranslation();
  const { backend, blocked } = updates;
  const [release, setRelease] = useState<FirmwareRelease | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    let active = true;
    setError(null);
    void backend.checkFirmware(channel).then(
      (value) => active && setRelease(value),
      (cause) => active && setError(updateErrorKey(cause)),
    );
    return () => { active = false; };
  }, [backend, channel, retry]);

  const switching = !!target.channel && target.channel !== channel;
  const current = !switching && release?.version === target.version;
  const unsupported = board && release && !release.boards.includes(board);
  const install = board && target.deviceId && release && !blocked && !unsupported && !current
    ? { board, deviceId: target.deviceId, version: release.version, channel }
    : null;
  const older = !switching && target.version && release && olderBuild(release.version, target.version);
  const action = t(switching ? "updates.firmware.switch" : older ? "updates.firmware.rollback" : "updates.firmware.install");

  return (
    <SettingRow
      label={t("updates.firmware.latest")}
      tags={current && <Tag tone="success">{t("updates.current")}</Tag>}
      description={error ? t(error) : <span className="mono selectable">{release?.version}</span>}
      control={() => error ? (
        <Button icon={RefreshCw} onClick={() => setRetry((n) => n + 1)}>{t("common.retry")}</Button>
      ) : current ? null : (
        <Button variant="primary" icon={Download} disabled={!install} loading={!release} onClick={() => setConfirm(true)}>
          {action}
        </Button>
      )}
    >
      {(release || blocked) && (
        <SettingWarning
          setting="firmware"
          reason={unsupported ? `no-build-${channel}-${board}` : blocked}
          live
        >
          {unsupported ? t("updates.firmware.noBuild") : blocked && t(`updates.${blocked}`)}
        </SettingWarning>
      )}
      {confirm && install && (
        <ConfirmDialog
          title={t("updates.firmware.confirm", {
            board: BOARDS[install.board],
            version: install.version,
            channel: t(`updates.firmware.${channel}`),
          })}
          confirmLabel={action}
          cancelLabel={t("updates.cancel")}
          tone="danger"
          onCancel={() => setConfirm(false)}
          onConfirm={() => {
            setConfirm(false);
            void updates.installFirmware(install, target.canReboot);
          }}
        >
          {t("updates.firmware.warning")}
          {channel === "original" && <p>{t("updates.firmware.originalHelp")}</p>}
          {!target.canReboot && !target.bootloader && <p>{t("updates.firmware.manual")}</p>}
        </ConfirmDialog>
      )}
    </SettingRow>
  );
}
