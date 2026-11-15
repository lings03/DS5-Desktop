import { useEffect } from "react";
import { isDesktopRuntime } from "./runtime";

const BLOCKED_SHORTCUTS = new Set(["+", "=", "-", "_", "0", "r", "p", "f", "g", "u", "j"]);

/**
 * Makes the desktop window behave like an app rather than a web page: no
 * zooming, no browser context menu, no page reload (it would drop unsaved
 * edits), no dragging images out. The browser build keeps browser behaviour.
 */
export function useAppBehaviour() {
  useEffect(() => {
    if (!isDesktopRuntime()) {
      return;
    }
    const production = !import.meta.env.DEV;

    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey) {
        event.preventDefault();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && BLOCKED_SHORTCUTS.has(key)) {
        // Keep the dev tools' reload during development.
        if (production || key !== "r") {
          event.preventDefault();
        }
      }
      if (production && (key === "f5" || key === "browserrefresh")) {
        event.preventDefault();
      }
    };
    const onContextMenu = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      const editable = target?.closest("input, textarea, [contenteditable='true'], .selectable");
      if (production && !editable) {
        event.preventDefault();
      }
    };
    const onDragStart = (event: DragEvent) => event.preventDefault();
    const onGesture = (event: Event) => event.preventDefault();

    window.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("contextmenu", onContextMenu);
    window.addEventListener("dragstart", onDragStart);
    window.addEventListener("gesturestart", onGesture);
    return () => {
      window.removeEventListener("wheel", onWheel);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("contextmenu", onContextMenu);
      window.removeEventListener("dragstart", onDragStart);
      window.removeEventListener("gesturestart", onGesture);
    };
  }, []);
}
