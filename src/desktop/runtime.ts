/**
 * True when the page runs inside the Tauri desktop shell. Decided at run time
 * so the browser build and the desktop build are the same bundle.
 */
export function isDesktopRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** The desktop shell loads the flyout notification window as `index.html?flyout`. */
export function isFlyoutWindow(): boolean {
  return isDesktopRuntime() && new URLSearchParams(window.location.search).has("flyout");
}
