import type { SelectHTMLAttributes } from "react";
import { ChevronDown } from "lucide-react";
import { cx } from "./cx";

export interface SelectOption<T> {
  value: T;
  label: string;
  /** Options sharing a group are rendered in one <optgroup>. */
  group?: string;
  disabled?: boolean;
}

export interface SelectProps<T> extends Omit<SelectHTMLAttributes<HTMLSelectElement>, "value" | "onChange"> {
  value: T;
  options: readonly SelectOption<T>[];
  onChange: (value: T) => void;
  /** Stretch to the container width. */
  block?: boolean;
}

/**
 * A native select (keyboard, screen readers and the Windows dropdown come for
 * free) in the app's control style. Values round-trip through their string form.
 */
export function Select<T extends string | number>({
  value,
  options,
  onChange,
  block = false,
  className,
  ...rest
}: SelectProps<T>) {
  const groups: Array<{ label: string | undefined; options: SelectOption<T>[] }> = [];
  for (const option of options) {
    const last = groups[groups.length - 1];
    if (last && last.label === option.group) {
      last.options.push(option);
    } else {
      groups.push({ label: option.group, options: [option] });
    }
  }
  const render = (option: SelectOption<T>) => (
    <option key={String(option.value)} value={String(option.value)} disabled={option.disabled}>
      {option.label}
    </option>
  );

  return (
    <span className={cx("select", block && "select-block", className)}>
      <select
        value={String(value)}
        onChange={(event) => {
          const match = options.find((option) => String(option.value) === event.target.value);
          if (match) {
            onChange(match.value);
          }
        }}
        {...rest}
      >
        {groups.map((group, index) =>
          group.label ? (
            <optgroup key={`${group.label}-${index}`} label={group.label}>
              {group.options.map(render)}
            </optgroup>
          ) : (
            group.options.map(render)
          ),
        )}
      </select>
      <ChevronDown className="select-chevron" size={14} aria-hidden="true" />
    </span>
  );
}
