import { useMemo, useState, type ReactNode } from "react";
import {
  Activity,
  ArrowRight,
  Cpu,
  Keyboard,
  Moon,
  MousePointer2,
  Palette,
  RefreshCw,
  RotateCcw,
  Usb,
  Volume2,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { useApp } from "@/app/AppContext";
import { ReconnectBar, UnsavedBar } from "@/components/UnsavedBar";
import { useDevice, useDrafts } from "@/device/DeviceContext";
import { needsUsbReconnect } from "@/device/usbReconnect";
import { buttonKey } from "@/editors/remap/remapModel";
import { BUTTON_REMAP_COUNT } from "@/protocol/buttons";
import {
  DEFAULT_CONFIG,
  PICO2_W_STATUS_GPIO_PINS,
  STATUS_GPIO_DISABLED,
  TOUCHPAD_MOUSE_ACCEL_DEFAULT,
  TOUCHPAD_MOUSE_ACCEL_MAX,
  TOUCHPAD_MOUSE_SPEED_DEFAULT,
  TOUCHPAD_MOUSE_SPEED_MAX,
  TOUCHPAD_MOUSE_SPEED_MIN,
  configsEqual,
  isMouseToggleButton,
  shouldSuggestSinglePacket,
  validateConfig,
  type AudioDeviceSelect,
  type ConfigBody,
  type ControllerMode,
  type LockVolumeMode,
  type PollingRateMode,
  type StatusGpioMode,
  type TouchpadMouseMode,
} from "@/protocol/config";
import { Button } from "@/ui/Button";
import { Group } from "@/ui/Group";
import { Notice, SettingWarning, Tag } from "@/ui/Notice";
import { Page } from "@/ui/Page";
import { RangeField } from "@/ui/RangeField";
import { Segmented } from "@/ui/Segmented";
import { Select } from "@/ui/Select";
import { SettingRow, type SettingRowIds } from "@/ui/SettingRow";
import { Switch } from "@/ui/Switch";
import { toast } from "@/ui/toast";
import { DeviceGate } from "@/pages/shared/DeviceGate";
import { PendingReconnectNotice } from "./PendingReconnectNotice";

function LightbarBatteryGuide() {
  const { t } = useTranslation();
  return (
    <ul className="lightbar-battery-guide">
      {([["red", "0–20%"], ["yellow", "21–50%"], ["blue", "51–80%"], ["green", "81–100%"]] as const)
        .map(([color, range]) => (
          <li key={color}>
            <i data-color={color} aria-hidden="true" />
            {t(`dongle.lightbarBattery.${color}`)} {range}
          </li>
        ))}
    </ul>
  );
}

function PlayerLightGuide() {
  return (
    <ol className="player-light-guide">
      {[0x04, 0x0a, 0x0e, 0x1b, 0x1f].map((pattern, i) => (
        <li key={pattern}>
          <span className="player-light-pattern" aria-hidden="true">
            {[1, 2, 4, 8, 16].map((bit) => <i key={bit} data-lit={Boolean(pattern & bit)} />)}
          </span>
          {i === 0 ? 0 : i * 20 + 1}–{(i + 1) * 20}%
        </li>
      ))}
    </ol>
  );
}

export function DonglePage() {
  const { t } = useTranslation();
  const device = useDevice();
  const { config: staged } = useDrafts();
  const [reconnectOffer, setReconnectOffer] = useState(false);
  const draft = staged.draft;
  const defaults = {
    ...DEFAULT_CONFIG,
    speakerScale: draft?.speakerScale === null ? null : DEFAULT_CONFIG.speakerScale,
    lightbarBattery: draft?.lightbarBattery === null ? null : DEFAULT_CONFIG.lightbarBattery,
  };

  const issues = useMemo(() => (draft ? validateConfig(draft) : []), [draft]);
  const saving = device.busy === "savingConfig";
  const editable = staged.editable && device.phase === "ready" && !saving;

  const save = async () => {
    if (!draft) {
      return;
    }
    const usbChanged = staged.changed.some(needsUsbReconnect);
    const result = await device.saveConfig(draft);
    if (!result.ok) {
      return;
    }
    if (result.rejected.length > 0) {
      toast.error(
        t("dongle.rejected", {
          fields: result.rejected.map((field) => t(`dongle.${field}.label`)).join(t("common.listSeparator")),
        }),
        { id: "config-rejected" },
      );
    } else {
      toast.success(t("staged.saved"), { id: "config-saved" });
    }
    setReconnectOffer(usbChanged);
  };

  const showReconnect = reconnectOffer && !staged.dirty && device.pendingUsbFields.length > 0;
  const footer = staged.dirty ? (
    <UnsavedBar
      count={staged.changed.length}
      saving={saving}
      onSave={() => void save()}
      onDiscard={staged.discard}
      blockedReason={
        !staged.editable
          ? t("staged.blockedDisconnected")
          : issues.length > 0
            ? issues.map((issue) => t(`validation.${issue.field}`)).join(" · ")
            : null
      }
    />
  ) : showReconnect ? (
    <ReconnectBar
      fields={device.pendingUsbFields.map((field) => t(`dongle.${field}.label`))}
      busy={device.busy === "reconnecting"}
      onReconnect={() => {
        void device.reconnectUsb().then((ok) => ok && setReconnectOffer(false));
      }}
      onDismiss={() => setReconnectOffer(false)}
    />
  ) : null;

  return (
    <Page
      title={t("dongle.title")}
      description={t("dongle.description")}
      footer={footer}
      actions={
        draft ? (
          <>
            <Button
              variant="subtle"
              icon={RefreshCw}
              iconOnly
              aria-label={t("dongle.reload")}
              title={t("dongle.reload")}
              onClick={() => void device.reload()}
              loading={device.busy === "reloading"}
              disabled={!editable || staged.dirty}
            />
            <Button
              variant="subtle"
              icon={RotateCcw}
              onClick={() => staged.edit({ ...defaults })}
              disabled={!editable || configsEqual(draft, defaults)}
              title={t("dongle.restoreDefaultsHint")}
            >
              {t("dongle.restoreDefaults")}
            </Button>
          </>
        ) : null
      }
    >
      <DeviceGate hasDraft={draft !== null} dirtyCount={staged.changed.length}>
        {draft ? (
          <DongleForm
            draft={draft}
            changed={staged.changed}
            disabled={!editable}
            onChange={(next) => staged.edit(next)}
          />
        ) : null}
      </DeviceGate>
    </Page>
  );
}

interface DongleFormProps {
  draft: ConfigBody;
  changed: readonly string[];
  disabled: boolean;
  onChange: (next: ConfigBody) => void;
}

function DongleForm({ draft, changed, disabled, onChange }: DongleFormProps) {
  const { t } = useTranslation();
  const { navigate } = useApp();
  const changedSet = new Set(changed);
  const set = <K extends keyof ConfigBody>(field: K, value: ConfigBody[K]) => onChange({ ...draft, [field]: value });

  /** Label, description, details and tags of a config field from the locale. */
  const row = <K extends keyof ConfigBody>(
    field: K,
    control: (ids: SettingRowIds) => ReactNode,
    options: { layout?: "inline" | "stacked"; details?: ReactNode; children?: ReactNode; disabled?: boolean } = {},
  ) => (
    <SettingRow
      key={field}
      label={t(`dongle.${field}.label`)}
      description={t(`dongle.${field}.description`)}
      details={options.details === true ? <p className="details-text">{t(`dongle.${field}.details`)}</p> : options.details}
      tags={needsUsbReconnect(field) ? <UsbTag /> : null}
      changed={changedSet.has(field)}
      disabled={disabled || options.disabled}
      layout={options.layout}
      control={control}
    >
      {options.children}
    </SettingRow>
  );

  const audioOptions = (["auto", "builtin", "headphone", "disabled"] as const).map((key, value) => ({
    value: value as AudioDeviceSelect,
    label: t(`dongle.audioDevice.${key}`),
  }));
  const keyboardImplied = !draft.enableKeyboard && draft.enableWake;
  const mouseOff = draft.touchpadMouse === 0;
  const autoColor = draft.lightbarBattery === true;
  const color = `#${draft.lightbarColor.toString(16).padStart(6, "0")}`;
  const gpioDisabled = draft.statusGpioPin === STATUS_GPIO_DISABLED;

  return (
    <div className="stack-lg">
      <PendingReconnectNotice />

      <Group title={t("dongle.groups.usb")} icon={Usb} flush id="dongle-usb">
        {row(
          "controllerMode",
          (ids) => (
            <Segmented<ControllerMode>
              value={draft.controllerMode}
              onChange={(value) => set("controllerMode", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
              options={[
                { value: 2, label: t("dongle.controllerMode.auto") },
                { value: 0, label: t("device.modelDualSense") },
                { value: 1, label: t("device.modelDualSenseEdge") },
              ]}
            />
          ),
          {
            layout: "stacked",
            details: true,
            children: (
              <SettingWarning
                setting="controller-mode"
                reason={draft.controllerMode === 2 ? null : String(draft.controllerMode)}
                actions={
                  <Button size="sm" variant="secondary" icon={ArrowRight} onClick={() => navigate("profiles")}>
                    {t("nav.profiles")}
                  </Button>
                }
              >
                {t("dongle.controllerMode.forcedWarning", {
                  model: t(draft.controllerMode === 1 ? "device.modelDualSenseEdge" : "device.modelDualSense"),
                })}
              </SettingWarning>
            ),
          },
        )}
        {row(
          "pollingRateMode",
          (ids) => (
            <Segmented<PollingRateMode>
              value={draft.pollingRateMode}
              onChange={(value) => set("pollingRateMode", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
              options={[
                { value: 0, label: "250 Hz" },
                { value: 1, label: "500 Hz" },
                { value: 2, label: "1000 Hz" },
                { value: 3, label: t("dongle.pollingRateMode.realTime") },
              ]}
            />
          ),
          { layout: "stacked", details: true },
        )}
        {row(
          "enableUsbSn",
          (ids) => (
            <Switch
              checked={draft.enableUsbSn}
              onChange={(value) => set("enableUsbSn", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
      </Group>

      <Group title={t("dongle.groups.audio")} icon={Volume2} flush id="dongle-audio">
        {row("speakerSelect", (ids) => (
          <Select<AudioDeviceSelect>
            value={draft.speakerSelect}
            options={audioOptions}
            onChange={(value) => set("speakerSelect", value)}
            disabled={disabled}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row("micSelect", (ids) => (
          <Select<AudioDeviceSelect>
            value={draft.micSelect}
            options={audioOptions}
            onChange={(value) => set("micSelect", value)}
            disabled={disabled}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row("speakerScale", (ids) =>
          draft.speakerScale === null ? (
            <Tag>{t("dongle.speakerScale.unsupported")}</Tag>
          ) : (
            <RangeField
              value={draft.speakerScale}
              min={0}
              max={100}
              step={1}
              unit="%"
              onChange={(value) => set("speakerScale", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
        {row("speakerGain", (ids) => (
          <RangeField
            value={draft.speakerGain}
            min={0}
            max={7}
            step={1}
            onChange={(value) => set("speakerGain", value)}
            disabled={disabled}
            describeValue={(value) => (value === 0 ? t("common.auto") : null)}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row(
          "lockVolume",
          (ids) => (
            <Select<LockVolumeMode>
              value={draft.lockVolume}
              options={[
                { value: 0, label: t("dongle.lockVolume.off") },
                { value: 1, label: t("dongle.lockVolume.game") },
                { value: 2, label: t("dongle.lockVolume.system") },
              ]}
              onChange={(value) => set("lockVolume", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          {
            details: true,
            children: (
              <SettingWarning setting="lock-volume" reason={draft.lockVolume === 1 ? "game" : null} live>
                {t("dongle.lockVolume.gameWarning")}
              </SettingWarning>
            ),
          },
        )}
        {row(
          "audioBufferLength",
          (ids) => (
            <RangeField
              value={draft.audioBufferLength}
              min={16}
              max={128}
              step={1}
              unit={t("dongle.audioBufferLength.unit")}
              onChange={(value) => set("audioBufferLength", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          {
            details: true,
            children: (
              <SettingWarning
                setting="audio-buffer"
                reason={shouldSuggestSinglePacket(draft) ? "low-double" : null}
                actions={
                  <Button size="sm" onClick={() => set("packetMode", 1)} disabled={disabled}>
                    {t("dongle.packetMode.enable")}
                  </Button>
                }
              >
                {t("dongle.packetMode.suggestion")}
              </SettingWarning>
            ),
          },
        )}
        {row(
          "packetMode",
          (ids) => (
            <Switch
              checked={draft.packetMode === 1}
              onChange={(value) => set("packetMode", value ? 1 : 0)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
      </Group>

      <Group title={t("dongle.groups.haptics")} icon={Activity} flush id="dongle-haptics">
        {row("hapticsGain", (ids) => (
          <RangeField
            value={draft.hapticsGain}
            min={1}
            max={2}
            step={0.05}
            fractionDigits={2}
            unit="×"
            onChange={(value) => set("hapticsGain", value)}
            disabled={disabled}
            describeValue={(value) => (Math.abs(value - 1) < 0.001 ? t("common.default") : null)}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row(
          "triggerReduce",
          (ids) => (
            <RangeField
              value={draft.triggerReduce}
              min={0}
              max={10}
              step={1}
              onChange={(value) => set("triggerReduce", value)}
              disabled={disabled}
              describeValue={(value) => (value === 0 ? t("common.auto") : null)}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
      </Group>

      <Group title={t("dongle.groups.lights")} icon={Palette} flush id="dongle-lights">
        {row("lightbarBattery", (ids) =>
          draft.lightbarBattery === null ? (
            <Tag>{t("dongle.lightbarBattery.unsupported")}</Tag>
          ) : (
            <Switch
              checked={autoColor}
              onChange={(value) => set("lightbarBattery", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true, children: autoColor && <LightbarBatteryGuide /> },
        )}
        {row("lightbarColor", (ids) => (
          <div className="lightbar-picker">
            <input
              type="color"
              value={color}
              onChange={(event) => set("lightbarColor", Number.parseInt(event.target.value.slice(1), 16))}
              disabled={disabled || autoColor}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
            <span className="mono selectable">{color.toUpperCase()}</span>
            <Button
              variant="subtle"
              size="sm"
              icon={RotateCcw}
              onClick={() => set("lightbarColor", DEFAULT_CONFIG.lightbarColor)}
              disabled={disabled || autoColor || draft.lightbarColor === DEFAULT_CONFIG.lightbarColor}
            >
              {t("common.default")}
            </Button>
          </div>
        ), { disabled: autoColor })}
        {(["resetLightOnExit", "lockLight"] as const).map((field) => row(
          field,
          (ids) => (
            <Switch
              checked={draft[field]}
              onChange={(value) => set(field, value)}
              disabled={disabled || autoColor}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: autoColor },
        ))}
        {row("playerLightBattery", (ids) => (
          <Switch
            checked={draft.playerLightBattery}
            onChange={(value) => set("playerLightBattery", value)}
            disabled={disabled}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ), { details: <PlayerLightGuide /> })}
      </Group>

      <Group title={t("dongle.groups.power")} icon={Moon} flush id="dongle-power">
        {row("inactiveTime", (ids) => (
          <RangeField
            value={draft.inactiveTime}
            min={0}
            max={60}
            step={1}
            unit={t("dongle.inactiveTime.unit")}
            onChange={(value) => set("inactiveTime", value)}
            disabled={disabled}
            describeValue={(value) => (value === 0 ? t("dongle.inactiveTime.never") : null)}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row("disconnectOnDock", (ids) => (
          <Switch
            checked={draft.disconnectOnDock}
            onChange={(value) => set("disconnectOnDock", value)}
            disabled={disabled}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row(
          "sleepOnDock",
          (ids) => (
            <Switch
              checked={draft.sleepOnDock}
              onChange={(value) => set("sleepOnDock", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
        {row(
          "enableWake",
          (ids) => (
            <Switch
              checked={draft.enableWake}
              onChange={(value) => set("enableWake", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
      </Group>

      <Group title={t("dongle.groups.keyboard")} icon={Keyboard} flush id="dongle-keyboard">
        {row(
          "enableKeyboard",
          (ids) => (
            <Switch
              checked={draft.enableKeyboard}
              onChange={(value) => set("enableKeyboard", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          {
            details: true,
            children: keyboardImplied ? (
              <Notice tone="info" className="row-notice">
                {t("dongle.enableKeyboard.implied")}
              </Notice>
            ) : null,
          },
        )}
      </Group>

      <Group title={t("dongle.groups.touchpad")} icon={MousePointer2} flush id="dongle-touchpad">
        {row(
          "touchpadMouse",
          (ids) => (
            <Segmented<TouchpadMouseMode>
              value={draft.touchpadMouse}
              onChange={(value) => set("touchpadMouse", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
              options={[
                { value: 0, label: t("dongle.touchpadMouse.off") },
                { value: 1, label: t("dongle.touchpadMouse.shared") },
                { value: 2, label: t("dongle.touchpadMouse.exclusive") },
              ]}
            />
          ),
          { layout: "stacked", details: true },
        )}
        {row("touchpadMouseToggleButton", (ids) => (
          <Select<number>
            value={draft.touchpadMouseToggleButton}
            onChange={(value) => set("touchpadMouseToggleButton", value)}
            options={Array.from({ length: BUTTON_REMAP_COUNT }, (_, i) => i)
              .filter(isMouseToggleButton)
              .map((value) => ({ value, label: t(buttonKey(value)) }))}
            disabled={disabled || mouseOff}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ), { disabled: mouseOff })}
        {row(
          "touchpadMouseSpeed",
          (ids) => (
            <RangeField
              value={draft.touchpadMouseSpeed}
              min={TOUCHPAD_MOUSE_SPEED_MIN}
              max={TOUCHPAD_MOUSE_SPEED_MAX}
              step={1}
              onChange={(value) => set("touchpadMouseSpeed", value)}
              disabled={disabled || mouseOff}
              describeValue={(value) => (value === TOUCHPAD_MOUSE_SPEED_DEFAULT ? t("common.default") : null)}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: mouseOff },
        )}
        {row(
          "touchpadMouseAccel",
          (ids) => (
            <RangeField
              value={draft.touchpadMouseAccel}
              min={0}
              max={TOUCHPAD_MOUSE_ACCEL_MAX}
              step={1}
              onChange={(value) => set("touchpadMouseAccel", value)}
              disabled={disabled || mouseOff}
              describeValue={(value) => (value === TOUCHPAD_MOUSE_ACCEL_DEFAULT ? t("common.default") : null)}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: mouseOff },
        )}
        {row(
          "touchpadMouseScrollSpeed",
          (ids) => (
            <RangeField
              value={draft.touchpadMouseScrollSpeed}
              min={TOUCHPAD_MOUSE_SPEED_MIN}
              max={TOUCHPAD_MOUSE_SPEED_MAX}
              step={1}
              onChange={(value) => set("touchpadMouseScrollSpeed", value)}
              disabled={disabled || mouseOff}
              describeValue={(value) => (value === TOUCHPAD_MOUSE_SPEED_DEFAULT ? t("common.default") : null)}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: mouseOff },
        )}
        {row(
          "touchpadMouseScrollInvert",
          (ids) => (
            <Switch
              checked={draft.touchpadMouseScrollInvert}
              onChange={(value) => set("touchpadMouseScrollInvert", value)}
              disabled={disabled || mouseOff}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: mouseOff },
        )}
        {row(
          "touchpadMouseTap",
          (ids) => (
            <Switch
              checked={draft.touchpadMouseTap}
              onChange={(value) => set("touchpadMouseTap", value)}
              disabled={disabled || mouseOff}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: mouseOff },
        )}
      </Group>

      <Group title={t("dongle.groups.hardware")} icon={Cpu} flush id="dongle-hardware">
        {row("disablePicoLed", (ids) => (
          <Switch
            checked={!draft.disablePicoLed}
            onChange={(value) => set("disablePicoLed", !value)}
            disabled={disabled}
            aria-labelledby={ids.labelId}
            aria-describedby={ids.descriptionId}
          />
        ))}
        {row(
          "statusGpioPin",
          (ids) => (
            <Select<number>
              value={draft.statusGpioPin}
              options={[
                { value: STATUS_GPIO_DISABLED, label: t("dongle.statusGpioPin.off") },
                ...PICO2_W_STATUS_GPIO_PINS.map((pin) => ({ value: pin, label: `GPIO ${pin}`, group: "Pico 2 W" })),
              ]}
              onChange={(value) => set("statusGpioPin", value)}
              disabled={disabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { details: true },
        )}
        {row(
          "statusGpioMode",
          (ids) => (
            <Select<StatusGpioMode>
              value={draft.statusGpioMode}
              options={[
                { value: 0, label: t("dongle.statusGpioMode.connected") },
                { value: 1, label: t("dongle.statusGpioMode.pulse") },
              ]}
              onChange={(value) => set("statusGpioMode", value)}
              disabled={disabled || gpioDisabled}
              aria-labelledby={ids.labelId}
              aria-describedby={ids.descriptionId}
            />
          ),
          { disabled: gpioDisabled },
        )}
      </Group>
    </div>
  );
}

function UsbTag() {
  const { t } = useTranslation();
  return (
    <Tag tone="neutral" icon={RefreshCw} title={t("usb.tagHint")}>
      {t("usb.tag")}
    </Tag>
  );
}
