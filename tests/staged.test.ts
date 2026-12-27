import { describe, expect, test } from "bun:test";
import { changedKeys, initialStaged, stagedReducer, type StagedState } from "../src/staged/staged";
import { configAdapter, remapAdapter, shortcutsAdapter } from "../src/staged/adapters";
import { DEFAULT_CONFIG, type ConfigBody } from "../src/protocol/config";
import { createDefaultShortcutSlots, type ShortcutSlot } from "../src/protocol/buttons";
import { identityRemap } from "../src/editors/remap/remapModel";

const reduce = (state: StagedState<ConfigBody>, action: Parameters<typeof stagedReducer<ConfigBody>>[2]) =>
  stagedReducer(configAdapter, state, action);

describe("staged config edits", () => {
  test("reconnecting to older firmware drops only the unsupported light bar edit", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, lightbarBattery: false, playerLightBattery: true } });
    state = reduce(state, { type: "sync", base: { ...DEFAULT_CONFIG, lightbarBattery: null } });
    expect(state.draft?.lightbarBattery).toBeNull();
    expect(changedKeys(configAdapter, state)).toEqual(["playerLightBattery"]);
  });

  test("a pending volume cannot enable the slider on a dongle without speaker scaling", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, speakerScale: 30, speakerGain: 1 } });
    state = reduce(state, { type: "sync", base: { ...DEFAULT_CONFIG, speakerScale: null } });
    expect(state.draft?.speakerScale).toBeNull();
    expect(changedKeys(configAdapter, state)).toEqual(["speakerGain"]);
  });

  test("edits change the draft only; the base is what the device holds", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...state.draft!, packetMode: 1, enableKeyboard: true } });

    expect(state.base).toBe(DEFAULT_CONFIG);
    expect(changedKeys(configAdapter, state).sort()).toEqual(["enableKeyboard", "packetMode"]);
  });

  test("discard returns to the device values", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, inactiveTime: 5 } });
    state = reduce(state, { type: "discard" });

    expect(changedKeys(configAdapter, state)).toEqual([]);
    expect(state.draft).toEqual(DEFAULT_CONFIG);
  });

  test("a new device value is rebased under the user's edits", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, inactiveTime: 5 } });
    // Something else changed another field on the dongle.
    state = reduce(state, { type: "sync", base: { ...DEFAULT_CONFIG, hapticsGain: 1.5 } });

    expect(state.draft!.inactiveTime).toBe(5);
    expect(state.draft!.hapticsGain).toBe(1.5);
    expect(changedKeys(configAdapter, state)).toEqual(["inactiveTime"]);
  });

  test("a save clears the change once the device reports the same value", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    const edited = { ...DEFAULT_CONFIG, sleepOnDock: true, pollingRateMode: 2 as const };
    state = reduce(state, { type: "edit", draft: edited });
    state = reduce(state, { type: "sync", base: edited });

    expect(changedKeys(configAdapter, state)).toEqual([]);
  });

  test("a field the firmware did not keep stays a pending change", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, sleepOnDock: true, packetMode: 1 } });
    // Older firmware stored packet_mode but dropped sleep_on_dock.
    state = reduce(state, { type: "sync", base: { ...DEFAULT_CONFIG, packetMode: 1 } });

    expect(changedKeys(configAdapter, state)).toEqual(["sleepOnDock"]);
  });

  test("edits survive a disconnect and are rebased on reconnect", () => {
    let state = initialStaged<ConfigBody>(DEFAULT_CONFIG);
    state = reduce(state, { type: "edit", draft: { ...DEFAULT_CONFIG, triggerReduce: 4 } });
    state = reduce(state, { type: "sync", base: null });

    expect(state.base).toBeNull();
    expect(changedKeys(configAdapter, state)).toEqual(["triggerReduce"]);

    state = reduce(state, { type: "sync", base: { ...DEFAULT_CONFIG, speakerGain: 5 } });
    expect(state.draft).toEqual({ ...DEFAULT_CONFIG, speakerGain: 5, triggerReduce: 4 });
  });

  test("nothing can be edited before the device was ever read", () => {
    const state = reduce(initialStaged<ConfigBody>(null), { type: "edit", draft: DEFAULT_CONFIG });
    expect(state.draft).toBeNull();
  });

  test("haptics gain compares with float tolerance", () => {
    const state = reduce(initialStaged<ConfigBody>({ ...DEFAULT_CONFIG, hapticsGain: 1.25 }), {
      type: "edit",
      draft: { ...DEFAULT_CONFIG, hapticsGain: 1.2500001 },
    });
    expect(changedKeys(configAdapter, state)).toEqual([]);
  });
});

describe("staged tables", () => {
  test("stick edits count once per direction and preserve other hold bits on reconnect", () => {
    const base = identityRemap(55);
    const draft = [...base];
    draft[37] = 12;
    draft[45] = 50;
    draft[53] = 1;
    const current = [...base];
    current[53] = 128;
    expect(remapAdapter.diff(base, draft)).toEqual(["37"]);
    expect(remapAdapter.rebase(base, current, draft)[53]).toBe(129);
  });

  test("remap changes count per source button and rebase per entry", () => {
    const base = identityRemap();
    let state = initialStaged<readonly number[]>(base);
    const draft = [...base];
    draft[12] = 13;
    draft[25] = 27;
    state = stagedReducer(remapAdapter, state, { type: "edit", draft });
    expect(changedKeys(remapAdapter, state)).toEqual(["12", "25"]);

    const newBase = [...base];
    newBase[8] = 9;
    state = stagedReducer(remapAdapter, state, { type: "sync", base: newBase });
    expect(state.draft![8]).toBe(9);
    expect(state.draft![12]).toBe(13);
  });

  test("shortcut slots compare by content, not identity", () => {
    const base = createDefaultShortcutSlots();
    const slot: ShortcutSlot = { triggerA: 20, triggerB: 0xfd, action: 0, payload: [8, 10, 0], flags: 0 };
    let state = initialStaged<readonly ShortcutSlot[]>(base);
    state = stagedReducer(shortcutsAdapter, state, {
      type: "edit",
      draft: base.map((entry, index) => (index === 3 ? slot : { ...entry, payload: [...entry.payload] })),
    });
    expect(changedKeys(shortcutsAdapter, state)).toEqual(["3"]);
  });
});
