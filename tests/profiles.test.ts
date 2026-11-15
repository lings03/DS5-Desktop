import { describe, expect, test } from "bun:test";
import type { GameProfile, ProfileConfig, ProfileEngineState } from "../src/desktop/profilesApi";
import { createDisabledShortcut, type ShortcutSlot } from "../src/protocol/buttons";
import { resolvePhysicalButton } from "../src/protocol/controllerState";
import {
  activeOverlayRemap,
  addExecutable,
  canSave,
  checkDraft,
  draftChanges,
  draftToProfile,
  duplicateProfile,
  executableFileName,
  executableKind,
  exitGraceOptions,
  filterRunningApps,
  identityIsNoOp,
  liveBadges,
  moveProfile,
  nameFromTitle,
  newDraft,
  newProfileId,
  overridingProfile,
  parseBackendIssues,
  profileToDraft,
  removeProfile,
  slotsFromBytes,
  slotsToBytes,
  startingRemap,
  startingShortcuts,
  summarizeProfile,
  upsertProfile,
  withCustomRemap,
  withCustomShortcuts,
} from "../src/profiles/profileModel";

const identity = () => Array.from({ length: 28 }, (_, index) => index);

function profile(id: string, extra: Partial<GameProfile> = {}): GameProfile {
  return {
    id,
    name: `Game ${id}`,
    enabled: true,
    executables: [`${id}.exe`],
    identity: "native",
    remap: null,
    shortcuts: null,
    ...extra,
  };
}

function engine(extra: Partial<ProfileEngineState> = {}): ProfileEngineState {
  return {
    enabled: true,
    paused: false,
    suspended: null,
    firmware: "supported",
    devicePresent: true,
    controller: "dualsenseEdge",
    identityProfileId: null,
    identityProfileName: null,
    identityLingering: false,
    mappingProfileId: null,
    mappingProfileName: null,
    foreground: null,
    desired: { identity: null, remap: false, shortcuts: false },
    applied: { identity: null, remap: false, shortcuts: false },
    ...extra,
  };
}

const ps: ShortcutSlot = { triggerA: 20, triggerB: 0xfd, action: 0, payload: [0x08, 0x0a, 0], flags: 0 };

describe("draft round trip", () => {
  test("profile -> draft -> profile keeps every field", () => {
    const slots = Array.from({ length: 9 }, () => [0xff, 0xff, 0, 0, 0, 0, 0]);
    slots[2] = [20, 0xfd, 0, 0x08, 0x0a, 0, 0];
    const remap = identity();
    remap[12] = 14;
    const original = profile("a", { identity: "dualsense", remap, shortcuts: slots, enabled: false });
    const draft = profileToDraft(original);
    expect(draft.isNew).toBe(false);
    expect(draft.shortcuts?.[2]).toEqual(ps);
    expect(draftToProfile(draft)).toEqual(original);
    expect(draftChanges(draft, original)).toEqual([]);
    // A disabled slot written differently elsewhere is not an edit.
    const loose = { ...original, shortcuts: slots.map((slot) => (slot[0] === 0xff ? [0xff, 0, 0, 0, 0, 0, 0] : slot)) };
    expect(draftChanges(profileToDraft(loose), loose)).toEqual([]);
  });

  test("slots: disabled and short slots decode as empty, encode as 0xFF", () => {
    const decoded = slotsFromBytes([[0xff, 1, 2, 3, 4, 5, 6], [1, 2]]);
    expect(decoded).toHaveLength(9);
    expect(decoded[0]).toEqual(createDisabledShortcut());
    expect(decoded[1]).toEqual(createDisabledShortcut());
    expect(slotsToBytes([ps])[0]).toEqual([20, 0xfd, 0, 0x08, 0x0a, 0, 0]);
    expect(slotsToBytes([ps])[8]).toEqual([0xff, 0xff, 0, 0, 0, 0, 0]);
  });

  test("changes are reported per field; a new draft is always dirty", () => {
    const saved = profile("a");
    const draft = { ...profileToDraft(saved), name: "  Game a  " };
    expect(draftChanges(draft, saved)).toEqual([]);
    expect(draftChanges({ ...draft, identity: "dualsense", executables: ["b.exe"] }, saved)).toEqual([
      "executables",
      "identity",
    ]);
    expect(draftChanges(newDraft("n"), null)).toHaveLength(6);
  });

  test("switching a table to global keeps the custom one aside", () => {
    const global = identity();
    global[9] = 10;
    let draft = withCustomRemap(newDraft("x"), true, () => global);
    expect(draft.remap).toEqual(global);
    draft = { ...draft, remap: [...global.slice(0, 27), 9] };
    const custom = draft.remap;
    draft = withCustomRemap(draft, false, () => identity());
    expect(draft.remap).toBeNull();
    draft = withCustomRemap(draft, true, () => identity());
    expect(draft.remap).toEqual(custom);
    expect(draftToProfile(withCustomRemap(draft, false, identity)).remap).toBeNull();

    let shortcuts = withCustomShortcuts(newDraft("y"), true, () => [ps, ...Array.from({ length: 8 }, createDisabledShortcut)]);
    expect(shortcuts.shortcuts?.[0]).toEqual(ps);
    shortcuts = withCustomShortcuts(shortcuts, false, () => []);
    expect(shortcuts.stash.shortcuts?.[0]).toEqual(ps);
  });

  test("a new custom table starts from the global one, else from defaults", () => {
    const global = identity();
    global[0] = 4;
    expect(startingRemap(global)).toEqual(global);
    expect(startingRemap(global)).not.toBe(global);
    expect(startingRemap(null)).toEqual(identity());
    expect(startingShortcuts(null).every((slot) => slot.triggerA === 0xff)).toBe(true);
    const globalSlots = [ps, ...Array.from({ length: 8 }, createDisabledShortcut)];
    const copy = startingShortcuts(globalSlots);
    expect(copy[0]).toEqual(ps);
    expect(copy[0]).not.toBe(ps);
  });
});

describe("executables", () => {
  test("kind and file name", () => {
    expect(executableKind("eldenring.exe")).toBe("name");
    expect(executableKind("C:\\Games\\x.exe")).toBe("path");
    expect(executableKind("D:/Games/x.exe")).toBe("path");
    expect(executableFileName("C:\\Games\\Elden Ring\\eldenring.exe")).toBe("eldenring.exe");
  });

  test("adding trims, strips quotes and refuses duplicates case-insensitively", () => {
    expect(addExecutable([], '  "C:\\Games\\a.exe" ')).toEqual({ list: ["C:\\Games\\a.exe"], added: true });
    expect(addExecutable(["EldenRing.exe"], "eldenring.EXE").added).toBe(false);
    expect(addExecutable(["C:\\Games\\a.exe"], "c:/games/A.exe").added).toBe(false);
    expect(addExecutable(["a.exe"], "   ").added).toBe(false);
  });

  test("a profile name from a window title", () => {
    expect(nameFromTitle("ELDEN RING™", "eldenring.exe")).toBe("ELDEN RING™");
    expect(nameFromTitle("Untitled-1 @ 66.7% (RGB/8) - Adobe Photoshop", "Photoshop.exe")).toBe("Adobe Photoshop");
    expect(nameFromTitle("", "C:\\x\\Hollow Knight.exe")).toBe("Hollow Knight");
  });

  test("running apps filter on title, file name and path", () => {
    const apps = [
      { exeName: "eldenring.exe", title: "ELDEN RING™", path: "C:\\Steam\\eldenring.exe" },
      { exeName: "chrome.exe", title: "Patch notes", path: null },
    ];
    expect(filterRunningApps(apps, "")).toHaveLength(2);
    expect(filterRunningApps(apps, "ring")).toHaveLength(1);
    expect(filterRunningApps(apps, "STEAM")[0].exeName).toBe("eldenring.exe");
    expect(filterRunningApps(apps, "patch")[0].exeName).toBe("chrome.exe");
  });
});

describe("client-side checks", () => {
  test("name, extension and shortcut slots block saving", () => {
    const draft = { ...newDraft("x"), executables: ["game", "ok.exe"], shortcuts: [{ ...ps, payload: [0, 0, 0] as [number, number, number] }] };
    const issues = checkDraft(draft);
    expect(issues.map((issue) => issue.key)).toEqual([
      "profiles.issues.nameEmpty",
      "profiles.issues.exeExtension",
      "profiles.issues.shortcutsIncomplete",
    ]);
    expect(issues[1].entry).toBe("game");
    expect(canSave(issues)).toBe(false);
  });

  test("no program and no effect are hints, not errors", () => {
    const issues = checkDraft({ ...newDraft("x"), name: "Game" });
    expect(issues.map((issue) => issue.key)).toEqual(["profiles.issues.noExecutables", "profiles.issues.doesNothing"]);
    expect(canSave(issues)).toBe(true);
  });
});

describe("backend validation message", () => {
  test("splits every entry and finds the field", () => {
    const message =
      'profiles[2] ("Elden Ring"): remap[5] = 30 exceeds 27; profiles[0]: name is empty; ' +
      'profiles[1] ("Odd; name"): executable "ga*me.exe": contains characters that are not valid in a file name; ' +
      "exitGraceSeconds 9999 exceeds 600";
    expect(parseBackendIssues(message)).toEqual([
      { index: 2, field: "remap", message: "remap[5] = 30 exceeds 27" },
      { index: 0, field: "name", message: "name is empty" },
      {
        index: 1,
        field: "executables",
        entry: "ga*me.exe",
        message: "contains characters that are not valid in a file name",
      },
      { index: null, field: "general", message: "exitGraceSeconds 9999 exceeds 600" },
    ]);
  });

  test("escaped quotes in names and executables", () => {
    const [issue] = parseBackendIssues('profiles[3] ("A \\"quoted\\" game"): executable "C:\\\\x\\\\": is a directory, not a program');
    expect(issue).toEqual({ index: 3, field: "executables", entry: "C:\\x\\", message: "is a directory, not a program" });
    expect(parseBackendIssues('profiles[4] ("x"): duplicate id')[0].field).toBe("general");
    expect(parseBackendIssues("profiles[1]: shortcuts has 8 slots, expected 9")[0].field).toBe("shortcuts");
  });
});

describe("list operations", () => {
  const list = [profile("a"), profile("b"), profile("c")];

  test("move keeps everything else in place and ignores moves out of range", () => {
    expect(moveProfile(list, 2, -1).map((p) => p.id)).toEqual(["a", "c", "b"]);
    expect(moveProfile(list, 0, 1).map((p) => p.id)).toEqual(["b", "a", "c"]);
    expect(moveProfile(list, 0, -1).map((p) => p.id)).toEqual(["a", "b", "c"]);
    expect(moveProfile(list, 2, 1).map((p) => p.id)).toEqual(["a", "b", "c"]);
  });

  test("duplicate lands right below with a new id and deep-copied tables", () => {
    const withTable = [profile("a", { remap: identity(), shortcuts: [[1, 2, 3, 4, 5, 6, 7]] }), profile("b")];
    const next = duplicateProfile(withTable, 0, "a2", (name) => `${name} (copy)`);
    expect(next.map((p) => p.id)).toEqual(["a", "a2", "b"]);
    expect(next[1].name).toBe("Game a (copy)");
    expect(next[1].remap).toEqual(withTable[0].remap);
    expect(next[1].remap).not.toBe(withTable[0].remap);
    expect(next[1].shortcuts?.[0]).not.toBe(withTable[0].shortcuts?.[0]);
  });

  test("upsert replaces in place or appends; remove by id", () => {
    expect(upsertProfile(list, { ...list[1], name: "B" }).map((p) => p.name)).toEqual(["Game a", "B", "Game c"]);
    expect(upsertProfile(list, profile("d")).map((p) => p.id)).toEqual(["a", "b", "c", "d"]);
    expect(removeProfile(list, "b").map((p) => p.id)).toEqual(["a", "c"]);
  });

  test("new ids are unique and within the backend limit", () => {
    const values = [0.5, 0.5, 0.25];
    const id = newProfileId([{ id: newProfileId([], () => 0.5) }], () => values.shift() ?? 0.1);
    expect(id).not.toBe(newProfileId([], () => 0.5));
    expect(id.length).toBeLessThanOrEqual(64);
  });

  test("exit grace options include an unusual stored value", () => {
    expect(exitGraceOptions(10)).toContain(10);
    expect(exitGraceOptions(25)).toEqual([0, 5, 10, 15, 25, 30, 60, 120, 300, 600]);
  });
});

describe("live state", () => {
  test("summary counts changed buttons and used slots", () => {
    const remap = identity();
    remap[1] = 2;
    const slots = Array.from({ length: 9 }, () => [0xff, 0, 0, 0, 0, 0, 0]);
    slots[4] = [20, 0xfd, 0, 8, 10, 0, 0];
    expect(summarizeProfile(profile("a", { identity: "dualsense", remap, shortcuts: slots }))).toEqual({
      identity: "dualsense",
      remapChanges: 1,
      shortcutSlots: 1,
    });
    expect(summarizeProfile(profile("b"))).toEqual({ identity: null, remapChanges: null, shortcutSlots: null });
  });

  test("badges: emulating, running without override, lingering, mapping", () => {
    const emulating = engine({ identityProfileId: "a", desired: { identity: "dualsense", remap: false, shortcuts: false } });
    expect(liveBadges(emulating, "a")).toEqual([{ kind: "emulating", model: "dualsense" }]);
    expect(liveBadges(emulating, "b")).toEqual([]);
    expect(liveBadges(engine({ identityProfileId: "a" }), "a")).toEqual([{ kind: "running" }]);
    expect(liveBadges(engine({ identityProfileId: "a", identityLingering: true }), "a")).toEqual([{ kind: "lingering" }]);
    const mapping = engine({ mappingProfileId: "m", desired: { identity: null, remap: true, shortcuts: false } });
    expect(liveBadges(mapping, "m")).toEqual([{ kind: "mapping" }]);
    expect(liveBadges({ ...emulating, paused: true }, "a")).toEqual([]);
    expect(liveBadges({ ...emulating, enabled: false }, "a")).toEqual([]);
    expect(liveBadges({ ...emulating, firmware: "unsupported" }, "a")).toEqual([]);
  });

  test("the controller's own model is a no-op identity", () => {
    expect(identityIsNoOp("dualsenseEdge", "dualsenseEdge")).toBe(true);
    expect(identityIsNoOp("dualsense", "dualsenseEdge")).toBe(false);
    expect(identityIsNoOp("native", "dualsense")).toBe(false);
    expect(identityIsNoOp("dualsense", null)).toBe(false);
  });

  test("overriding profile only while its part is applied", () => {
    const state = engine({
      mappingProfileId: "m",
      mappingProfileName: "Photoshop",
      applied: { identity: null, remap: true, shortcuts: false },
    });
    expect(overridingProfile(state, "remap")).toEqual({ id: "m", name: "Photoshop" });
    expect(overridingProfile(state, "shortcuts")).toBeNull();
    expect(overridingProfile(engine(), "remap")).toBeNull();
  });
});

describe("captures under a profile overlay", () => {
  // L1 and L2 swapped by the profile; the stored table is the identity.
  const swapped = identity();
  swapped[12] = 14;
  swapped[14] = 12;
  const config: ProfileConfig = {
    version: 1,
    enabled: true,
    exitGraceSeconds: 10,
    profiles: [profile("m", { remap: swapped })],
  };
  const active = engine({
    mappingProfileId: "m",
    desired: { identity: null, remap: true, shortcuts: false },
    applied: { identity: null, remap: true, shortcuts: false },
  });

  test("the overlay table is used while it is applied and wanted", () => {
    expect(activeOverlayRemap(active, config)).toEqual(swapped);
    expect(activeOverlayRemap({ ...active, applied: { ...active.applied, remap: false } }, config)).toBeNull();
    expect(activeOverlayRemap({ ...active, desired: { ...active.desired, remap: false } }, config)).toBeNull();
    expect(activeOverlayRemap(active, { ...config, profiles: [] })).toBeNull();
    expect(activeOverlayRemap(null, config)).toBeNull();
  });

  test("pressing L1 reports L2; the overlay table maps it back to L1", () => {
    const reported = swapped[12]; // what the dongle sends for a physical L1
    const table = activeOverlayRemap(active, config) ?? identity();
    expect(resolvePhysicalButton(reported, table)).toBe(12);
    // With the stored table it would have been taken for L2.
    expect(resolvePhysicalButton(reported, identity())).toBe(14);
  });
});
