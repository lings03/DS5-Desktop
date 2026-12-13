import {
  BUTTON_DISABLE_ID,
  BUTTON_REMAP_COUNT,
  BUTTON_SOURCE_COUNT,
  DUALSENSE_BUTTON_SOURCE_COUNT,
  REMAP_REPORT_SIZE,
  STICK_HOLD_MASK,
  STICK_MARKER,
  STICK_THRESHOLD_DEFAULT,
  STICK_THRESHOLD_OFFSET,
  TOUCHPAD_MARKER,
  TOUCHPAD_REMAP_SIZE,
  shortcutTriggerTranslationKey,
} from "@/protocol/buttons";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";

/** The table that leaves every button alone. */
export function identityRemap(size: number = BUTTON_REMAP_COUNT): number[] {
  const table = Array.from({ length: BUTTON_REMAP_COUNT }, (_, index) => index);
  if (size >= TOUCHPAD_REMAP_SIZE) table.push(...Array(8).fill(BUTTON_DISABLE_ID), TOUCHPAD_MARKER);
  if (size >= REMAP_REPORT_SIZE) {
    table.push(...Array(8).fill(BUTTON_DISABLE_ID), ...Array(8).fill(STICK_THRESHOLD_DEFAULT), 0, STICK_MARKER);
  }
  return table;
}

export const isTouchSource = (source: number) => source >= BUTTON_REMAP_COUNT && source < TOUCHPAD_REMAP_SIZE - 1;
export const isStickSource = (source: number) => source >= TOUCHPAD_REMAP_SIZE && source < STICK_THRESHOLD_OFFSET;

/** Buttons the model has: the Edge adds Fn keys and back paddles (23-26). */
export function sourceCount(model: ControllerModel): number {
  return model === "dualsense-edge" ? BUTTON_SOURCE_COUNT : DUALSENSE_BUTTON_SOURCE_COUNT;
}

export function isEdgeOnly(button: number): boolean {
  return button >= DUALSENSE_BUTTON_SOURCE_COUNT && button < BUTTON_SOURCE_COUNT;
}

/** A copy of `table` with `source` sending `target`. Out-of-range input returns an unchanged copy. */
export function setMapping(table: readonly number[], source: number, target: number): number[] {
  const next = [...table];
  if (
    Number.isInteger(source) &&
    source >= 0 &&
    source < table.length &&
    (source < BUTTON_SOURCE_COUNT || isTouchSource(source) || isStickSource(source)) &&
    Number.isInteger(target) &&
    target >= 0 &&
    target < BUTTON_REMAP_COUNT
  ) {
    next[source] = target;
    if (isStickSource(source) && target === BUTTON_DISABLE_ID) {
      const slot = source - TOUCHPAD_REMAP_SIZE;
      next[STICK_THRESHOLD_OFFSET + slot] = STICK_THRESHOLD_DEFAULT;
      next[STICK_HOLD_MASK] &= ~(1 << slot);
    }
  }
  return next;
}

export function resetMapping(table: readonly number[], source: number): number[] {
  return setMapping(table, source, source < BUTTON_SOURCE_COUNT ? source : BUTTON_DISABLE_ID);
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
  for (let source = BUTTON_REMAP_COUNT; source < Math.min(table.length, STICK_THRESHOLD_OFFSET); source++) {
    if ((isTouchSource(source) || isStickSource(source)) && table[source] !== BUTTON_DISABLE_ID) {
      result.push({ source, target: table[source] });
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
  return `buttons.${shortcutTriggerTranslationKey(button)}`;
}

/** Old profiles inherit new sections. Only materialise them on an explicit edit. */
export function inheritRemap(table: readonly number[], global: readonly number[]): readonly number[] {
  return table.length < global.length ? [...table, ...global.slice(table.length)] : table;
}
