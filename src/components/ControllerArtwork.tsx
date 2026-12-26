import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import dualSenseSvg from "../assets/dualsense.svg?raw";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import { cx } from "@/ui/cx";

/** SVG element ids that draw each source button, per artwork. */
const DUALSENSE_PARTS: Readonly<Record<number, readonly string[]>> = {
  0: ["dpad-up"],
  1: ["dpad-up", "dpad-right"],
  2: ["dpad-right"],
  3: ["dpad-right", "dpad-down"],
  4: ["dpad-down"],
  5: ["dpad-down", "dpad-left"],
  6: ["dpad-left"],
  7: ["dpad-left", "dpad-up"],
  8: ["square"],
  9: ["cross"],
  10: ["circle"],
  11: ["triangle"],
  12: ["l1"],
  13: ["r1"],
  14: ["l2"],
  15: ["r2"],
  16: ["create", "create-icon"],
  17: ["options", "options-icon"],
  18: ["l3group"],
  19: ["r3group"],
  20: ["ps"],
  21: ["touchpad"],
  22: ["mute"],
};

const DUALSENSE_EDGE_PARTS: Readonly<Record<number, readonly string[]>> = {
  0: ["ActiveDPad", "DPadUp"],
  1: ["ActiveDPad", "DPadUp", "ActiveDPad2", "DPadRight"],
  2: ["ActiveDPad2", "DPadRight"],
  3: ["ActiveDPad2", "DPadRight", "ActiveDPad1", "DPadDown"],
  4: ["ActiveDPad1", "DPadDown"],
  5: ["ActiveDPad1", "DPadDown", "ActiveDPad3", "DPadLeft"],
  6: ["ActiveDPad3", "DPadLeft"],
  7: ["ActiveDPad3", "DPadLeft", "ActiveDPad", "DPadUp"],
  8: ["Active_Square", "Square"],
  9: ["Active_Cross", "Cross"],
  10: ["Active_Circle", "Circle"],
  11: ["Active_Triangle", "Triangle"],
  12: ["Active_L1"],
  13: ["Active_L2"],
  14: ["Active_LT", "LT"],
  15: ["Active_RT", "RT"],
  16: ["Active_Create", "Create"],
  17: ["Active_Option", "Option"],
  18: ["LSBorder", "Active_LS"],
  19: ["RSBorder", "Active_RS"],
  20: ["PS"],
  21: ["Touchpad"],
  22: ["Active_Mute", "Mute"],
  23: ["Active_LFn", "LFnPattern"],
  24: ["Active_RFn", "RFnPattern"],
  25: ["Active_LBack", "LBack"],
  26: ["Active_RBack", "RBack"],
};

/**
 * The Edge drawing is ~120 KB of SVG, most of the main chunk if inlined; it
 * loads on first use instead. The DualSense one is small and stays inline.
 */
let edgeSvg: string | null = null;
let edgeLoad: Promise<string> | null = null;

function loadEdgeSvg(): Promise<string> {
  edgeLoad ??= import("../assets/dualsense-edge.svg?raw").then((module) => {
    edgeSvg = module.default;
    return edgeSvg;
  });
  return edgeLoad;
}

function useArtworkSvg(model: ControllerModel): string | null {
  const [edge, setEdge] = useState(edgeSvg);
  useEffect(() => {
    if (model !== "dualsense-edge" || edge !== null) return;
    let active = true;
    void loadEdgeSvg().then((svg) => active && setEdge(svg));
    return () => {
      active = false;
    };
  }, [model, edge]);
  return model === "dualsense-edge" ? edge : dualSenseSvg;
}

/** Width / height of each artwork's viewBox. */
export const ARTWORK_ASPECT: Record<ControllerModel, string> = {
  dualsense: "1117 / 892",
  "dualsense-edge": "1313 / 1037",
};

export interface ControllerArtworkProps {
  model: ControllerModel;
  /** Source ids drawn as selected (accent). */
  selected?: readonly number[];
  /** Source ids drawn as hovered. */
  highlighted?: readonly number[];
  /** Source ids drawn as the mapping target (success colour). */
  target?: readonly number[];
  className?: string;
}

/**
 * Line drawing of the controller, adapted from daidr/dualsense-tester (MIT).
 * Purely decorative for assistive technology; the interactive layer sits on top.
 */
export function ControllerArtwork({ model, selected = [], highlighted = [], target = [], className }: ControllerArtworkProps) {
  const source = useArtworkSvg(model);
  const container = useRef<HTMLDivElement>(null);
  const markup = useMemo(() => ({ __html: source ?? "" }), [source]);

  // Keep the SVG nodes mounted. Pointer movement should only change classes
  // on the affected parts, especially for the much larger Edge artwork.
  useLayoutEffect(() => {
    const root = container.current;
    if (!source || !root) return;
    const parts = model === "dualsense-edge" ? DUALSENSE_EDGE_PARTS : DUALSENSE_PARTS;
    const marked = new Set<Element>();
    const mark = (sources: readonly number[], state: string) => {
      for (const button of sources) {
        for (const id of parts[button] ?? []) {
          const element = root.querySelector(`#${id}`);
          if (!element) continue;
          element.classList.add("part-active", state);
          marked.add(element);
        }
      }
    };
    mark(highlighted, "part-highlighted");
    mark(selected, "part-selected");
    mark(target, "part-target");

    return () => {
      for (const element of marked) {
        element.classList.remove("part-active", "part-highlighted", "part-selected", "part-target");
      }
    };
  }, [highlighted, model, selected, source, target]);

  return (
    <div
      ref={container}
      className={cx("artwork", model === "dualsense-edge" && "artwork-edge", className)}
      style={{ aspectRatio: ARTWORK_ASPECT[model] }}
      aria-hidden="true"
      // A bundled, immutable SVG asset, not user content.
      dangerouslySetInnerHTML={markup}
    />
  );
}
