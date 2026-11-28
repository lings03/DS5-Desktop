import type { ConfigBody } from "@/protocol/config";

/**
 * Fields the firmware only reads while building its USB descriptors
 * (DS5Dongle/src/usb_descriptors.cpp and the polling loop set up at
 * enumeration), so a change takes effect after the dongle re-enumerates.
 */
export const USB_RECONNECT_FIELDS = [
  "pollingRateMode",
  "controllerMode",
  "enableUsbSn",
  "enableKeyboard",
  "enableWake",
  "touchpadMouse",
] as const satisfies ReadonlyArray<keyof ConfigBody>;

export type UsbReconnectField = (typeof USB_RECONNECT_FIELDS)[number];

const USB_FIELD_SET = new Set<string>(USB_RECONNECT_FIELDS);

export function needsUsbReconnect(field: string): field is UsbReconnectField {
  return USB_FIELD_SET.has(field);
}

/** USB fields whose stored value differs from the one the dongle enumerated with. */
export function pendingUsbFields(enumerated: ConfigBody | null, stored: ConfigBody | null): UsbReconnectField[] {
  if (!enumerated || !stored) {
    return [];
  }
  return USB_RECONNECT_FIELDS.filter((field) =>
    // The descriptors only know whether the mouse is there, not which mode it is in.
    field === "touchpadMouse"
      ? (enumerated[field] !== 0) !== (stored[field] !== 0)
      : enumerated[field] !== stored[field],
  );
}
