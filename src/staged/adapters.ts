import type { ConfigBody } from "@/protocol/config";
import { shortcutSlotsEqual, type ShortcutSlot } from "@/protocol/buttons";
import { listAdapter, objectAdapter } from "./staged";

/** Config fields; the float haptics gain is compared with the same tolerance as configsEqual. */
export const configAdapter = objectAdapter<ConfigBody>((key, a, b) =>
  key === "hapticsGain" ? Math.abs(Number(a) - Number(b)) < 0.001 : a === b,
);

/** Button remap table, one entry per source button. */
export const remapAdapter = listAdapter<number>();

/** Shortcut slots, one entry per slot. */
export const shortcutsAdapter = listAdapter<ShortcutSlot>((a, b) => shortcutSlotsEqual([a], [b]));
