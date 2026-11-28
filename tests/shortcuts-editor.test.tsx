import { describe, expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { ShortcutsEditor, type ShortcutsEditorProps } from "../src/editors/shortcuts/ShortcutsEditor";
import {
  actionSummary,
  allSlotsValid,
  needsKeyboardInterface,
  replaceSlot,
  slotProblem,
  starterShortcut,
  triggerSummary,
  withAction,
} from "../src/editors/shortcuts/shortcutModel";
import { buttonKey } from "../src/editors/remap/remapModel";
import type { ControllerButtonListener, ControllerInput } from "../src/editors/controllerInput";
import {
  SHORTCUT_ACTION_CONSUMER,
  SHORTCUT_COUNT,
  createDefaultShortcutSlots,
  type ShortcutSlot,
} from "../src/protocol/buttons";
import { testI18n, useDom } from "./setup/dom";

const holdF1: ShortcutSlot = { triggerA: 9, triggerB: 0xfd, action: 0, payload: [1, 6, 0], flags: 2 };

describe("shortcut model", () => {
  test("replaceSlot always yields nine independent slots", () => {
    const slots = createDefaultShortcutSlots();
    const next = replaceSlot(slots, 2, starterShortcut());
    expect(next).toHaveLength(SHORTCUT_COUNT);
    expect(next[2]).toEqual(starterShortcut());
    expect(next[0]).not.toBe(slots[0]);
    expect(slots[2].triggerA).toBe(0xff);
  });

  test("switching actions keeps a sensible payload", () => {
    const media = withAction(starterShortcut(), SHORTCUT_ACTION_CONSUMER);
    expect(media.payload).toEqual([0xe9, 0, 0]);
    expect(withAction(media, 0).payload).toEqual([0x08, 0x0a, 0]);
  });

  test("problems name what is missing", () => {
    expect(slotProblem(starterShortcut())).toBeNull();
    expect(slotProblem({ triggerA: 12, triggerB: 13, action: 0, payload: [0, 43, 0], flags: 4 })).toBe(
      "shortcuts.problem.modifierHoldModifier",
    );
    expect(slotProblem({ triggerA: 12, triggerB: 13, action: 0, payload: [4, 0, 0], flags: 4 })).toBe(
      "shortcuts.problem.modifierHoldKey",
    );
    expect(slotProblem({ ...starterShortcut(), payload: [0, 0, 0] })).toBe("shortcuts.problem.incomplete");
    expect(allSlotsValid(createDefaultShortcutSlots())).toBe(true);
  });

  test("media actions need the keyboard setting, keyboard actions also work with wake", () => {
    const slots = (action: ShortcutSlot["action"]) => [{ ...starterShortcut(), action }];
    const wakeOnly = { enableKeyboard: false, enableWake: true };
    expect(needsKeyboardInterface(slots(0), wakeOnly)).toBe(false);
    expect(needsKeyboardInterface(slots(2), wakeOnly)).toBe(true);
    expect(needsKeyboardInterface(slots(2), { enableKeyboard: true, enableWake: false })).toBe(false);
    expect(needsKeyboardInterface(slots(1), { enableKeyboard: false, enableWake: false })).toBe(false);
  });

  test("summaries", async () => {
    const i18n = await testI18n("en");
    const t = i18n.t.bind(i18n) as (key: string, values?: Record<string, unknown>) => string;
    const button = (id: number) => t(buttonKey(id));
    expect(triggerSummary(starterShortcut(), t, button)).toBe("PS");
    expect(actionSummary(starterShortcut(), t)).toBe("Win / Cmd + G");
    expect(triggerSummary(holdF1, t, button)).toBe("Cross · Hold");
  });
});

describe("ShortcutsEditor (controlled)", () => {
  useDom();

  async function mount(value: ShortcutSlot[], props: Partial<ShortcutsEditorProps> = {}, language = "en") {
    const i18n = await testI18n(language);
    const changes: ShortcutSlot[][] = [];
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    const render = (next: readonly ShortcutSlot[]) =>
      act(() =>
        root.render(
          <I18nextProvider i18n={i18n}>
            <ShortcutsEditor value={next} onChange={(slots) => changes.push(slots)} {...props} />
          </I18nextProvider>,
        ),
      );
    await render(value);
    const byText = (text: string) =>
      [...container.querySelectorAll<HTMLButtonElement>("button")].find((node) => node.textContent?.trim() === text);
    return { container, changes, render, byText, t: i18n.t.bind(i18n), unmount: () => act(() => root.unmount()) };
  }

  for (const language of ["en", "zh", "fr", "ru"]) {
    test(`${language}: hold gestures only allow keyboard output`, async () => {
      const slots = createDefaultShortcutSlots();
      slots[0] = holdF1;
      const view = await mount(slots, {}, language);
      const actions = [...view.container.querySelectorAll<HTMLButtonElement>('.segmented [role="radio"]')];
      expect(actions.map((node) => node.disabled)).toEqual([false, true, true]);
      expect(view.container.textContent).toContain(view.t("shortcuts.gestureHints.hold"));
      await view.unmount();
    });

    test(`${language}: modifier hold explains its roles and what is missing`, async () => {
      const slots = createDefaultShortcutSlots();
      slots[0] = { triggerA: 12, triggerB: 13, action: 0, payload: [0, 43, 0], flags: 4 };
      const view = await mount(slots, {}, language);
      for (const key of ["shortcuts.modifierHoldA", "shortcuts.modifierHoldB", "shortcuts.gestureHints.modifierHold"]) {
        expect(view.container.textContent).toContain(view.t(key));
      }
      expect(view.container.querySelector('[role="switch"]')!.getAttribute("aria-checked")).toBe("true");
      expect(view.container.textContent).toContain(view.t("shortcuts.problem.modifierHoldModifier"));
      await view.unmount();
    });
  }

  test("adding to an empty slot reports nine slots with the starter in place", async () => {
    const view = await mount(createDefaultShortcutSlots());
    await act(async () => view.byText("Add shortcut")!.click());
    expect(view.changes).toHaveLength(1);
    expect(view.changes[0]).toHaveLength(SHORTCUT_COUNT);
    expect(view.changes[0][0]).toEqual(starterShortcut());
    await view.unmount();
  });

  test("selecting another slot edits that slot", async () => {
    const slots = createDefaultShortcutSlots();
    slots[3] = starterShortcut();
    const view = await mount(slots);
    const slotButtons = [...view.container.querySelectorAll<HTMLButtonElement>(".slot")];
    await act(async () => slotButtons[3].click());
    await act(async () => view.byText("Ctrl")!.click());
    expect(view.changes.at(-1)![3].payload[0]).toBe(0x08 | 0x01);
    expect(view.changes.at(-1)![0]).toEqual(slots[0]);
    await view.unmount();
  });

  test("records a chord from the injected controller input", async () => {
    let listener: ControllerButtonListener | null = null;
    const input: ControllerInput = {
      subscribe(next) {
        listener = next;
        return () => {
          listener = null;
        };
      },
    };
    const slots = createDefaultShortcutSlots();
    slots[0] = starterShortcut();
    const view = await mount(slots, { input });
    await act(async () => view.byText("Record from controller")!.click());
    await act(async () => listener!([12]));
    await act(async () => listener!([12, 13]));
    expect(view.changes).toHaveLength(0);
    await act(async () => listener!([]));
    expect(view.changes).toHaveLength(1);
    expect(view.changes[0][0]).toMatchObject({ triggerA: 12, triggerB: 13, flags: 0 });
    await view.unmount();
  });

  test("disabled editors report nothing", async () => {
    const view = await mount(createDefaultShortcutSlots(), { disabled: true });
    expect(view.byText("Add shortcut")!.disabled).toBe(true);
    await view.unmount();
  });
});
