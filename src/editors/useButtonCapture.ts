import { useCallback, useEffect, useRef, useState } from "react";
import { canChordTriggers, isStickTrigger } from "@/protocol/buttons";
import { CAPTURE_WINDOW_MS, type ControllerInput } from "./controllerInput";

export interface ButtonCaptureOptions {
  /** 1 for a single button, 2 for a chord. */
  maxButtons: 1 | 2;
  /** "press": done on the first press. "release": done once every captured button is up again. */
  completeOn: "press" | "release";
  /** Stick directions count as buttons. Shortcut triggers only: the remap table has no such ids. */
  sticks?: boolean;
  onComplete: (buttons: number[]) => void;
  /** The capture window ran out; `captured` may be empty or partial. */
  onTimeout?: (captured: number[]) => void;
}

export interface ButtonCapture {
  /** A controller is there to capture from. */
  available: boolean;
  listening: boolean;
  /** Buttons seen so far in this capture. */
  captured: readonly number[];
  start: () => void;
  cancel: () => void;
}

/**
 * The firmware rejects a repeated button, a chord of two d-pad directions and
 * one of opposite stick directions, so none of them can ever enter a capture.
 */
export function canExtendCapture(captured: readonly number[], button: number, maxButtons: number): boolean {
  return (
    captured.length < maxButtons &&
    !captured.includes(button) &&
    (captured.length === 0 || canChordTriggers(captured[0], button))
  );
}

/**
 * "Press it on the controller": listens to `input` for one capture. The
 * window matches the firmware's shortcut learning window, so a capture never
 * outlives the pause of shortcut output it asked for. Esc cancels.
 */
export function useButtonCapture(input: ControllerInput | null | undefined, options: ButtonCaptureOptions): ButtonCapture {
  const [listening, setListening] = useState(false);
  const [captured, setCaptured] = useState<number[]>([]);
  const capturedRef = useRef<number[]>([]);
  const optionsRef = useRef(options);

  useEffect(() => {
    optionsRef.current = options;
  });

  const stop = useCallback(() => {
    setListening(false);
    capturedRef.current = [];
    setCaptured([]);
  }, []);

  useEffect(() => {
    if (!input) {
      stop();
    }
  }, [input, stop]);

  useEffect(() => {
    if (!listening || !input) {
      return;
    }

    const finish = (buttons: number[]) => {
      stop();
      optionsRef.current.onComplete(buttons);
    };

    const unsubscribe = input.subscribe((reported) => {
      const current = capturedRef.current;
      const { maxButtons, completeOn, sticks } = optionsRef.current;
      const pressed = sticks ? reported : reported.filter((button) => !isStickTrigger(button));
      const added = pressed.filter((button) => canExtendCapture(current, button, maxButtons));
      if (added.length > 0) {
        current.push(...added.slice(0, maxButtons - current.length));
        setCaptured([...current]);
        if (completeOn === "press") {
          finish([...current]);
          return;
        }
      }
      // A chord is complete once everything is released, so holding a second
      // button still extends it.
      if (completeOn === "release" && current.length > 0 && pressed.length === 0) {
        finish([...current]);
      }
    });

    const timer = window.setTimeout(() => {
      const partial = [...capturedRef.current];
      stop();
      optionsRef.current.onTimeout?.(partial);
    }, CAPTURE_WINDOW_MS);

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        stop();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      unsubscribe();
      window.clearTimeout(timer);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [input, listening, stop]);

  const start = useCallback(() => {
    if (!input) {
      return;
    }
    capturedRef.current = [];
    setCaptured([]);
    setListening(true);
    // Each capture opens a fresh firmware window.
    void input.beginCapture?.();
  }, [input]);

  return { available: Boolean(input), listening, captured, start, cancel: stop };
}
