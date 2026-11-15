import {
  BUTTON_DISABLE_ID,
  BUTTON_REMAP_COUNT,
  BUTTON_SOURCE_COUNT,
  BUTTON_TRANSLATION_KEYS,
  DUALSENSE_BUTTON_SOURCE_COUNT,
} from "@/protocol/buttons";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";

/** The table that leaves every button alone. */
export function identityRemap(): number[] {
  return Array.from({ length: BUTTON_REMAP_COUNT }, (_, index) => index);
}

/** Buttons the model has: the Edge adds Fn keys and back paddles (23-26). */
export function sourceCount(model: ControllerModel): number {
  return model === "dualsense-edge" ? BUTTON_SOURCE_COUNT : DUALSENSE_BUTTON_SOURCE_COUNT;
}

export function isEdgeOnly(button: number): boolean {
  return button >= DUALSENSE_BUTTON_SOURCE_COUNT && button < BUTTON_SOURCE_COUNT;
}

/** A copy of `table` with `source` sending `target`. Out-of-range input returns an unchanged copy. */
export function setMapping(table: readonly number[], source: number, target: number): number[] {
  const next = normalizeTable(table);
  if (
    Number.isInteger(source) &&
    source >= 0 &&
    source < BUTTON_SOURCE_COUNT &&
    Number.isInteger(target) &&
    target >= 0 &&
    target < BUTTON_REMAP_COUNT
  ) {
    next[source] = target;
  }
  return next;
}

export function resetMapping(table: readonly number[], source: number): number[] {
  return setMapping(table, source, source);
}

export interface Mapping {
  source: number;
  target: number;
}

/** Sources that do not send themselves, in source order. */
export function changedMappings(table: readonly number[]): Mapping[] {
  const result: Mapping[] = [];
  for (let source = 0; source < BUTTON_SOURCE_COUNT; source += 1) {
    const target = table[source] ?? source;
    if (target !== source) {
      result.push({ source, target });
    }
  }
  return result;
}

export interface TargetGroup {
  /** i18n key of the group label. */
  label: string;
  targets: number[];
}

/** What a source can send, grouped like the controller's layout. */
export function targetGroups(model: ControllerModel): TargetGroup[] {
  const groups: TargetGroup[] = [
    { label: "remap.groups.dpad", targets: [0, 1, 2, 3, 4, 5, 6, 7] },
    { label: "remap.groups.face", targets: [11, 10, 9, 8] },
    { label: "remap.groups.shoulders", targets: [12, 13, 14, 15] },
    { label: "remap.groups.sticks", targets: [18, 19] },
    { label: "remap.groups.system", targets: [16, 17, 20, 21, 22] },
  ];
  if (model === "dualsense-edge") {
    groups.push({ label: "remap.groups.edge", targets: [23, 24, 25, 26] });
  }
  groups.push({ label: "remap.groups.none", targets: [BUTTON_DISABLE_ID] });
  return groups;
}

/** i18n key for a button (source or target) id. */
export function buttonKey(button: number): string {
  return `buttons.${BUTTON_TRANSLATION_KEYS[button] ?? BUTTON_TRANSLATION_KEYS[0]}`;
}

function normalizeTable(table: readonly number[]): number[] {
  const base = identityRemap();
  table.slice(0, BUTTON_REMAP_COUNT).forEach((value, index) => {
    base[index] = value;
  });
  return base;
}
