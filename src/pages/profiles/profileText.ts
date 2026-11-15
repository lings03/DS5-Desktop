import type { ProfileIdentity } from "@/desktop/profilesApi";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";

type Translate = (key: string, values?: Record<string, unknown>) => string;

export function modelName(model: Exclude<ProfileIdentity, "native">, t: Translate): string {
  return t(model === "dualsenseEdge" ? "device.modelDualSenseEdge" : "device.modelDualSense");
}

/** The profile document's model name to the editors' / artwork's one. */
export function toControllerModel(model: Exclude<ProfileIdentity, "native">): ControllerModel {
  return model === "dualsenseEdge" ? "dualsense-edge" : "dualsense";
}
