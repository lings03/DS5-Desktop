import {
  SHORTCUT_ACTION_BT_DISCONNECT,
  SHORTCUT_ACTION_CONSUMER,
  SHORTCUT_ACTION_KEYBOARD,
  SHORTCUT_COUNT,
  SHORTCUT_FLAG_DOUBLE_TAP,
  SHORTCUT_FLAG_HOLD,
  SHORTCUT_FLAG_MODIFIER_HOLD,
  SHORTCUT_TRIGGER_DOUBLE_TAP,
  SHORTCUT_TRIGGER_TAP,
  createDisabledShortcut,
  isShortcutDisabled,
  isShortcutSlotValid,
  type ShortcutAction,
  type ShortcutSlot,
} from "@/protocol/buttons";
import { CONSUMER_OPTIONS, MODIFIER_OPTIONS, consumerLabel, keyLabel } from "@/protocol/shortcutCatalog";
import { getGesture, type TriggerGesture } from "@/protocol/shortcutGestures";

/** Gestures offered in the editor; "modifierHold" is a switch on top of "holdChord". */
export const EDITOR_GESTURES = ["tap", "doubleTap", "chord", "doubleChord", "hold", "holdChord"] as const;
export type EditorGesture = (typeof EDITOR_GESTURES)[number];

/** Win + G on a PS tap: a harmless, visible starting point. */
export function starterShortcut(): ShortcutSlot {
  return {
    triggerA: 20,
    triggerB: SHORTCUT_TRIGGER_TAP,
    action: SHORTCUT_ACTION_KEYBOARD,
    payload: [0x08, 0x0a, 0],
    flags: 0,
  };
}

export function cloneSlot(slot: ShortcutSlot): ShortcutSlot {
  return { ...slot, payload: [...slot.payload] as [number, number, number] };
}

/** A copy of `slots` (always SHORTCUT_COUNT long) with one slot replaced. */
export function replaceSlot(slots: readonly ShortcutSlot[], index: number, slot: ShortcutSlot): ShortcutSlot[] {
  const next = Array.from({ length: SHORTCUT_COUNT }, (_, i) => cloneSlot(slots[i] ?? createDisabledShortcut()));
  if (index >= 0 && index < SHORTCUT_COUNT) {
    next[index] = cloneSlot(slot);
  }
  return next;
}

export function editorGesture(slot: ShortcutSlot): { gesture: EditorGesture; modifierHold: boolean } {
  const gesture: TriggerGesture = isShortcutDisabled(slot) ? "tap" : getGesture(slot);
  return gesture === "modifierHold" ? { gesture: "holdChord", modifierHold: true } : { gesture, modifierHold: false };
}

/** Switching the output type keeps what still makes sense and fills in the rest. */
export function withAction(slot: ShortcutSlot, action: ShortcutAction): ShortcutSlot {
  if (action === SHORTCUT_ACTION_CONSUMER) {
    const usage = slot.action === SHORTCUT_ACTION_CONSUMER ? slot.payload[0] | (slot.payload[1] << 8) : CONSUMER_OPTIONS[1].value;
    return { ...slot, action, payload: [usage & 0xff, usage >> 8, 0] };
  }
  if (action === SHORTCUT_ACTION_BT_DISCONNECT) {
    return { ...slot, action, payload: [0, 0, 0] };
  }
  return {
    ...slot,
    action: SHORTCUT_ACTION_KEYBOARD,
    payload: slot.action === SHORTCUT_ACTION_KEYBOARD ? [...slot.payload] : [0x08, 0x0a, 0],
  };
}

export function toggleModifier(slot: ShortcutSlot, modifier: number): ShortcutSlot {
  return { ...slot, payload: [slot.payload[0] ^ modifier, slot.payload[1], 0] };
}

export function withKey(slot: ShortcutSlot, usage: number): ShortcutSlot {
  return { ...slot, payload: [slot.payload[0], usage, 0] };
}

export function withConsumer(slot: ShortcutSlot, usage: number): ShortcutSlot {
  return { ...slot, payload: [usage & 0xff, usage >> 8, 0] };
}

export function consumerUsage(slot: ShortcutSlot): number {
  return slot.payload[0] | (slot.payload[1] << 8);
}

/** The i18n key explaining why a slot cannot be saved, or null when it is fine. */
export function slotProblem(slot: ShortcutSlot): string | null {
  if (isShortcutDisabled(slot) || isShortcutSlotValid(slot)) {
    return null;
  }
  if ((slot.flags & SHORTCUT_FLAG_MODIFIER_HOLD) !== 0) {
    const noModifier = slot.payload[0] === 0;
    const noKey = slot.payload[1] < 0x04;
    if (noModifier && noKey) return "shortcuts.problem.modifierHoldBoth";
    if (noModifier) return "shortcuts.problem.modifierHoldModifier";
    if (noKey) return "shortcuts.problem.modifierHoldKey";
  }
  return "shortcuts.problem.incomplete";
}

export function allSlotsValid(slots: readonly ShortcutSlot[]): boolean {
  return slots.every((slot) => slotProblem(slot) === null);
}

/**
 * Whether some slot's action has no USB interface to go out on (firmware
 * update_shortcut_permissions()): Wake adds the keyboard but not the media one.
 */
export function needsKeyboardInterface(
  slots: readonly ShortcutSlot[],
  config: { enableKeyboard: boolean; enableWake: boolean },
): boolean {
  return slots.some((slot) => {
    if (isShortcutDisabled(slot)) return false;
    if (slot.action === SHORTCUT_ACTION_KEYBOARD) return !config.enableKeyboard && !config.enableWake;
    return slot.action === SHORTCUT_ACTION_CONSUMER && !config.enableKeyboard;
  });
}

type Translate = (key: string, values?: Record<string, unknown>) => string;

/** "PS", "PS ×2", "L1 + R1", "L1 + R1 · Hold" … */
export function triggerSummary(slot: ShortcutSlot, t: Translate, button: (id: number) => string): string {
  if (isShortcutDisabled(slot)) {
    return t("shortcuts.emptySlot");
  }
  const first = button(slot.triggerA);
  if (slot.flags & SHORTCUT_FLAG_MODIFIER_HOLD) {
    return t("shortcuts.modifierHoldSummary", { first, second: button(slot.triggerB) });
  }
  const hold = slot.flags & SHORTCUT_FLAG_HOLD ? ` · ${t("shortcuts.gestures.hold")}` : "";
  if (slot.triggerB === SHORTCUT_TRIGGER_TAP) {
    return first + hold;
  }
  if (slot.triggerB === SHORTCUT_TRIGGER_DOUBLE_TAP) {
    return `${first} ×2`;
  }
  const double = slot.flags & SHORTCUT_FLAG_DOUBLE_TAP ? " ×2" : "";
  return `${first} + ${button(slot.triggerB)}${double}${hold}`;
}

/** "Win + G", "Volume Up", "Disconnect Bluetooth" … */
export function actionSummary(slot: ShortcutSlot, t: Translate): string {
  if (isShortcutDisabled(slot)) {
    return t("shortcuts.emptySlotHint");
  }
  if (slot.action === SHORTCUT_ACTION_BT_DISCONNECT) {
    return t("shortcuts.actions.disconnect");
  }
  if (slot.action === SHORTCUT_ACTION_CONSUMER) {
    return consumerLabel(consumerUsage(slot));
  }
  const parts = MODIFIER_OPTIONS.filter(({ value }) => slot.payload[0] & value).map(({ label }) => label);
  if (slot.payload[1]) {
    parts.push(keyLabel(slot.payload[1]));
  }
  return parts.join(" + ") || t("shortcuts.problem.incompleteShort");
}
