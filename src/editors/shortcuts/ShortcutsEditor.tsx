import { useId, useRef, useState, type KeyboardEvent } from "react";
import { BluetoothOff, Gamepad2, Keyboard, Plus, Trash2, Volume2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  SHORTCUT_ACTION_BT_DISCONNECT,
  SHORTCUT_ACTION_CONSUMER,
  SHORTCUT_ACTION_KEYBOARD,
  SHORTCUT_TRIGGER_IDS,
  canChordTriggers,
  createDisabledShortcut,
  isShortcutDisabled,
  isStickTrigger,
  type ShortcutAction,
  type ShortcutSlot,
} from "@/protocol/buttons";
import { CONSUMER_OPTIONS, KEY_OPTIONS, MODIFIER_OPTIONS, consumerLabel, keyLabel } from "@/protocol/shortcutCatalog";
import { captureTrigger, isHoldGesture, setGesture, validSecondTrigger } from "@/protocol/shortcutGestures";
import { Button } from "@/ui/Button";
import { EmptyState } from "@/ui/EmptyState";
import { Notice } from "@/ui/Notice";
import { Segmented } from "@/ui/Segmented";
import { Select } from "@/ui/Select";
import { Switch } from "@/ui/Switch";
import { cx } from "@/ui/cx";
import type { ControllerInput } from "../controllerInput";
import { buttonKey } from "../remap/remapModel";
import { useButtonCapture } from "../useButtonCapture";
import {
  EDITOR_GESTURES,
  actionSummary,
  consumerUsage,
  editorGesture,
  replaceSlot,
  slotProblem,
  starterShortcut,
  toggleModifier,
  triggerSummary,
  withAction,
  withConsumer,
  withKey,
  type EditorGesture,
} from "./shortcutModel";

export interface ShortcutsEditorProps {
  /** The nine shortcut slots. */
  value: readonly ShortcutSlot[];
  /** Called with all nine slots on every edit; the editor never writes anywhere itself. */
  onChange: (next: ShortcutSlot[]) => void;
  /** Live controller input for recording a trigger; null or omitted hides recording. */
  input?: ControllerInput | null;
  /** Read-only: everything is shown, nothing can be changed. */
  disabled?: boolean;
  /** Slots that differ from what is stored, marked in the list (optional). */
  changedSlots?: ReadonlySet<number>;
}

/**
 * Pure, controlled editor for the shortcut slots (controller trigger →
 * keyboard, media or firmware action). Device-agnostic: the global Shortcuts
 * page binds it to the dongle's table, a game profile can bind its own.
 */
export function ShortcutsEditor({ value, onChange, input = null, disabled = false, changedSlots }: ShortcutsEditorProps) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState(0);
  const slot = value[selected] ?? createDisabledShortcut();
  const button = (id: number) => t(buttonKey(id));
  const listRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const update = (next: ShortcutSlot) => {
    if (!disabled) {
      onChange(replaceSlot(value, selected, next));
    }
  };

  const onListKey = (event: KeyboardEvent, index: number) => {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (!step) {
      return;
    }
    event.preventDefault();
    const next = (index + step + value.length) % value.length;
    setSelected(next);
    listRefs.current[next]?.focus();
  };

  return (
    <div className={cx("shortcuts-editor", disabled && "is-disabled")}>
      <section className="slot-list card" aria-label={t("shortcuts.slotsLabel")}>
        {value.map((entry, index) => {
          const empty = isShortcutDisabled(entry);
          const problem = slotProblem(entry);
          return (
            <button
              key={index}
              ref={(node) => {
                listRefs.current[index] = node;
              }}
              type="button"
              className={cx("slot", index === selected && "is-selected", empty && "is-empty")}
              aria-current={index === selected ? "true" : undefined}
              tabIndex={index === selected ? 0 : -1}
              onClick={() => setSelected(index)}
              onKeyDown={(event) => onListKey(event, index)}
            >
              <span className="slot-number tabular">{index + 1}</span>
              <span className="slot-text">
                <strong>{triggerSummary(entry, t, button)}</strong>
                <span>{actionSummary(entry, t)}</span>
              </span>
              {problem ? <span className="slot-flag slot-flag-problem" title={t(problem)} /> : null}
              {changedSlots?.has(index) ? (
                <span className="changed-dot" title={t("staged.changedField")} aria-label={t("staged.changedField")} />
              ) : null}
            </button>
          );
        })}
      </section>

      <section className="slot-editor card" aria-labelledby="slot-editor-title">
        <header className="slot-editor-head">
          <div>
            <p className="eyebrow">{t("shortcuts.slotNumber", { slot: selected + 1 })}</p>
            <h2 id="slot-editor-title">{triggerSummary(slot, t, button)}</h2>
          </div>
          {!isShortcutDisabled(slot) ? (
            <Button
              size="sm"
              variant="subtle"
              icon={Trash2}
              disabled={disabled}
              onClick={() => update(createDisabledShortcut())}
            >
              {t("shortcuts.remove")}
            </Button>
          ) : null}
        </header>

        {isShortcutDisabled(slot) ? (
          <EmptyState
            icon={Plus}
            title={t("shortcuts.emptyTitle")}
            actions={
              <Button variant="primary" icon={Plus} disabled={disabled} onClick={() => update(starterShortcut())}>
                {t("shortcuts.add")}
              </Button>
            }
          >
            {t("shortcuts.emptyBody")}
          </EmptyState>
        ) : (
          <SlotForm key={selected} slot={slot} onChange={update} input={input} disabled={disabled} />
        )}
      </section>
    </div>
  );
}

interface SlotFormProps {
  slot: ShortcutSlot;
  onChange: (slot: ShortcutSlot) => void;
  input: ControllerInput | null;
  disabled: boolean;
}

function SlotForm({ slot, onChange, input, disabled }: SlotFormProps) {
  const { t } = useTranslation();
  const id = useId();
  const button = (value: number) => t(buttonKey(value));
  const { gesture, modifierHold } = editorGesture(slot);
  const chord = gesture === "chord" || gesture === "doubleChord" || gesture === "holdChord";
  const hold = isHoldGesture(gesture);
  const problem = slotProblem(slot);
  const [needsPair, setNeedsPair] = useState(false);

  const capture = useButtonCapture(disabled ? null : input, {
    maxButtons: 2,
    completeOn: "release",
    sticks: true,
    onComplete: (buttons) => {
      const next = captureTrigger(slot, buttons);
      // Modifier hold needs both roles; a single press keeps the old trigger.
      if (modifierHold && next === slot) {
        setNeedsPair(true);
        return;
      }
      setNeedsPair(false);
      onChange(next);
    },
    onTimeout: (captured) => setNeedsPair(modifierHold && captured.length === 1),
  });

  const triggerOption = (value: number) => ({
    value,
    label: button(value),
    group: t(isStickTrigger(value) ? "shortcuts.triggerGroups.sticks" : "shortcuts.triggerGroups.buttons"),
  });
  const sourceOptions = SHORTCUT_TRIGGER_IDS.map(triggerOption);
  const secondOptions = SHORTCUT_TRIGGER_IDS.filter((value) => canChordTriggers(slot.triggerA, value)).map(triggerOption);

  const setEditorGesture = (next: EditorGesture) => {
    capture.cancel();
    setNeedsPair(false);
    onChange(setGesture(slot, next === "holdChord" && modifierHold ? "modifierHold" : next));
  };

  const listenText = capture.listening
    ? capture.captured.length === 0
      ? t(modifierHold ? "shortcuts.capture.modifierHoldStart" : "shortcuts.capture.waiting")
      : modifierHold
        ? t(capture.captured.length === 1 ? "shortcuts.capture.modifierHoldNext" : "shortcuts.capture.modifierHoldGot", {
            first: button(capture.captured[0]),
            second: capture.captured[1] === undefined ? "" : button(capture.captured[1]),
          })
        : t("shortcuts.capture.got", { buttons: capture.captured.map(button).join(" + ") })
    : needsPair
      ? t("shortcuts.capture.needsPair")
      : t(modifierHold ? "shortcuts.capture.modifierHoldStart" : "shortcuts.capture.idle");

  const keyOptions = KEY_OPTIONS.some((option) => option.value === slot.payload[1])
    ? KEY_OPTIONS
    : [...KEY_OPTIONS, { value: slot.payload[1], label: keyLabel(slot.payload[1]) }];
  const usage = consumerUsage(slot);
  const consumerOptions = CONSUMER_OPTIONS.some((option) => option.value === usage)
    ? CONSUMER_OPTIONS
    : [...CONSUMER_OPTIONS, { value: usage, label: consumerLabel(usage) }];

  return (
    <div className="slot-form">
      <fieldset className="form-section" disabled={disabled}>
        <legend className="form-section-title">{t("shortcuts.trigger")}</legend>
        <div className="gesture-grid" role="radiogroup" aria-label={t("shortcuts.gesture")} aria-describedby={`${id}-gesture-hint`}>
          {EDITOR_GESTURES.map((option) => {
            const unavailable = isHoldGesture(option) && slot.action !== SHORTCUT_ACTION_KEYBOARD;
            return (
              <button
                key={option}
                type="button"
                role="radio"
                aria-checked={gesture === option}
                className={cx("choice", gesture === option && "is-checked")}
                disabled={disabled || unavailable}
                title={unavailable ? t("shortcuts.holdNeedsKeyboard") : undefined}
                onClick={() => setEditorGesture(option)}
              >
                {t(`shortcuts.gestures.${option}`)}
              </button>
            );
          })}
        </div>
        <p id={`${id}-gesture-hint`} className="form-hint">
          {t(`shortcuts.gestureHints.${modifierHold ? "modifierHold" : gesture}`)}
        </p>

        {gesture === "holdChord" ? (
          <div className="inline-switch">
            <span>
              <span id={`${id}-mh`} className="inline-switch-label">
                {t("shortcuts.modifierHold")}
              </span>
              <span id={`${id}-mh-hint`} className="inline-switch-hint">
                {t("shortcuts.modifierHoldHint")}
              </span>
            </span>
            <Switch
              checked={modifierHold}
              disabled={disabled}
              aria-labelledby={`${id}-mh`}
              aria-describedby={`${id}-mh-hint`}
              onChange={(checked) => {
                capture.cancel();
                setNeedsPair(false);
                onChange(setGesture(slot, checked ? "modifierHold" : "holdChord"));
              }}
            />
          </div>
        ) : null}

        <div className={cx("trigger-fields", chord && "is-chord")}>
          <label className="field">
            <span className="field-label">
              {t(modifierHold ? "shortcuts.modifierHoldA" : chord ? "shortcuts.firstButton" : "shortcuts.button")}
            </span>
            <Select<number>
              block
              value={slot.triggerA}
              options={sourceOptions}
              disabled={disabled}
              onChange={(triggerA) =>
                onChange({ ...slot, triggerA, triggerB: chord ? validSecondTrigger(triggerA, slot.triggerB) : slot.triggerB })
              }
            />
          </label>
          {chord ? (
            <label className="field">
              <span className="field-label">{t(modifierHold ? "shortcuts.modifierHoldB" : "shortcuts.secondButton")}</span>
              <Select<number>
                block
                value={slot.triggerB}
                options={secondOptions}
                disabled={disabled}
                onChange={(triggerB) => onChange({ ...slot, triggerB })}
              />
            </label>
          ) : null}
        </div>

        {capture.available ? (
          <div className={cx("capture-row", capture.listening && "is-listening")}>
            <Button
              size="sm"
              variant={capture.listening ? "primary" : "secondary"}
              icon={Gamepad2}
              aria-pressed={capture.listening}
              onClick={() => {
                setNeedsPair(false);
                if (capture.listening) {
                  capture.cancel();
                } else {
                  capture.start();
                }
              }}
            >
              {t(capture.listening ? "shortcuts.capture.stop" : "shortcuts.capture.start")}
            </Button>
            <span className="capture-status" role="status">
              {listenText}
            </span>
          </div>
        ) : null}
      </fieldset>

      <fieldset className="form-section" disabled={disabled}>
        <legend className="form-section-title">{t("shortcuts.action")}</legend>
        <Segmented<ShortcutAction>
          value={slot.action}
          block
          onChange={(action) => onChange(withAction(slot, action))}
          disabled={disabled}
          aria-label={t("shortcuts.action")}
          options={[
            { value: SHORTCUT_ACTION_KEYBOARD, label: <ActionLabel icon={Keyboard} text={t("shortcuts.actions.keyboard")} /> },
            {
              value: SHORTCUT_ACTION_CONSUMER,
              label: <ActionLabel icon={Volume2} text={t("shortcuts.actions.consumer")} />,
              disabled: hold,
              title: hold ? t("shortcuts.holdNeedsKeyboard") : undefined,
            },
            {
              value: SHORTCUT_ACTION_BT_DISCONNECT,
              label: <ActionLabel icon={BluetoothOff} text={t("shortcuts.actions.disconnect")} />,
              disabled: hold,
              title: hold ? t("shortcuts.holdNeedsKeyboard") : undefined,
            },
          ]}
        />

        {slot.action === SHORTCUT_ACTION_KEYBOARD ? (
          <div className="keyboard-fields">
            <div className="field">
              <span className="field-label" id={`${id}-mods`}>
                {t("shortcuts.modifiers")}
              </span>
              <div className="modifier-grid" role="group" aria-labelledby={`${id}-mods`}>
                {MODIFIER_OPTIONS.map(({ value, label }) => {
                  const on = (slot.payload[0] & value) !== 0;
                  return (
                    <button
                      key={value}
                      type="button"
                      className={cx("choice", "choice-sm", on && "is-checked")}
                      aria-pressed={on}
                      disabled={disabled}
                      onClick={() => onChange(toggleModifier(slot, value))}
                    >
                      {label}
                    </button>
                  );
                })}
              </div>
            </div>
            <label className="field">
              <span className="field-label">{t("shortcuts.key")}</span>
              <Select<number>
                value={slot.payload[1]}
                options={keyOptions}
                disabled={disabled}
                aria-invalid={problem === "shortcuts.problem.modifierHoldKey" || undefined}
                onChange={(usage) => onChange(withKey(slot, usage))}
              />
            </label>
          </div>
        ) : null}

        {slot.action === SHORTCUT_ACTION_CONSUMER ? (
          <label className="field">
            <span className="field-label">{t("shortcuts.mediaKey")}</span>
            <Select<number>
              value={usage}
              options={consumerOptions}
              disabled={disabled}
              onChange={(next) => onChange(withConsumer(slot, next))}
            />
          </label>
        ) : null}

        {slot.action === SHORTCUT_ACTION_BT_DISCONNECT ? <p className="form-hint">{t("shortcuts.disconnectHint")}</p> : null}
      </fieldset>

      {problem ? (
        <Notice tone="danger" live>
          {t(problem)}
        </Notice>
      ) : hold ? (
        <p className="form-hint">{t("shortcuts.holdGamepadNote")}</p>
      ) : null}
    </div>
  );
}

function ActionLabel({ icon: Icon, text }: { icon: typeof Keyboard; text: string }) {
  return (
    <span className="action-label">
      <Icon size={14} aria-hidden="true" />
      {text}
    </span>
  );
}
