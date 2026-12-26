import type { TFunction } from "i18next";
import { ButtonProtocolError } from "@/protocol/buttons";
import { ConfigDecodeError } from "@/protocol/config";
import { NO_DEVICE_SELECTED_ERROR, WEBHID_UNAVAILABLE_ERROR } from "@/protocol/ds5BridgeHid";

/** A translated, human message for anything a device operation can throw. */
export function errorMessage(cause: unknown, t: TFunction): string {
  if (cause instanceof ButtonProtocolError) {
    return t(`errors.${cause.code}`, cause.values);
  }

  if (cause instanceof ConfigDecodeError) {
    if (cause.code === "invalidConfig") {
      const fields = Array.isArray(cause.values.issues) ? cause.values.issues : [];
      const issues = fields.map((field) => t(`validation.${String(field)}`)).join("; ");
      return t("errors.invalidConfig", { issues });
    }
    if (cause.code === "versionMismatch") {
      return t("errors.configVersionMismatch", cause.values);
    }
    return t("errors.invalidBytes", cause.values);
  }

  const message = cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
  if (message === NO_DEVICE_SELECTED_ERROR) {
    return t("errors.noDeviceSelected");
  }
  if (message === WEBHID_UNAVAILABLE_ERROR) {
    return t("errors.webHidUnavailable");
  }
  if (message === "deviceClosed") {
    return t("errors.disconnected");
  }
  if (message === "flashSaveFailed") {
    return t("errors.flashSaveFailed");
  }
  return message || t("errors.unexpected");
}

/** The user closed the WebHID picker: not an error worth a toast. */
export function isPickerCancel(cause: unknown): boolean {
  return (
    (cause instanceof Error && cause.message === NO_DEVICE_SELECTED_ERROR) ||
    (cause instanceof DOMException && cause.name === "NotFoundError")
  );
}
