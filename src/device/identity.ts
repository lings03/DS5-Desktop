import { DUALSENSE_EDGE_PRODUCT_ID, type ControllerModel } from "@/protocol/ds5BridgeHid";
import type { DongleStatus } from "@/protocol/status";

export interface ControllerIdentity {
  /** The controller in the user's hands. */
  real: ControllerModel;
  /** What the PC was told it is. */
  presented: ControllerModel;
  /** The two differ (controller_mode or a game profile). */
  emulated: boolean;
  /** `real` comes from the dongle's link status rather than the USB product id. */
  confirmed: boolean;
}

/**
 * The USB product id is the identity the PC sees. The real model is only
 * known from the extended status; without it the presented one is the best guess.
 */
export function resolveIdentity(productId: number | null, status: DongleStatus | null): ControllerIdentity | null {
  const link = status?.link ?? null;
  if (link ? !link.controllerConnected : productId === null) {
    return null;
  }
  const presented: ControllerModel = link
    ? link.presentedEdge
      ? "dualsense-edge"
      : "dualsense"
    : productId === DUALSENSE_EDGE_PRODUCT_ID
      ? "dualsense-edge"
      : "dualsense";
  const real: ControllerModel = link ? (link.realEdge ? "dualsense-edge" : "dualsense") : presented;
  return { real, presented, emulated: link ? link.emulated || real !== presented : false, confirmed: Boolean(link) };
}

/** Firmware with the extended status (and runtime profiles); false for older builds. */
export function supportsRuntimeProfiles(status: DongleStatus | null): boolean | null {
  if (!status) {
    return null;
  }
  return status.source === "extended" && status.statusVersion >= 1;
}

export function modelKey(model: ControllerModel): "device.modelDualSense" | "device.modelDualSenseEdge" {
  return model === "dualsense-edge" ? "device.modelDualSenseEdge" : "device.modelDualSense";
}
