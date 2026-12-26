import { describe, expect, test } from "bun:test";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { WindowControls, type MainWindow } from "../src/desktop/WindowControls";
import { testI18n, useDom } from "./setup/dom";

describe("Desktop window controls", () => {
  useDom();

  test("uses normal close and follows maximize changes from outside the buttons", async () => {
    const i18n = await testI18n("en");
    const calls: string[] = [];
    let maximized = false;
    const main: MainWindow = {
      minimize: async () => { calls.push("minimize"); },
      toggleMaximize: async () => { calls.push("toggle"); },
      isMaximized: async () => maximized,
      close: async () => { calls.push("close"); },
    };
    const host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    await act(async () => root.render(<I18nextProvider i18n={i18n}><WindowControls main={main} /></I18nextProvider>));
    const [minimize, toggle, close] = host.querySelectorAll("button");
    expect(toggle.title).toBe("Maximize");
    expect(toggle.parentElement?.hasAttribute("data-tauri-drag-region")).toBe(true);
    expect(toggle.hasAttribute("data-tauri-drag-region")).toBe(false);
    maximized = true;
    await act(async () => { window.dispatchEvent(new Event("resize")); });
    expect(toggle.title).toBe("Restore");
    minimize.click();
    toggle.click();
    close.click();
    expect(calls).toEqual(["minimize", "toggle", "close"]);
    await act(async () => root.unmount());
    host.remove();
  });
});
