import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowRight, Gamepad2, RotateCcw, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import { BUTTON_DISABLE_ID } from "@/protocol/buttons";
import { Button } from "@/ui/Button";
import { Segmented } from "@/ui/Segmented";
import { cx } from "@/ui/cx";
import type { ControllerInput } from "../controllerInput";
import { useButtonCapture } from "../useButtonCapture";
import { ControllerDiagram } from "./ControllerDiagram";
import {
  buttonKey,
  changedMappings,
  identityRemap,
  isEdgeOnly,
  resetMapping,
  setMapping,
  sourceCount,
  targetGroups,
} from "./remapModel";

/** D-pad targets are drawn as arrows; the full name stays in the label and tooltip. */
const DPAD_ARROWS: Readonly<Record<number, string>> = { 0: "↑", 1: "↗", 2: "→", 3: "↘", 4: "↓", 5: "↙", 6: "←", 7: "↖" };

/** Grid cell (row, column) of each d-pad target, laid out like the pad itself. */
const COMPASS: Readonly<Record<number, readonly [number, number]>> = {
  0: [1, 2], 1: [1, 3], 2: [2, 3], 3: [3, 3], 4: [3, 2], 5: [3, 1], 6: [2, 1], 7: [1, 1],
};

export interface RemapEditorProps {
  /** The remap table (28 entries): `value[source]` is the button that source sends. */
  value: readonly number[];
  /** Called with a new table on every edit; the editor never writes anywhere itself. */
  onChange: (next: number[]) => void;
  /** Which controller to draw. Sources 23-26 only exist on the DualSense Edge. */
  model: ControllerModel;
  /** When given, the editor shows a DualSense / DualSense Edge switch. */
  onModelChange?: (model: ControllerModel) => void;
  /** Live controller input for "press a button to select it"; null or omitted hides it. */
  input?: ControllerInput | null;
  /** Read-only: everything is shown, nothing can be changed. */
  disabled?: boolean;
}

/**
 * Pure, controlled button-remap editor. It knows nothing about the dongle:
 * the global Buttons page binds it to the stored table, a game profile can
 * bind it to its own.
 */
export function RemapEditor({ value, onChange, model, onModelChange, input = null, disabled = false }: RemapEditorProps) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState(9);
  const visibleSources = sourceCount(model);
  const changes = useMemo(() => changedMappings(value), [value]);
  const modified = useMemo(() => new Set(changes.map((change) => change.source)), [changes]);
  const target = value[selected] ?? selected;
  const groups = useMemo(() => targetGroups(model), [model]);
  const label = (button: number) => t(buttonKey(button));

  const capture = useButtonCapture(disabled ? null : input, {
    maxButtons: 1,
    completeOn: "press",
    onComplete: ([button]) => {
      if (button === undefined) {
        return;
      }
      if (isEdgeOnly(button) && model !== "dualsense-edge") {
        onModelChange?.("dualsense-edge");
      }
      setSelected(button);
    },
  });

  useEffect(() => {
    if (selected >= visibleSources) {
      setSelected(9);
    }
  }, [selected, visibleSources]);

  const choose = (next: number) => {
    if (!disabled && next !== target) {
      onChange(setMapping(value, selected, next));
    }
  };

  const selectFromList = (source: number) => {
    if (isEdgeOnly(source) && model !== "dualsense-edge") {
      onModelChange?.("dualsense-edge");
    }
    setSelected(source);
  };

  return (
    <div className={cx("remap-editor", disabled && "is-disabled")}>
      <div className="remap-stage card">
        <div className="remap-toolbar">
          {onModelChange ? (
            <Segmented<ControllerModel>
              size="sm"
              value={model}
              onChange={onModelChange}
              aria-label={t("remap.model")}
              options={[
                { value: "dualsense", label: t("device.modelDualSense") },
                { value: "dualsense-edge", label: t("device.modelDualSenseEdge") },
              ]}
            />
          ) : (
            <span className="remap-model-name">{t(model === "dualsense-edge" ? "device.modelDualSenseEdge" : "device.modelDualSense")}</span>
          )}
          {capture.available ? (
            <Button
              size="sm"
              variant={capture.listening ? "primary" : "secondary"}
              icon={Gamepad2}
              aria-pressed={capture.listening}
              onClick={capture.listening ? capture.cancel : capture.start}
            >
              {t(capture.listening ? "remap.captureCancel" : "remap.capture")}
            </Button>
          ) : null}
        </div>
        <p className="remap-hint" role="status">
          {capture.listening ? t("remap.captureHint") : t("remap.selectHint")}
        </p>
        <ControllerDiagram
          model={model}
          selected={selected}
          onSelect={setSelected}
          modified={modified}
          target={target === BUTTON_DISABLE_ID ? null : target}
          pressed={capture.captured}
          label={t("remap.diagramLabel")}
        />
      </div>

      <section className="remap-inspector card" aria-labelledby="remap-inspector-title">
        <div className="remap-inspector-head">
          <p className="eyebrow">{t("remap.selected")}</p>
          <h2 id="remap-inspector-title">{label(selected)}</h2>
          <p className={cx("remap-sends", target !== selected && "is-changed")}>
            {target === selected
              ? t("remap.sendsItself")
              : target === BUTTON_DISABLE_ID
                ? t("remap.sendsNothing")
                : t("remap.sends", { button: label(target) })}
          </p>
        </div>
        <TargetPicker
          groups={groups}
          source={selected}
          value={target}
          disabled={disabled}
          onChange={choose}
          label={(button) => (button === selected ? `${label(button)} · ${t("remap.default")}` : label(button))}
          shortLabel={(button) => DPAD_ARROWS[button] ?? label(button)}
          groupLabel={(key) => t(key)}
          ariaLabel={t("remap.sendsLabel", { button: label(selected) })}
        />
        <Button
          size="sm"
          variant="subtle"
          icon={RotateCcw}
          disabled={disabled || target === selected}
          onClick={() => onChange(resetMapping(value, selected))}
        >
          {t("remap.resetButton")}
        </Button>
      </section>

      <section className="remap-changes card" aria-labelledby="remap-changes-title">
        <div className="remap-changes-head">
          <h2 id="remap-changes-title">
            {t("remap.changedTitle")}
            <span className="count-badge">{changes.length}</span>
          </h2>
          <Button
            size="sm"
            variant="subtle"
            icon={RotateCcw}
            disabled={disabled || changes.length === 0}
            onClick={() => onChange(identityRemap())}
          >
            {t("remap.resetAll")}
          </Button>
        </div>
        {changes.length === 0 ? (
          <p className="muted">{t("remap.noChanges")}</p>
        ) : (
          <ul className="mapping-list">
            {changes.map(({ source, target: sent }) => (
              <li key={source} className={cx("mapping", source === selected && "is-selected")}>
                <button type="button" className="mapping-main" onClick={() => selectFromList(source)}>
                  <span>{label(source)}</span>
                  <ArrowRight size={13} aria-hidden="true" />
                  <strong>{sent === BUTTON_DISABLE_ID ? t("remap.nothing") : label(sent)}</strong>
                </button>
                <button
                  type="button"
                  className="mapping-remove"
                  aria-label={t("remap.resetOne", { button: label(source) })}
                  title={t("remap.resetOne", { button: label(source) })}
                  disabled={disabled}
                  onClick={() => onChange(resetMapping(value, source))}
                >
                  <X size={13} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

interface TargetPickerProps {
  groups: ReturnType<typeof targetGroups>;
  source: number;
  value: number;
  disabled: boolean;
  onChange: (target: number) => void;
  label: (button: number) => string;
  shortLabel: (button: number) => string;
  groupLabel: (key: string) => string;
  ariaLabel: string;
}

/** All targets as one radio group; arrows move, Home/End jump. */
function TargetPicker({ groups, source, value, disabled, onChange, label, shortLabel, groupLabel, ariaLabel }: TargetPickerProps) {
  const refs = useRef(new Map<number, HTMLButtonElement>());
  const flat = groups.flatMap((group) => group.targets);
  const focusable = flat.includes(value) ? value : source;

  const onKeyDown = (event: KeyboardEvent, current: number) => {
    const index = flat.indexOf(current);
    let next: number | undefined;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next = flat[(index + 1) % flat.length];
    else if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = flat[(index - 1 + flat.length) % flat.length];
    else if (event.key === "Home") next = flat[0];
    else if (event.key === "End") next = flat[flat.length - 1];
    if (next === undefined) {
      return;
    }
    event.preventDefault();
    refs.current.get(next)?.focus();
    onChange(next);
  };

  return (
    <div className="target-picker" role="radiogroup" aria-label={ariaLabel} aria-disabled={disabled || undefined}>
      {groups.map((group) => (
        <div key={group.label} className="target-group">
          <span className="target-group-label" aria-hidden="true">
            {groupLabel(group.label)}
          </span>
          <div className={cx("target-group-items", group.label === "remap.groups.dpad" && "is-compass")}>
            {group.targets.map((button) => (
              <button
                key={button}
                style={COMPASS[button] ? { gridRow: COMPASS[button][0], gridColumn: COMPASS[button][1] } : undefined}
                ref={(node) => {
                  if (node) refs.current.set(button, node);
                  else refs.current.delete(button);
                }}
                type="button"
                role="radio"
                aria-checked={button === value}
                aria-label={label(button)}
                title={label(button)}
                tabIndex={button === focusable ? 0 : -1}
                disabled={disabled}
                className={cx("target", button === value && "is-checked", button === source && "is-self")}
                onClick={() => onChange(button)}
                onKeyDown={(event) => onKeyDown(event, button)}
              >
                {shortLabel(button)}
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}
