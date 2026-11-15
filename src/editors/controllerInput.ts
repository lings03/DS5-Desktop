/** Receives the physical controls held down, as source ids matching BUTTON_NAMES. */
export type ControllerButtonListener = (pressed: readonly number[]) => void;

/**
 * Live controller buttons, for "press it on the controller" capture. The
 * editors only know this interface; whoever renders them decides where the
 * presses come from (the connected dongle, or nothing at all).
 */
export interface ControllerInput {
  /** Starts listening; the returned function stops. Presses are physical buttons. */
  subscribe(listener: ControllerButtonListener): () => void;
  /**
   * Called when a capture starts. The dongle pauses shortcut output for its
   * fixed learning window so the captured press does not fire an action.
   */
  beginCapture?(): void | Promise<void>;
}

/** Must match the firmware's SHORTCUT_LEARNING_WINDOW_MS. */
export const CAPTURE_WINDOW_MS = 5_000;
