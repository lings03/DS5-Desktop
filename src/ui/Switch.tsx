import { cx } from "./cx";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  id?: string;
  "aria-label"?: string;
  "aria-labelledby"?: string;
  "aria-describedby"?: string;
  /** Shows "On"/"Off" next to the track, like Windows Settings. */
  stateLabel?: { on: string; off: string };
}

export function Switch({ checked, onChange, disabled = false, stateLabel, ...aria }: SwitchProps) {
  return (
    <span className={cx("switch-wrap", disabled && "is-disabled")}>
      {stateLabel ? (
        <span className="switch-state" aria-hidden="true">
          {checked ? stateLabel.on : stateLabel.off}
        </span>
      ) : null}
      <button
        type="button"
        role="switch"
        className="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        {...aria}
      >
        <span className="switch-thumb" />
      </button>
    </span>
  );
}
