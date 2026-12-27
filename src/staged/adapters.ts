import type { ConfigBody } from "@/protocol/config";
import {
  STICK_HOLD_MASK, STICK_THRESHOLD_OFFSET, TOUCHPAD_REMAP_SIZE, shortcutSlotsEqual, type ShortcutSlot,
} from "@/protocol/buttons";
import { listAdapter, objectAdapter, type StagedAdapter } from "./staged";

/** Config fields; the float haptics gain is compared with the same tolerance as configsEqual. */
const configFields = objectAdapter<ConfigBody>((key, a, b) =>
  key === "hapticsGain" ? Math.abs(Number(a) - Number(b)) < 0.001 : a === b,
);

export const configAdapter: StagedAdapter<ConfigBody> = {
  diff: configFields.diff,
  rebase(from, onto, draft) {
    const next = configFields.rebase(from, onto, draft);
    // Reconnecting to older firmware must not turn an unsaved edit into a capability.
    if (onto.speakerScale === null) next.speakerScale = null;
    if (onto.lightbarBattery === null) next.lightbarBattery = null;
    return next;
  },
};

/** Count one edit per direction and rebase its hold bit independently. */
const bytes = listAdapter<number>();
export const remapAdapter: StagedAdapter<readonly number[]> = {
  diff(a, b) {
    const changed = new Set<string>();
    for (const key of bytes.diff(a, b)) {
      const index = Number(key);
      if (index === STICK_HOLD_MASK) {
        const mask = a[index] ^ b[index];
        for (let i = 0; i < 8; i++) {
          if (mask & (1 << i)) changed.add(String(TOUCHPAD_REMAP_SIZE + i));
        }
      } else if (index >= STICK_THRESHOLD_OFFSET && index < STICK_HOLD_MASK) {
        changed.add(String(TOUCHPAD_REMAP_SIZE + index - STICK_THRESHOLD_OFFSET));
      } else {
        changed.add(key);
      }
    }
    return [...changed];
  },
  rebase(from, onto, draft) {
    const next = [...bytes.rebase(from, onto, draft)];
    if (from.length > STICK_HOLD_MASK && onto.length > STICK_HOLD_MASK && draft.length > STICK_HOLD_MASK) {
      const mask = from[STICK_HOLD_MASK] ^ draft[STICK_HOLD_MASK];
      next[STICK_HOLD_MASK] = (onto[STICK_HOLD_MASK] & ~mask) | (draft[STICK_HOLD_MASK] & mask);
    }
    return next;
  },
};

/** Shortcut slots, one entry per slot. */
export const shortcutsAdapter = listAdapter<ShortcutSlot>((a, b) => shortcutSlotsEqual([a], [b]));
