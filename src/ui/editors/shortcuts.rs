//! The nine shortcut slots: a trigger on the controller and what it does.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
};
use rust_i18n::t;

use super::{
    changed_dot, choice, eyebrow, field, heading, hint, segmented_block, step, tooltip, OptionGroup, Picker, Recorder,
    Segment,
};
use crate::i18n::Text;
use crate::model::buttons::{
    button_name, can_chord, is_stick_trigger, shortcut_triggers, ShortcutAction, ShortcutSlot, Shortcuts,
};
use crate::model::input::Capture;
use crate::model::shortcuts::{key_label, keys, media_key_label, Gesture, SlotProblem, MEDIA_KEYS, MODIFIERS};
use crate::ui::kit::*;
use crate::ui::state::AppState;
use crate::ui::theme::*;

/// The user edited a slot; these are all of them.
pub struct ShortcutsChanged(pub Shortcuts);

pub struct ShortcutsEditor {
    recorder: Recorder,
    slots: Shortcuts,
    base: Option<Shortcuts>,
    disabled: bool,
    selected: usize,
    /// The last recording had one button, but the gesture needs two.
    needs_pair: bool,
    slot_focus: Vec<FocusHandle>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<ShortcutsChanged> for ShortcutsEditor {}

impl ShortcutsEditor {
    pub fn new(state: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&state, |this, _, cx| this.follow_capture(cx)),
            cx.on_release(|this, cx| this.recorder.stop(cx)),
            cx.observe_keystrokes(|this, event, _, cx| {
                if event.keystroke.key == "escape" && this.recorder.listening() {
                    this.recorder.stop(cx);
                    cx.notify();
                }
            }),
        ];
        let slots = Shortcuts::default();
        Self {
            recorder: Recorder::new(state),
            slots,
            base: None,
            disabled: true,
            selected: 0,
            needs_pair: false,
            slot_focus: slots.iter().map(|_| cx.focus_handle().tab_index(0)).collect(),
            _subscriptions: subscriptions,
        }
    }

    /// Called by the owner whenever its value or context changes; cheap when
    /// nothing did. Slots that differ from `base` are marked.
    pub fn set(&mut self, slots: &Shortcuts, base: Option<&Shortcuts>, disabled: bool, cx: &mut Context<Self>) {
        if self.slots == *slots && self.base.as_ref() == base && self.disabled == disabled {
            return;
        }
        self.slots = *slots;
        self.base = base.copied();
        self.disabled = disabled;
        if disabled || self.slot().is_disabled() {
            self.stop_recording(cx);
        }
        cx.notify();
    }

    fn slot(&self) -> ShortcutSlot {
        self.slots[self.selected]
    }

    fn select(&mut self, slot: usize, cx: &mut Context<Self>) {
        if self.selected != slot {
            self.selected = slot;
            self.stop_recording(cx);
            cx.notify();
        }
    }

    fn edit(&mut self, slot: ShortcutSlot, cx: &mut Context<Self>) {
        if !self.disabled {
            let mut slots = self.slots;
            slots[self.selected] = slot;
            cx.emit(ShortcutsChanged(slots));
        }
    }

    /// An edit of the trigger, which makes a running recording pointless.
    fn edit_gesture(&mut self, gesture: Gesture, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        self.edit(self.slot().with_gesture(gesture), cx);
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.recorder.stop(cx);
        self.needs_pair = false;
    }

    fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        let listening = self.recorder.listening();
        self.stop_recording(cx);
        if !listening {
            self.recorder.start(Capture::trigger(), cx, |this, cx| {
                this.needs_pair = this.slot().gesture() == Gesture::ModifierHold && this.recorder.captured().len() == 1;
                this.recorder.stop(cx);
            });
        }
        cx.notify();
    }

    fn follow_capture(&mut self, cx: &mut Context<Self>) {
        if !self.recorder.listening() {
            return;
        }
        if let Some(buttons) = self.recorder.poll(cx) {
            match self.slot().with_captured(&buttons) {
                Some(slot) => self.edit(slot, cx),
                None => self.needs_pair = true,
            }
        }
        cx.notify();
    }

    fn list(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let items = self.slots.iter().enumerate().map(|(index, slot)| {
            let selected = index == self.selected;
            let empty = slot.is_disabled();
            let changed = self.base.is_some_and(|base| base[index] != *slot);
            let trigger = slot.trigger_summary();
            let action = slot.action_summary();
            let number = h_flex()
                .flex_none()
                .size(px(24.))
                .justify_center()
                .rounded(px(6.))
                .bg(if empty { p.bg_inset } else { p.accent_soft })
                .text_color(if empty { p.text_secondary } else { p.accent_text })
                .text_size(TEXT_XS)
                .font_weight(FontWeight::SEMIBOLD)
                .child((index + 1).to_string());
            let text = v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(TEXT_SM)
                        .font_weight(if empty { FontWeight::MEDIUM } else { FontWeight::SEMIBOLD })
                        .when(empty, |text| text.text_color(p.text_tertiary))
                        .child(trigger.clone()),
                )
                .child(div().truncate().text_size(TEXT_XS).text_color(p.text_secondary).child(action.clone()));
            h_flex()
                .id(("slot", index))
                .role(Role::Button)
                .aria_label(format!("{} · {trigger} · {action}", t!("shortcuts.slotNumber", slot = index + 1)))
                .aria_selected(selected)
                .track_focus(&self.slot_focus[index].clone().tab_stop(selected))
                .relative()
                .gap_3()
                .min_h(px(52.))
                .px(px(10.))
                .py(px(6.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .focus_visible(|style| style.border_color(p.focus))
                .cursor_pointer()
                .when(selected, |item| item.bg(p.bg_selected))
                .when(!selected, |item| item.hover(|style| style.bg(p.bg_hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.select(index, cx)))
                .when(selected, |item| {
                    let bar = div().absolute().left(px(-1.)).top(px(16.)).w(px(3.)).h(px(18.));
                    item.child(bar.rounded(px(3.)).bg(p.accent))
                })
                .child(number)
                .child(text)
                .children(slot.problem().map(|problem| {
                    let dot = div().id("problem").flex_none().size(px(7.)).rounded_full().bg(p.danger);
                    dot.tooltip(tooltip(problem.message()))
                }))
                .when(changed, |item| {
                    item.child(changed_dot(cx).id("changed").tooltip(tooltip(t!("staged.changedField"))))
                })
        });
        let items: Vec<_> = items.collect();
        card(cx)
            .id("slots")
            .role(Role::Group)
            .aria_label(t!("shortcuts.slotsLabel"))
            .flex()
            .flex_col()
            .flex_none()
            .w(px(if narrow { 240. } else { 280. }))
            .p_1()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if let Some(next) = step(event, this.selected, this.slots.len()) {
                    this.select(next, cx);
                    this.slot_focus[next].focus(window, cx);
                    cx.stop_propagation();
                }
            }))
            .children(items)
    }

    fn editor(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let slot = self.slot();
        let head = h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .min_w_0()
                    .child(eyebrow(t!("shortcuts.slotNumber", slot = self.selected + 1), cx))
                    .child(heading(slot.trigger_summary())),
            )
            .when(!slot.is_disabled(), |head| {
                head.child(
                    Button::new("remove")
                        .ghost()
                        .small()
                        .icon(icon("trash-2"))
                        .label(t!("shortcuts.remove"))
                        .disabled(self.disabled)
                        .on_click(cx.listener(|this, _, _, cx| this.edit(ShortcutSlot::DISABLED, cx))),
                )
            });
        let body = card(cx).flex().flex_col().flex_1().min_w_0().gap_5().p_5().child(head);
        let body = body.when(self.disabled, |body| body.opacity(0.85));
        if slot.is_disabled() {
            return body.child(
                empty("plus", t!("shortcuts.emptyTitle"), t!("shortcuts.emptyBody"), cx).child(
                    primary_button("add", t!("shortcuts.add"))
                        .mt_2()
                        .icon(icon("plus"))
                        .disabled(self.disabled)
                        .on_click(cx.listener(|this, _, _, cx| this.edit(ShortcutSlot::STARTER, cx))),
                ),
            );
        }
        let problem = slot.problem();
        body.child(
            v_flex()
                .gap_6()
                .child(self.trigger(slot, narrow, cx))
                .child(self.action(slot, problem, cx))
                .children(problem.map(|problem| Notice::new(Tone::Danger).child(problem.message())))
                .when(problem.is_none() && slot.gesture().is_hold(), |form| {
                    form.child(hint(t!("shortcuts.holdGamepadNote"), cx))
                }),
        )
    }

    fn trigger(&self, slot: ShortcutSlot, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let gesture = slot.gesture();
        let modifier_hold = gesture == Gesture::ModifierHold;
        let shown = if modifier_hold { Gesture::HoldChord } else { gesture };
        let gestures = Gesture::EDITOR.into_iter().enumerate().map(|(index, option)| {
            let blocked = option.is_hold() && slot.action != ShortcutAction::Keyboard;
            let enabled = !self.disabled && !blocked;
            choice(("gesture", index), t!(format!("shortcuts.gestures.{}", option.key())), option == shown, enabled, cx)
                .role(Role::RadioButton)
                .min_h(px(32.))
                .when(blocked, |item| item.tooltip(tooltip(t!("shortcuts.holdNeedsKeyboard"))))
                .when(enabled && option != shown, |item| {
                    item.on_click(cx.listener(move |this, _, _, cx| this.edit_gesture(option, cx)))
                })
        });
        let gestures: Vec<_> = gestures.collect();
        let gestures = div()
            .id("gestures")
            .role(Role::RadioGroup)
            .aria_label(t!("shortcuts.gesture"))
            .grid()
            .grid_cols(if narrow { 2 } else { 3 })
            .gap(px(6.))
            .children(gestures);

        let keep_modifiers = (shown == Gesture::HoldChord).then(|| {
            let toggle = cx.processor(|this: &mut Self, on, _, cx| {
                this.edit_gesture(if on { Gesture::ModifierHold } else { Gesture::HoldChord }, cx)
            });
            h_flex()
                .justify_between()
                .gap_4()
                .px_3()
                .py(px(10.))
                .rounded(RADIUS_MD)
                .bg(p.bg_subtle)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::MEDIUM).child(t!("shortcuts.modifierHold")))
                        .child(hint(t!("shortcuts.modifierHoldHint"), cx)),
                )
                .child(switch("modifier-hold", t!("shortcuts.modifierHold"), modifier_hold, self.disabled, toggle))
        });

        let first_label = if modifier_hold {
            t!("shortcuts.modifierHoldA")
        } else if gesture.is_chord() {
            t!("shortcuts.firstButton")
        } else {
            t!("shortcuts.button")
        };
        let choose = cx.processor(|this: &mut Self, trigger: u16, _, cx| {
            this.edit(this.slot().with_first_trigger(trigger as u8), cx)
        });
        let first = Picker::new("first", first_label.clone(), slot.trigger_a.into(), triggers(|_| true), choose);
        let mut buttons = h_flex()
            .items_start()
            .gap_3()
            .child(field(first_label, first.disabled(self.disabled), cx).flex_1().max_w(px(320.)));
        if gesture.is_chord() {
            let label = if modifier_hold { t!("shortcuts.modifierHoldB") } else { t!("shortcuts.secondButton") };
            let options = triggers(|trigger| can_chord(slot.trigger_a, trigger));
            let choose = cx.processor(|this: &mut Self, trigger: u16, _, cx| {
                this.edit(ShortcutSlot { trigger_b: trigger as u8, ..this.slot() }, cx)
            });
            let second = Picker::new("second", label.clone(), slot.trigger_b.into(), options, choose);
            buttons = buttons.child(field(label, second.disabled(self.disabled), cx).flex_1().max_w(px(320.)));
        }

        section(t!("shortcuts.trigger"))
            .child(gestures)
            .child(hint(t!(format!("shortcuts.gestureHints.{}", gesture.key())), cx))
            .children(keep_modifiers)
            .child(buttons)
            .when(!self.disabled && self.recorder.available(cx), |form| form.child(self.recording(modifier_hold, cx)))
    }

    /// Record the trigger by pressing it.
    fn recording(&self, modifier_hold: bool, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let listening = self.recorder.listening();
        let captured = self.recorder.captured();
        let status = if !listening {
            match (self.needs_pair, modifier_hold) {
                (true, _) => t!("shortcuts.capture.needsPair"),
                (_, true) => t!("shortcuts.capture.modifierHoldStart"),
                _ => t!("shortcuts.capture.idle"),
            }
        } else {
            match *captured {
                [] if modifier_hold => t!("shortcuts.capture.modifierHoldStart"),
                [] => t!("shortcuts.capture.waiting"),
                [first] if modifier_hold => t!("shortcuts.capture.modifierHoldNext", first = button_name(first)),
                [first, second, ..] if modifier_hold => {
                    t!("shortcuts.capture.modifierHoldGot", first = button_name(first), second = button_name(second))
                }
                _ => t!(
                    "shortcuts.capture.got",
                    buttons = captured.iter().map(|id| button_name(*id)).collect::<Vec<_>>().join(" + ")
                ),
            }
        };
        let label = if listening { t!("shortcuts.capture.stop") } else { t!("shortcuts.capture.start") };
        let toggle = if listening { primary_button("record", label) } else { button("record", label) };
        h_flex()
            .gap_3()
            .p_2()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if listening { p.accent } else { p.border_strong })
            .when(!listening, |row| row.border_dashed())
            .when(listening, |row| row.bg(p.accent_soft))
            .child(
                toggle
                    .small()
                    .flex_none()
                    .icon(icon("gamepad-2"))
                    .toggled(listening)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))),
            )
            .child(hint(status, cx).flex_1().min_w_0().when(listening, |text| text.text_color(p.accent_text)))
    }

    fn action(&self, slot: ShortcutSlot, problem: Option<SlotProblem>, cx: &mut Context<Self>) -> Div {
        // Only a key can be held.
        let blocked: Option<SharedString> = slot.gesture().is_hold().then(|| t!("shortcuts.holdNeedsKeyboard").into());
        let kind =
            |action, icon, label: Text, blocked| Segment { icon: Some(icon), blocked, ..Segment::new(action, label) };
        let kinds = [
            kind(ShortcutAction::Keyboard, "keyboard", t!("shortcuts.actions.keyboard"), None),
            kind(ShortcutAction::Consumer, "volume-2", t!("shortcuts.actions.consumer"), blocked.clone()),
            kind(ShortcutAction::Disconnect, "bluetooth-off", t!("shortcuts.actions.disconnect"), blocked),
        ];
        let choose = cx.processor(|this: &mut Self, action, _, cx| this.edit(this.slot().with_action(action), cx));
        let form = section(t!("shortcuts.action")).child(segmented_block(
            "action",
            slot.action,
            kinds,
            self.disabled,
            cx,
            choose,
        ));
        match slot.action {
            ShortcutAction::Keyboard => form.child(self.keyboard(slot, problem, cx)),
            ShortcutAction::Consumer => {
                let usage = slot.consumer_usage();
                let mut options: Vec<_> = MEDIA_KEYS.iter().map(|&(usage, name)| (usage, name.into())).collect();
                if !options.iter().any(|option| option.0 == usage) {
                    options.push((usage, media_key_label(usage).into()));
                }
                let choose =
                    cx.processor(|this: &mut Self, usage, _, cx| this.edit(this.slot().with_media_key(usage), cx));
                let picker = Picker::new("media-key", t!("shortcuts.mediaKey"), usage, untitled(options), choose);
                form.child(field(t!("shortcuts.mediaKey"), picker.disabled(self.disabled), cx).max_w(px(320.)))
            }
            ShortcutAction::Disconnect => form.child(hint(t!("shortcuts.disconnectHint"), cx)),
            ShortcutAction::Unknown(_) => form,
        }
    }

    fn keyboard(&self, slot: ShortcutSlot, problem: Option<SlotProblem>, cx: &mut Context<Self>) -> Div {
        let [modifiers, key, _] = slot.payload;
        let boxes = MODIFIERS.into_iter().map(|(bit, name)| {
            let on = modifiers & bit != 0;
            choice(("modifier", usize::from(bit)), name, on, !self.disabled, cx).role(Role::Button).min_h(px(28.)).when(
                !self.disabled,
                |item| {
                    item.on_click(cx.listener(move |this, _, _, cx| this.edit(this.slot().toggle_modifier(bit), cx)))
                },
            )
        });
        let boxes: Vec<_> = boxes.collect();
        let mut options: Vec<_> = keys().map(|(usage, name)| (u16::from(usage), name.into())).collect();
        if !options.iter().any(|option| option.0 == u16::from(key)) {
            options.push((key.into(), key_label(key).into()));
        }
        let choose =
            cx.processor(|this: &mut Self, usage: u16, _, cx| this.edit(this.slot().with_key(usage as u8), cx));
        let picker = Picker::new("key", t!("shortcuts.key"), key.into(), untitled(options), choose)
            .disabled(self.disabled)
            .invalid(problem == Some(SlotProblem::ModifierHoldKey));
        v_flex()
            .gap_3()
            .child(field(t!("shortcuts.modifiers"), div().grid().grid_cols(4).gap_1().children(boxes), cx))
            .child(field(t!("shortcuts.key"), picker, cx).max_w(px(320.)))
    }
}

impl Render for ShortcutsEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width <= px(1000.);
        h_flex().items_start().gap_4().child(self.list(narrow, cx)).child(self.editor(narrow, cx))
    }
}

fn section(title: impl Into<SharedString>) -> Div {
    v_flex().gap_3().child(div().mb_1().font_weight(FontWeight::SEMIBOLD).child(title.into()))
}

/// The triggers a picker offers: the buttons, then the stick directions.
fn triggers(offered: impl Fn(u8) -> bool) -> Vec<OptionGroup> {
    let group = |title: Text, sticks: bool| OptionGroup {
        title: title.into(),
        options: shortcut_triggers()
            .filter(|&trigger| is_stick_trigger(trigger) == sticks && offered(trigger))
            .map(|trigger| (trigger.into(), button_name(trigger).into()))
            .collect(),
    };
    vec![group(t!("shortcuts.triggerGroups.buttons"), false), group(t!("shortcuts.triggerGroups.sticks"), true)]
}

fn untitled(options: Vec<(u16, SharedString)>) -> Vec<OptionGroup> {
    vec![OptionGroup { title: SharedString::default(), options }]
}
