export const CONFIG_BODY_VERSION = 5;
/** Config_body through the RGB battery display, including presence markers. */
export const CONFIG_BODY_SIZE = 45;
/**
 * Layout before `sleep_on_dock` and the touchpad mouse, still version 5.
 * Firmware that predates a field copies only the bytes it knows on SET and
 * leaves the rest of a GET zeroed.
 */
export const CONFIG_BODY_MIN_SIZE = 24;
export const FEATURE_REPORT_PAYLOAD_SIZE = 63;

export type PollingRateMode = 0 | 1 | 2 | 3;
export type ControllerMode = 0 | 1 | 2;
export type AudioDeviceSelect = 0 | 1 | 2 | 3;
export type StatusGpioMode = 0 | 1;
export type PacketMode = 0 | 1;
export type LockVolumeMode = 0 | 1 | 2;
// 0: off, 1: mouse + gamepad, 2: mouse only (gamepad sees an idle touchpad).
export type TouchpadMouseMode = 0 | 1 | 2;

export const TOUCHPAD_MOUSE_SPEED_MIN = 1;
export const TOUCHPAD_MOUSE_SPEED_MAX = 20;
export const TOUCHPAD_MOUSE_SPEED_DEFAULT = 10;
export const TOUCHPAD_MOUSE_ACCEL_MAX = 10;
export const TOUCHPAD_MOUSE_ACCEL_DEFAULT = 3;

export const STATUS_GPIO_DISABLED = 0xff;

// Single-packet mode sends one audio frame per Bluetooth packet, which keeps
// small buffers stable. Below this length the double-packet default tends to
// stutter, so the UI suggests switching.
export const SINGLE_PACKET_BUFFER_THRESHOLD = 32;

// Pico 2 W exposes GPIO 0-22 and 26-28. The Pico SDK board definition reserves
// 23/24/25/29 for CYW43 and VSYS, while the firmware also reserves UART GPIO 0/1.
export const PICO2_W_STATUS_GPIO_PINS = [
  2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 26, 27, 28,
] as const;

const STATUS_GPIO_PIN_SET = new Set<number>(PICO2_W_STATUS_GPIO_PINS);

export interface ConfigBody {
  hapticsGain: number;
  speakerVolume: number;
  headsetVolume: number;
  speakerGain: number;
  /** PCM amplitude in percent. null means the firmware does not advertise this control. */
  speakerScale: number | null;
  inactiveTime: number;
  disablePicoLed: boolean;
  pollingRateMode: PollingRateMode;
  audioBufferLength: number;
  controllerMode: ControllerMode;
  enableUsbSn: boolean;
  enableKeyboard: boolean;
  micSelect: AudioDeviceSelect;
  speakerSelect: AudioDeviceSelect;
  enableWake: boolean;
  triggerReduce: number;
  lockVolume: LockVolumeMode;
  statusGpioPin: number;
  statusGpioMode: StatusGpioMode;
  packetMode: PacketMode;
  disconnectOnDock: boolean;
  /** Put the PC to sleep after the controller rests on the dock for 2 s. */
  sleepOnDock: boolean;
  touchpadMouse: TouchpadMouseMode;
  touchpadMouseSpeed: number;
  touchpadMouseScrollSpeed: number;
  touchpadMouseScrollInvert: boolean;
  touchpadMouseTap: boolean;
  touchpadMouseAccel: number;
  touchpadMouseToggleButton: number;
  /** RGB as 0xRRGGBB so a colour is staged as one edit. */
  lightbarColor: number;
  /** null on firmware without the idle battery display. */
  lightbarBattery: boolean | null;
  resetLightOnExit: boolean;
  lockLight: boolean;
  playerLightBattery: boolean;
}

export interface ConfigValidationIssue {
  field: keyof ConfigBody;
}

export const DEFAULT_CONFIG: ConfigBody = {
  hapticsGain: 1,
  speakerVolume: 100,
  headsetVolume: 100,
  speakerGain: 2,
  speakerScale: 100,
  inactiveTime: 30,
  disablePicoLed: false,
  pollingRateMode: 1,
  audioBufferLength: 48,
  controllerMode: 2,
  enableUsbSn: false,
  enableKeyboard: false,
  micSelect: 0,
  speakerSelect: 0,
  enableWake: false,
  triggerReduce: 0,
  lockVolume: 0,
  statusGpioPin: STATUS_GPIO_DISABLED,
  statusGpioMode: 0,
  packetMode: 0,
  disconnectOnDock: false,
  sleepOnDock: false,
  touchpadMouse: 0,
  touchpadMouseSpeed: TOUCHPAD_MOUSE_SPEED_DEFAULT,
  touchpadMouseScrollSpeed: TOUCHPAD_MOUSE_SPEED_DEFAULT,
  touchpadMouseScrollInvert: false,
  touchpadMouseTap: true,
  touchpadMouseAccel: TOUCHPAD_MOUSE_ACCEL_DEFAULT,
  touchpadMouseToggleButton: 20,
  lightbarColor: 0xffd700,
  lightbarBattery: true,
  resetLightOnExit: false,
  lockLight: false,
  playerLightBattery: false,
};

export const POLLING_RATE_OPTIONS: Array<{
  value: PollingRateMode;
  label: string;
}> = [
  { value: 0, label: "250 Hz" },
  { value: 1, label: "500 Hz" },
  { value: 2, label: "1000 Hz" },
  { value: 3, label: "Real-Time" },
];

export const CONTROLLER_MODE_OPTIONS: Array<{
  value: ControllerMode;
}> = [
  { value: 0 },
  { value: 1 },
  { value: 2 },
];

export const AUDIO_DEVICE_SELECT_OPTIONS: Array<{
  value: AudioDeviceSelect;
}> = [
  { value: 0 },
  { value: 1 },
  { value: 2 },
  { value: 3 },
];

export function decodeConfigBody(source: ArrayBuffer | DataView | Uint8Array): ConfigBody {
  const bytes = toUint8Array(source);
  const candidates = bytes.byteLength >= CONFIG_BODY_MIN_SIZE + 1 ? [0, 1] : [0];
  const parsed = candidates
    .map((offset) => decodeAt(bytes, offset))
    .filter((candidate): candidate is DecodedConfigCandidate => Boolean(candidate));
  const versionMatched = parsed.filter(({ version }) => version === CONFIG_BODY_VERSION);
  const valid = versionMatched.find(({ config }) => validateConfig(config).length === 0);

  if (valid) {
    return valid.config;
  }

  if (versionMatched[0]) {
    throw new ConfigDecodeError("invalidConfig", {
      issues: validateConfig(versionMatched[0].config).map((issue) => issue.field),
    });
  }

  if (parsed[0]) {
    throw new ConfigDecodeError("versionMismatch", {
      actual: uniqueVersions(parsed.map(({ version }) => version)).join(", "),
      expected: CONFIG_BODY_VERSION,
    });
  }

  throw new ConfigDecodeError("invalidBytes", {
    count: bytes.byteLength,
    expected: CONFIG_BODY_MIN_SIZE,
  });
}

export function encodeConfigBody(config: ConfigBody): Uint8Array<ArrayBuffer> {
  const issues = validateConfig(config);
  if (issues.length > 0) {
    throw new ConfigDecodeError("invalidConfig", {
      issues: issues.map((issue) => issue.field),
    });
  }

  const bytes = new Uint8Array(new ArrayBuffer(CONFIG_BODY_SIZE));
  const view = new DataView(bytes.buffer);
  view.setUint8(0, CONFIG_BODY_VERSION);
  view.setFloat32(1, config.hapticsGain, true);
  view.setUint8(5, config.speakerVolume);
  view.setUint8(6, config.headsetVolume);
  view.setUint8(7, config.speakerGain);
  view.setUint8(8, config.inactiveTime);
  view.setUint8(9, config.disablePicoLed ? 1 : 0);
  view.setUint8(10, config.pollingRateMode);
  view.setUint8(11, config.audioBufferLength);
  view.setUint8(12, config.controllerMode);
  view.setUint8(13, config.enableUsbSn ? 1 : 0);
  view.setUint8(14, config.enableKeyboard ? 1 : 0);
  view.setUint8(15, config.micSelect);
  view.setUint8(16, config.speakerSelect);
  view.setUint8(17, config.enableWake ? 1 : 0);
  view.setUint8(18, config.triggerReduce);
  view.setUint8(19, config.lockVolume);
  view.setUint8(20, config.statusGpioPin);
  view.setUint8(21, config.statusGpioMode);
  view.setUint8(22, config.packetMode);
  view.setUint8(23, config.disconnectOnDock ? 1 : 0);
  view.setUint8(24, config.sleepOnDock ? 1 : 0);
  view.setUint8(25, config.touchpadMouse);
  view.setUint8(26, config.touchpadMouseSpeed);
  view.setUint8(27, config.touchpadMouseScrollSpeed);
  view.setUint8(28, config.touchpadMouseScrollInvert ? 1 : 0);
  view.setUint8(29, config.touchpadMouseTap ? 0 : 1); // firmware stores tap_disable
  view.setUint8(30, config.touchpadMouseAccel);
  view.setUint8(31, config.lightbarColor >>> 16);
  view.setUint8(32, config.lightbarColor >>> 8);
  view.setUint8(33, config.lightbarColor);
  view.setUint8(34, Number(config.resetLightOnExit));
  view.setUint8(35, Number(config.lockLight));
  view.setUint8(36, 1); // explicit colour, including black
  view.setUint8(37, Number(config.playerLightBattery));
  view.setUint8(38, 1);
  view.setUint8(39, config.touchpadMouseToggleButton);
  view.setUint8(40, 1);
  if (config.speakerScale !== null) {
    view.setUint8(41, config.speakerScale);
    view.setUint8(42, 1); // explicit scale, including mute
  }
  if (config.lightbarBattery !== null) {
    view.setUint8(43, Number(config.lightbarBattery));
    view.setUint8(44, 1); // explicit setting, including off
  }
  return bytes;
}

export function isMouseToggleButton(id: number): boolean {
  // The pad itself (21) cannot be the modifier. Disable (27) is allowed.
  return Number.isInteger(id) && id >= 0 && id <= 27 && id !== 21;
}

export function validateConfig(config: ConfigBody): ConfigValidationIssue[] {
  const issues: ConfigValidationIssue[] = [];

  if (!Number.isFinite(config.hapticsGain) || config.hapticsGain < 1 || config.hapticsGain > 2) {
    issues.push({ field: "hapticsGain" });
  }

  if (!Number.isInteger(config.speakerVolume) || config.speakerVolume < 0 || config.speakerVolume > 127) {
    issues.push({ field: "speakerVolume" });
  }

  if (!Number.isInteger(config.headsetVolume) || config.headsetVolume < 0 || config.headsetVolume > 127) {
    issues.push({ field: "headsetVolume" });
  }

  if (!Number.isInteger(config.speakerGain) || config.speakerGain < 0 || config.speakerGain > 7) {
    issues.push({ field: "speakerGain" });
  }
  if (config.speakerScale !== null &&
      (!Number.isInteger(config.speakerScale) || config.speakerScale < 0 || config.speakerScale > 100)) {
    issues.push({ field: "speakerScale" });
  }

  if (!Number.isInteger(config.inactiveTime) || config.inactiveTime < 0 || config.inactiveTime > 60) {
    issues.push({ field: "inactiveTime" });
  }

  if (!Number.isInteger(config.pollingRateMode) || config.pollingRateMode < 0 || config.pollingRateMode > 3) {
    issues.push({ field: "pollingRateMode" });
  }

  if (
    !Number.isInteger(config.audioBufferLength) ||
    config.audioBufferLength < 16 ||
    config.audioBufferLength > 128
  ) {
    issues.push({ field: "audioBufferLength" });
  }

  if (!Number.isInteger(config.controllerMode) || config.controllerMode < 0 || config.controllerMode > 2) {
    issues.push({ field: "controllerMode" });
  }

  if (!Number.isInteger(config.micSelect) || config.micSelect < 0 || config.micSelect > 3) {
    issues.push({ field: "micSelect" });
  }

  if (!Number.isInteger(config.speakerSelect) || config.speakerSelect < 0 || config.speakerSelect > 3) {
    issues.push({ field: "speakerSelect" });
  }

  if (!Number.isInteger(config.triggerReduce) || config.triggerReduce < 0 || config.triggerReduce > 10) {
    issues.push({ field: "triggerReduce" });
  }

  if (!Number.isInteger(config.lockVolume) || config.lockVolume < 0 || config.lockVolume > 2) {
    issues.push({ field: "lockVolume" });
  }

  if (!isStatusGpioPinAvailable(config.statusGpioPin)) {
    issues.push({ field: "statusGpioPin" });
  }

  if (!Number.isInteger(config.statusGpioMode) || config.statusGpioMode < 0 || config.statusGpioMode > 1) {
    issues.push({ field: "statusGpioMode" });
  }

  if (!Number.isInteger(config.packetMode) || config.packetMode < 0 || config.packetMode > 1) {
    issues.push({ field: "packetMode" });
  }

  if (!Number.isInteger(config.touchpadMouse) || config.touchpadMouse < 0 || config.touchpadMouse > 2) {
    issues.push({ field: "touchpadMouse" });
  }

  if (!isTouchpadMouseSpeed(config.touchpadMouseSpeed)) {
    issues.push({ field: "touchpadMouseSpeed" });
  }

  if (!isTouchpadMouseSpeed(config.touchpadMouseScrollSpeed)) {
    issues.push({ field: "touchpadMouseScrollSpeed" });
  }

  if (
    !Number.isInteger(config.touchpadMouseAccel) ||
    config.touchpadMouseAccel < 0 ||
    config.touchpadMouseAccel > TOUCHPAD_MOUSE_ACCEL_MAX
  ) {
    issues.push({ field: "touchpadMouseAccel" });
  }

  if (!Number.isInteger(config.lightbarColor) || config.lightbarColor < 0 || config.lightbarColor > 0xffffff) {
    issues.push({ field: "lightbarColor" });
  }
  if (!isMouseToggleButton(config.touchpadMouseToggleButton)) {
    issues.push({ field: "touchpadMouseToggleButton" });
  }
  return issues;
}

export function normalizeConfig(config: ConfigBody): ConfigBody {
  return {
    hapticsGain: roundToStep(config.hapticsGain, 0.01),
    speakerVolume: clampInteger(config.speakerVolume, 0, 127),
    headsetVolume: clampInteger(config.headsetVolume, 0, 127),
    speakerGain: clampInteger(config.speakerGain, 0, 7),
    speakerScale: config.speakerScale === null ? null : clampInteger(config.speakerScale, 0, 100),
    inactiveTime: clampInteger(config.inactiveTime, 0, 60),
    disablePicoLed: Boolean(config.disablePicoLed),
    pollingRateMode: clampInteger(config.pollingRateMode, 0, 3) as PollingRateMode,
    audioBufferLength: clampInteger(config.audioBufferLength, 16, 128),
    controllerMode: clampInteger(config.controllerMode, 0, 2) as ControllerMode,
    enableUsbSn: Boolean(config.enableUsbSn),
    enableKeyboard: Boolean(config.enableKeyboard),
    micSelect: clampInteger(config.micSelect, 0, 3) as AudioDeviceSelect,
    speakerSelect: clampInteger(config.speakerSelect, 0, 3) as AudioDeviceSelect,
    enableWake: Boolean(config.enableWake),
    triggerReduce: clampInteger(config.triggerReduce, 0, 10),
    lockVolume: clampInteger(config.lockVolume, 0, 2) as LockVolumeMode,
    statusGpioPin: isStatusGpioPinAvailable(config.statusGpioPin)
      ? config.statusGpioPin
      : STATUS_GPIO_DISABLED,
    statusGpioMode: clampInteger(config.statusGpioMode, 0, 1) as StatusGpioMode,
    packetMode: clampInteger(config.packetMode, 0, 1) as PacketMode,
    disconnectOnDock: Boolean(config.disconnectOnDock),
    sleepOnDock: Boolean(config.sleepOnDock),
    touchpadMouse: clampInteger(config.touchpadMouse, 0, 2) as TouchpadMouseMode,
    touchpadMouseSpeed: clampInteger(
      config.touchpadMouseSpeed,
      TOUCHPAD_MOUSE_SPEED_MIN,
      TOUCHPAD_MOUSE_SPEED_MAX,
    ),
    touchpadMouseScrollSpeed: clampInteger(
      config.touchpadMouseScrollSpeed,
      TOUCHPAD_MOUSE_SPEED_MIN,
      TOUCHPAD_MOUSE_SPEED_MAX,
    ),
    touchpadMouseScrollInvert: Boolean(config.touchpadMouseScrollInvert),
    touchpadMouseTap: Boolean(config.touchpadMouseTap),
    touchpadMouseAccel: clampInteger(config.touchpadMouseAccel, 0, TOUCHPAD_MOUSE_ACCEL_MAX),
    touchpadMouseToggleButton: isMouseToggleButton(config.touchpadMouseToggleButton)
      ? config.touchpadMouseToggleButton : DEFAULT_CONFIG.touchpadMouseToggleButton,
    lightbarColor: clampInteger(config.lightbarColor, 0, 0xffffff),
    lightbarBattery: config.lightbarBattery === null ? null : Boolean(config.lightbarBattery),
    resetLightOnExit: Boolean(config.resetLightOnExit),
    lockLight: Boolean(config.lockLight),
    playerLightBattery: Boolean(config.playerLightBattery),
  };
}

function isTouchpadMouseSpeed(value: number): boolean {
  return (
    Number.isInteger(value) && value >= TOUCHPAD_MOUSE_SPEED_MIN && value <= TOUCHPAD_MOUSE_SPEED_MAX
  );
}

export function shouldSuggestSinglePacket(
  config: Pick<ConfigBody, "audioBufferLength" | "packetMode">,
): boolean {
  return config.packetMode === 0 && config.audioBufferLength < SINGLE_PACKET_BUFFER_THRESHOLD;
}

export function isStatusGpioPinAvailable(value: number): boolean {
  return Number.isInteger(value) && (value === STATUS_GPIO_DISABLED || STATUS_GPIO_PIN_SET.has(value));
}

export function configsEqual(left: ConfigBody | null, right: ConfigBody | null): boolean {
  if (!left || !right) {
    return left === right;
  }

  return (
    Math.abs(left.hapticsGain - right.hapticsGain) < 0.001 &&
    left.speakerVolume === right.speakerVolume &&
    left.headsetVolume === right.headsetVolume &&
    left.speakerGain === right.speakerGain &&
    left.speakerScale === right.speakerScale &&
    left.inactiveTime === right.inactiveTime &&
    left.disablePicoLed === right.disablePicoLed &&
    left.pollingRateMode === right.pollingRateMode &&
    left.audioBufferLength === right.audioBufferLength &&
    left.controllerMode === right.controllerMode &&
    left.enableUsbSn === right.enableUsbSn &&
    left.enableKeyboard === right.enableKeyboard &&
    left.micSelect === right.micSelect &&
    left.speakerSelect === right.speakerSelect &&
    left.enableWake === right.enableWake &&
    left.triggerReduce === right.triggerReduce &&
    left.lockVolume === right.lockVolume &&
    left.statusGpioPin === right.statusGpioPin &&
    left.statusGpioMode === right.statusGpioMode &&
    left.packetMode === right.packetMode &&
    left.disconnectOnDock === right.disconnectOnDock &&
    left.sleepOnDock === right.sleepOnDock &&
    left.touchpadMouse === right.touchpadMouse &&
    left.touchpadMouseSpeed === right.touchpadMouseSpeed &&
    left.touchpadMouseScrollSpeed === right.touchpadMouseScrollSpeed &&
    left.touchpadMouseScrollInvert === right.touchpadMouseScrollInvert &&
    left.touchpadMouseTap === right.touchpadMouseTap &&
    left.touchpadMouseAccel === right.touchpadMouseAccel &&
    left.touchpadMouseToggleButton === right.touchpadMouseToggleButton &&
    left.lightbarColor === right.lightbarColor &&
    left.lightbarBattery === right.lightbarBattery &&
    left.resetLightOnExit === right.resetLightOnExit &&
    left.lockLight === right.lockLight &&
    left.playerLightBattery === right.playerLightBattery
  );
}

export function fieldIssue(
  issues: ConfigValidationIssue[],
  field: keyof ConfigBody,
): ConfigValidationIssue | undefined {
  return issues.find((issue) => issue.field === field);
}

export class ConfigDecodeError extends Error {
  constructor(
    public readonly code: "invalidConfig" | "invalidBytes" | "versionMismatch",
    public readonly values: Record<string, unknown>,
  ) {
    super(code);
    this.name = "ConfigDecodeError";
  }
}

interface DecodedConfigCandidate {
  version: number;
  config: ConfigBody;
}

function decodeAt(bytes: Uint8Array, offset: number): DecodedConfigCandidate | null {
  const available = bytes.byteLength - offset;
  if (available < CONFIG_BODY_MIN_SIZE) {
    return null;
  }

  const view = new DataView(bytes.buffer, bytes.byteOffset + offset, available);
  const lightbar = available >= 37 && view.getUint8(36) === 1;
  return {
    version: view.getUint8(0),
    config: {
      hapticsGain: view.getFloat32(1, true),
      speakerVolume: view.getUint8(5),
      headsetVolume: view.getUint8(6),
      speakerGain: view.getUint8(7),
      speakerScale: available >= 43 && view.getUint8(42) === 1 ? view.getUint8(41) : null,
      inactiveTime: view.getUint8(8),
      disablePicoLed: view.getUint8(9) === 1,
      pollingRateMode: view.getUint8(10) as PollingRateMode,
      audioBufferLength: view.getUint8(11),
      controllerMode: view.getUint8(12) as ControllerMode,
      enableUsbSn: view.getUint8(13) === 1,
      enableKeyboard: view.getUint8(14) === 1,
      micSelect: view.getUint8(15) as AudioDeviceSelect,
      speakerSelect: view.getUint8(16) as AudioDeviceSelect,
      enableWake: view.getUint8(17) === 1,
      triggerReduce: view.getUint8(18),
      lockVolume: view.getUint8(19) as LockVolumeMode,
      statusGpioPin: view.getUint8(20),
      statusGpioMode: view.getUint8(21) as StatusGpioMode,
      packetMode: view.getUint8(22) as PacketMode,
      disconnectOnDock: view.getUint8(23) === 1,
      sleepOnDock: available >= 25 ? view.getUint8(24) === 1 : false,
      // Firmware without the touchpad mouse (or a short read) reports zeros
      // here; zero means "default" for every touchpad field.
      touchpadMouse: (available >= 26 && view.getUint8(25) <= 2 ? view.getUint8(25) : 0) as TouchpadMouseMode,
      touchpadMouseSpeed: decodeTouchpadSpeed(view, 26, available),
      touchpadMouseScrollSpeed: decodeTouchpadSpeed(view, 27, available),
      touchpadMouseScrollInvert: available >= 29 ? view.getUint8(28) === 1 : false,
      touchpadMouseTap: available >= 30 ? view.getUint8(29) !== 1 : true,
      // 0 is a real setting here (acceleration off); only out-of-range means default.
      touchpadMouseAccel:
        available >= 31 && view.getUint8(30) <= TOUCHPAD_MOUSE_ACCEL_MAX
          ? view.getUint8(30)
          : TOUCHPAD_MOUSE_ACCEL_DEFAULT,
      lightbarColor: lightbar ? (view.getUint16(31) << 8) | view.getUint8(33) : DEFAULT_CONFIG.lightbarColor,
      lightbarBattery: available >= 45 && view.getUint8(44) === 1 ? view.getUint8(43) === 1 : null,
      resetLightOnExit: lightbar && view.getUint8(34) === 1,
      lockLight: lightbar && view.getUint8(35) === 1,
      playerLightBattery: available >= 39 && view.getUint8(38) === 1 && view.getUint8(37) === 1,
      touchpadMouseToggleButton: available >= 41 && view.getUint8(40) === 1
        ? view.getUint8(39) : DEFAULT_CONFIG.touchpadMouseToggleButton,
    },
  };
}

function decodeTouchpadSpeed(view: DataView, offset: number, available: number): number {
  const value = available > offset ? view.getUint8(offset) : 0;
  return isTouchpadMouseSpeed(value) ? value : TOUCHPAD_MOUSE_SPEED_DEFAULT;
}

function uniqueVersions(versions: number[]): number[] {
  return [...new Set(versions)];
}

function toUint8Array(source: ArrayBuffer | DataView | Uint8Array): Uint8Array {
  if (source instanceof Uint8Array) {
    return source;
  }

  if (source instanceof DataView) {
    return new Uint8Array(source.buffer, source.byteOffset, source.byteLength);
  }

  return new Uint8Array(source);
}

function roundToStep(value: number, step: number): number {
  return Math.round(value / step) * step;
}

function clampInteger(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)));
}
