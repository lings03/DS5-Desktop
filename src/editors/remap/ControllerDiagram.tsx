import { useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { ControllerArtwork, ARTWORK_ASPECT } from "@/components/ControllerArtwork";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import { cx } from "@/ui/cx";
import { hotspotsFor } from "./hotspots";
import { buttonKey } from "./remapModel";

export interface ControllerDiagramProps {
  model: ControllerModel;
  selected: number;
  onSelect: (source: number) => void;
  /** Sources marked with a dot (changed mapping). */
  modified: ReadonlySet<number>;
  /** Drawn in the target colour (what the selected button sends). */
  target: number | null;
  /** Briefly drawn while a press is captured. */
  pressed?: readonly number[];
  label: string;
}

/**
 * The controller drawing with one invisible button per control. Arrow keys
 * walk the controls in id order; only the selected one is in the tab order.
 */
export function ControllerDiagram({ model, selected, onSelect, modified, target, pressed = [], label }: ControllerDiagramProps) {
  const { t } = useTranslation();
  const [hovered, setHovered] = useState<number | null>(null);
  const refs = useRef(new Map<number, HTMLButtonElement>());
  const hotspots = hotspotsFor(model);
  const order = hotspots.map((spot) => spot.source);

  const onKeyDown = (event: KeyboardEvent, source: number) => {
    const forward = event.key === "ArrowRight" || event.key === "ArrowDown";
    const backward = event.key === "ArrowLeft" || event.key === "ArrowUp";
    if (!forward && !backward) {
      return;
    }
    event.preventDefault();
    const index = order.indexOf(source);
    const next = order[(index + (forward ? 1 : -1) + order.length) % order.length];
    onSelect(next);
    refs.current.get(next)?.focus();
  };

  return (
    <div
      className={cx("diagram", model === "dualsense-edge" && "diagram-edge")}
      style={{ aspectRatio: ARTWORK_ASPECT[model] }}
      role="group"
      aria-label={label}
    >
      <ControllerArtwork
        model={model}
        selected={[selected]}
        highlighted={[...(hovered === null ? [] : [hovered]), ...pressed]}
        target={target === null || target === selected ? [] : [target]}
      />
      {hotspots.map(({ source, x, y, shape, direction, span, arm }) => {
        const name = t(buttonKey(source));
        return (
          <button
            key={source}
            ref={(node) => {
              if (node) {
                refs.current.set(source, node);
              } else {
                refs.current.delete(source);
              }
            }}
            type="button"
            className={cx(
              "hotspot",
              `hotspot-${shape}`,
              direction && `dpad-${direction}`,
              modified.has(source) && "is-modified",
              selected === source && "is-selected",
            )}
            style={
              {
                left: `${x}%`,
                top: `${y}%`,
                ...(span === undefined ? null : { "--dpad-span": `${span}%`, "--dpad-arm": `${arm}%` }),
              } as CSSProperties
            }
            aria-label={name}
            aria-pressed={selected === source}
            tabIndex={selected === source ? 0 : -1}
            title={name}
            onClick={() => onSelect(source)}
            onKeyDown={(event) => onKeyDown(event, source)}
            onPointerEnter={() => setHovered(source)}
            onPointerLeave={() => setHovered((current) => (current === source ? null : current))}
          >
            {shape === "dpad" || (shape === "touchpad" && model === "dualsense-edge") ? (
              <span className="hotspot-hit" aria-hidden="true" />
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
