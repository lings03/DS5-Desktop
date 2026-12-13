import { useId } from "react";
import { useTranslation } from "react-i18next";
import {
  BUTTON_DISABLE_ID,
  BUTTON_REMAP_COUNT,
  STICK_HOLD_MASK,
  STICK_THRESHOLD_OFFSET,
  TOUCHPAD_REMAP_SIZE,
} from "@/protocol/buttons";
import { RangeField } from "@/ui/RangeField";
import { Segmented } from "@/ui/Segmented";
import { cx } from "@/ui/cx";
import { buttonKey, isTouchSource } from "./remapModel";

interface Props {
  table: readonly number[];
  selected: number;
  select: (source: number) => void;
  onChange: (next: number[]) => void;
  disabled: boolean;
}

// The wire order runs down the left column, then down the right one.
const zoneKeys = ["topLeft", "bottomLeft", "topRight", "bottomRight"];
export const zoneKey = (zone: number) => `remap.${zoneKeys[zone]}`;

export function ExtendedSources({ table, selected, select, onChange, disabled }: Props) {
  const { t } = useTranslation();
  const thresholdLabel = useId();
  const tile = (source: number, name: string) => {
    const target = table[source];
    return (
      <button
        type="button"
        key={source}
        className={cx("source-tile", target !== BUTTON_DISABLE_ID && "is-mapped")}
        onClick={() => select(source)}
        aria-pressed={selected === source}
      >
        <span>{name}</span>
        <strong>{target === BUTTON_DISABLE_ID ? "—" : t(buttonKey(target))}</strong>
      </button>
    );
  };

  if (isTouchSource(selected)) {
    const slot = selected - BUTTON_REMAP_COUNT;
    const event = slot < 4 ? 0 : 1;
    return (
      <div className="extended-sources">
        <Segmented<number>
          size="sm"
          value={event}
          aria-label={t("remap.zones")}
          onChange={(mode) => select(BUTTON_REMAP_COUNT + mode * 4 + slot % 4)}
          options={[{ value: 0, label: t("remap.touch") }, { value: 1, label: t("remap.click") }]}
        />
        <p className="remap-hint">{t(event ? "remap.clickHint" : "remap.touchHint")}</p>
        <div className="source-zones">
          {[0, 2, 1, 3].map((zone) => tile(BUTTON_REMAP_COUNT + event * 4 + zone, t(zoneKey(zone))))}
        </div>
        <p className="remap-hint">{t("remap.mouseHint")}</p>
      </div>
    );
  }

  const direction = selected - TOUCHPAD_REMAP_SIZE;
  const left = direction < 4;
  const bit = 1 << direction;
  const inactive = disabled || table[selected] === BUTTON_DISABLE_ID;
  const update = (offset: number, value: number) => {
    const next = [...table];
    next[offset] = value;
    onChange(next);
  };
  return (
    <div className="extended-sources">
      <Segmented<number>
        size="sm"
        value={left ? 0 : 1}
        aria-label={t("remap.sticks")}
        onChange={(stick) => select(TOUCHPAD_REMAP_SIZE + stick * 4 + direction % 4)}
        options={[{ value: 0, label: t("remap.leftStick") }, { value: 1, label: t("remap.rightStick") }]}
      />
      <p className="remap-hint">{t("remap.stickHint")}</p>
      <div className="source-directions">
        {["↑", "↓", "←", "→"].map((arrow, index) =>
          tile(TOUCHPAD_REMAP_SIZE + (left ? 0 : 4) + index, arrow),
        )}
      </div>
      <div className="source-controls">
        <span id={thresholdLabel}>{t("remap.threshold")}</span>
        <RangeField
          key={selected}
          value={table[STICK_THRESHOLD_OFFSET + direction]}
          min={10}
          max={100}
          step={1}
          unit="%"
          disabled={inactive}
          aria-labelledby={thresholdLabel}
          onChange={(value) => update(STICK_THRESHOLD_OFFSET + direction, value)}
        />
        <Segmented<number>
          block
          disabled={inactive}
          aria-label={t("remap.outputMode")}
          value={table[STICK_HOLD_MASK] & bit ? 1 : 0}
          onChange={(hold) => update(STICK_HOLD_MASK, hold ? table[STICK_HOLD_MASK] | bit : table[STICK_HOLD_MASK] & ~bit)}
          options={[{ value: 0, label: t("remap.pulse") }, { value: 1, label: t("remap.hold") }]}
        />
      </div>
    </div>
  );
}
