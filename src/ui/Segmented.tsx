import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { cx } from "./cx";

export interface SegmentedOption<T> {
  value: T;
  label: ReactNode;
  disabled?: boolean;
  title?: string;
}

export interface SegmentedProps<T> {
  value: T;
  options: readonly SegmentedOption<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
  size?: "md" | "sm";
  /** Stretch the segments across the available width. */
  block?: boolean;
  className?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
  "aria-describedby"?: string;
}

/** A radio group drawn as a segmented control, with arrow-key navigation. */
export function Segmented<T extends string | number>({
  value,
  options,
  onChange,
  disabled = false,
  size = "md",
  block = false,
  className,
  ...aria
}: SegmentedProps<T>) {
  const refs = useRef<Array<HTMLButtonElement | null>>([]);
  const enabled = options.map((option) => !disabled && !option.disabled);
  const selectedIndex = options.findIndex((option) => option.value === value);
  const focusIndex = selectedIndex >= 0 && enabled[selectedIndex] ? selectedIndex : enabled.indexOf(true);

  const move = (event: KeyboardEvent, from: number) => {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      const order = enabled.map((on, index) => (on ? index : -1)).filter((index) => index >= 0);
      const target = event.key === "Home" ? order[0] : order[order.length - 1];
      if (target !== undefined) {
        refs.current[target]?.focus();
        onChange(options[target].value);
      }
      return;
    }
    if (!step) {
      return;
    }
    event.preventDefault();
    for (let offset = 1; offset <= options.length; offset += 1) {
      const next = (from + step * offset + options.length) % options.length;
      if (enabled[next]) {
        refs.current[next]?.focus();
        onChange(options[next].value);
        return;
      }
    }
  };

  return (
    <div
      role="radiogroup"
      className={cx("segmented", size === "sm" && "segmented-sm", block && "segmented-block", className)}
      aria-disabled={disabled || undefined}
      {...aria}
    >
      {options.map((option, index) => {
        const checked = option.value === value;
        return (
          <button
            key={String(option.value)}
            ref={(node) => {
              refs.current[index] = node;
            }}
            type="button"
            role="radio"
            aria-checked={checked}
            className="segmented-item"
            title={option.title}
            disabled={!enabled[index]}
            tabIndex={index === focusIndex ? 0 : -1}
            onClick={() => onChange(option.value)}
            onKeyDown={(event) => move(event, index)}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
