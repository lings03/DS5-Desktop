import { useEffect, useId, useState, type CSSProperties } from "react";
import { cx } from "./cx";

export interface RangeFieldProps {
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (value: number) => void;
  disabled?: boolean;
  /** Decimals shown in the number box. */
  fractionDigits?: number;
  /** Read-only suffix inside the number box, e.g. "min". */
  unit?: string;
  /** Text shown under the slider for special values (e.g. 0 → "Auto"). */
  describeValue?: (value: number) => string | null;
  "aria-labelledby"?: string;
  "aria-describedby"?: string;
}

/** Slider plus an exact number box; both edit the same value. */
export function RangeField({
  value,
  min,
  max,
  step,
  onChange,
  disabled = false,
  fractionDigits = 0,
  unit,
  describeValue,
  ...aria
}: RangeFieldProps) {
  const format = (next: number) => next.toFixed(fractionDigits);
  const [text, setText] = useState(format(value));
  const [editing, setEditing] = useState(false);
  const unitId = useId();

  useEffect(() => {
    if (!editing) {
      setText(value.toFixed(fractionDigits));
    }
  }, [value, editing, fractionDigits]);

  const commit = () => {
    setEditing(false);
    const parsed = Number(text.replace(",", "."));
    if (!Number.isFinite(parsed)) {
      setText(format(value));
      return;
    }
    const snapped = Math.round((Math.min(max, Math.max(min, parsed)) - min) / step) * step + min;
    const rounded = Number(snapped.toFixed(Math.max(fractionDigits, 2)));
    setText(format(rounded));
    if (Math.abs(rounded - value) > 1e-9) {
      onChange(rounded);
    }
  };

  const percent = max > min ? ((value - min) / (max - min)) * 100 : 0;
  const note = describeValue?.(value) ?? null;

  return (
    <div className={cx("range-field", disabled && "is-disabled")}>
      <div className="range-field-row">
        <input
          type="range"
          className="slider"
          min={min}
          max={max}
          step={step}
          value={value}
          disabled={disabled}
          style={{ "--fill": `${percent}%` } as CSSProperties}
          onChange={(event) => onChange(Number(event.target.value))}
          aria-valuetext={unit || note ? [format(value), unit, note].filter(Boolean).join(" ") : undefined}
          {...aria}
        />
        <label className="number-box">
          <input
            type="text"
            inputMode="decimal"
            className="number-input tabular"
            value={text}
            disabled={disabled}
            onFocus={() => setEditing(true)}
            onChange={(event) => setText(event.target.value)}
            onBlur={commit}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                commit();
              } else if (event.key === "Escape") {
                setEditing(false);
                setText(format(value));
              } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
                event.preventDefault();
                const next = Math.min(max, Math.max(min, value + (event.key === "ArrowUp" ? step : -step)));
                setText(format(next));
                onChange(Number(next.toFixed(Math.max(fractionDigits, 2))));
              }
            }}
            {...aria}
            aria-describedby={[unit && unitId, aria["aria-describedby"]].filter(Boolean).join(" ") || undefined}
          />
          {unit ? <span className="number-unit" id={unitId}>{unit}</span> : null}
        </label>
      </div>
      {note ? <span className="range-note">{note}</span> : null}
    </div>
  );
}
