import { describe, expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { RemapEditor, type RemapEditorProps } from "../src/editors/remap/RemapEditor";
import {
  changedMappings,
  identityRemap,
  resetMapping,
  setMapping,
  sourceCount,
  targetGroups,
} from "../src/editors/remap/remapModel";
import type { ControllerButtonListener, ControllerInput } from "../src/editors/controllerInput";
import { BUTTON_DISABLE_ID, decodeButtonRemap, encodeButtonRemap } from "../src/protocol/buttons";
import { resolvePhysicalButton } from "../src/protocol/controllerState";
import { testI18n, useDom } from "./setup/dom";

describe("remap model", () => {
  test("0xFA markers separate 28, 37 and 55 byte tables from zero padding", () => {
    const table = identityRemap(55);
    table[28] = 12;
    table[35] = 7;
    table[44] = 10;
    table[52] = 75;
    table[53] = 0x80;
    const report = new Uint8Array(64);
    report[0] = 0xfa;
    report.set(encodeButtonRemap(table), 1);
    expect(decodeButtonRemap(report)).toEqual(table);
    expect(decodeButtonRemap(report.fill(0, 38))).toEqual(table.slice(0, 37));
    expect(decodeButtonRemap(report.fill(0, 29))).toEqual(identityRemap());
    expect(changedMappings(table).map((mapping) => mapping.source)).toEqual([28, 35, 44]);
    expect(setMapping(table, 12, 13).slice(28)).toEqual(table.slice(28));
    expect(resetMapping(table, 44).slice(52)).toEqual([95, 0, 0xa2]);
    table[12] = 13;
    expect(resolvePhysicalButton(12, table)).toBe(12); // a zone is not a physical button
    table[13] = 12;
    expect(resolvePhysicalButton(12, table)).toBe(13);
    table[45] = 9;
    expect(() => encodeButtonRemap(table)).toThrow();
  });

  test("setMapping copies and validates", () => {
    const table = identityRemap();
    const next = setMapping(table, 12, 13);
    expect(next[12]).toBe(13);
    expect(table[12]).toBe(12);
    expect(setMapping(table, 99, 1)).toEqual(table);
    expect(setMapping(table, 1, 99)).toEqual(table);
    expect(resetMapping(next, 12)).toEqual(table);
  });

  test("changed mappings and model-specific sources", () => {
    const table = setMapping(setMapping(identityRemap(), 25, 9), 8, BUTTON_DISABLE_ID);
    expect(changedMappings(table)).toEqual([
      { source: 8, target: BUTTON_DISABLE_ID },
      { source: 25, target: 9 },
    ]);
    expect(sourceCount("dualsense")).toBe(23);
    expect(sourceCount("dualsense-edge")).toBe(27);
    expect(targetGroups("dualsense").flatMap((group) => group.targets)).not.toContain(25);
    expect(targetGroups("dualsense-edge").flatMap((group) => group.targets)).toContain(25);
  });
});

describe("RemapEditor (controlled)", () => {
  useDom();

  async function mount(props: Partial<RemapEditorProps> = {}) {
    const i18n = await testI18n("en");
    const changes: number[][] = [];
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    const render = (value: readonly number[]) =>
      act(() =>
        root.render(
          <I18nextProvider i18n={i18n}>
            <RemapEditor
              value={value}
              onChange={(next) => changes.push(next)}
              model="dualsense"
              {...props}
            />
          </I18nextProvider>,
        ),
      );
    await render(props.value ?? identityRemap());
    const button = (name: string) =>
      [...container.querySelectorAll<HTMLButtonElement>("button")].find((node) => node.getAttribute("aria-label") === name);
    return { container, changes, render, button, unmount: () => act(() => root.unmount()) };
  }

  test("selecting a button and a target reports a new table, without changing anything itself", async () => {
    const view = await mount();
    const drawing = view.container.querySelector(".artwork svg");
    expect(drawing).not.toBeNull();
    await act(async () => view.button("L1")!.click());
    expect(view.container.querySelector(".artwork svg")).toBe(drawing);
    expect(drawing!.querySelector("#l1")!.classList.contains("part-selected")).toBe(true);
    expect(view.container.querySelector("#remap-inspector-title")!.textContent).toBe("L1");

    const r1 = [...view.container.querySelectorAll<HTMLButtonElement>(".target")].find((node) => node.textContent === "R1")!;
    await act(async () => r1.click());

    expect(view.changes).toHaveLength(1);
    expect(view.changes[0][12]).toBe(13);
    // Controlled: nothing changes until the parent passes the new value.
    expect(view.container.querySelector('.target[aria-checked="true"]')!.textContent).toBe("L1");
    await view.render(view.changes[0]);
    expect(drawing!.querySelector("#r1")!.classList.contains("part-target")).toBe(true);
    await act(async () => view.button("R1")!.click());
    expect(drawing!.querySelector("#l1")!.classList.contains("part-selected")).toBe(false);
    expect(drawing!.querySelector("#r1")!.classList.contains("part-target")).toBe(false);
    await act(async () => view.button("L1")!.click());
    expect(view.container.querySelector('.target[aria-checked="true"]')!.textContent).toBe("R1");
    expect(view.container.textContent).toContain("Sends R1");
    await view.unmount();
  });

  test("lists changed buttons and resets them", async () => {
    const view = await mount({ value: setMapping(identityRemap(), 9, 8) });
    expect(view.container.querySelector(".mapping")!.textContent).toContain("Cross");
    await act(async () => view.button("Reset Cross")!.click());
    expect(view.changes.at(-1)).toEqual(identityRemap());
    await view.unmount();
  });

  test("disabled shows the table but reports no edits", async () => {
    const view = await mount({ disabled: true, value: setMapping(identityRemap(), 9, 8) });
    const targets = [...view.container.querySelectorAll<HTMLButtonElement>(".target")];
    expect(targets.every((node) => node.disabled)).toBe(true);
    await view.unmount();
  });

  test("press-to-select uses the injected controller input and switches to the Edge for paddles", async () => {
    let listener: ControllerButtonListener | null = null;
    let captures = 0;
    const input: ControllerInput = {
      subscribe(next) {
        listener = next;
        return () => {
          listener = null;
        };
      },
      beginCapture() {
        captures += 1;
      },
    };
    const models: string[] = [];
    const view = await mount({ input, onModelChange: (model) => models.push(model) });

    const capture = [...view.container.querySelectorAll<HTMLButtonElement>("button")].find(
      (node) => node.textContent === "Press on controller",
    )!;
    await act(async () => capture.click());
    expect(captures).toBe(1);
    expect(listener).not.toBeNull();

    // Stick directions exist for shortcuts only; a remap capture ignores them.
    await act(async () => listener!([28]));
    expect(listener).not.toBeNull();

    await act(async () => listener!([25]));
    expect(models).toEqual(["dualsense-edge"]);
    expect(listener).toBeNull();
    expect(view.changes).toHaveLength(0);
    await view.unmount();
  });

  test("hides capture when there is no controller input", async () => {
    const view = await mount({ input: null });
    expect(view.container.textContent).not.toContain("Press on controller");
    await view.unmount();
  });
});
