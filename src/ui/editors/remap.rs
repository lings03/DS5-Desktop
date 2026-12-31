//! What each control of the controller sends: a map of the buttons, the
//! touchpad zones and stick directions, and the list of what is changed.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Toggled, Window,
};
use rust_i18n::t;

use super::{eyebrow, heading, hint, percent, segmented_block, step, tooltip, Recorder, Segment};
use crate::device::protocol::{BUTTON_REMAP_COUNT, REMAP_REPORT_SIZE, TOUCHPAD_REMAP_SIZE};
use crate::i18n::Text;
use crate::model::buttons::{
    button_name, BUTTON_CROSS, BUTTON_DISABLE, STICK_HOLD_MASK, STICK_THRESHOLD_OFFSET, STICK_TRIGGER_FIRST,
};
use crate::model::input::Capture;
use crate::model::remap::{
    changed_mappings, default_target, hotspots, identity_remap, inherit_remap, is_edge_only, is_stick_source,
    is_touch_source, set_mapping, source_count, target_groups, Hotspot, HotspotShape, Mapping,
};
use crate::shell::Model;
use crate::ui::artwork::{aspect, marked_artwork, Mark};
use crate::ui::kit::*;
use crate::ui::state::AppState;
use crate::ui::theme::*;

const TOUCH_FIRST: u8 = BUTTON_REMAP_COUNT as u8;
const STICK_FIRST: u8 = TOUCHPAD_REMAP_SIZE as u8;

/// The user edited the table; this is the whole new one.
pub struct RemapChanged(pub Vec<u8>);

pub struct RemapEditor {
    recorder: Recorder,
    /// As the owner has it. An older one lacks the later sections.
    table: Vec<u8>,
    /// With the missing sections taken from `base`.
    full: Vec<u8>,
    base: Option<Vec<u8>>,
    disabled: bool,
    /// The model the owner asked for, and the drawing the user switched to.
    asked: Option<Model>,
    model: Model,
    selected: u8,
    hovered: Option<HotspotPart>,
    /// By button id.
    button_focus: Vec<FocusHandle>,
    target_focus: Vec<FocusHandle>,
    _subscriptions: [Subscription; 3],
}

/// A source, and which of its areas on the drawing.
type HotspotPart = (u8, usize);

impl EventEmitter<RemapChanged> for RemapEditor {}

impl RemapEditor {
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
        let focus = |count| (0..count).map(|_| cx.focus_handle().tab_index(0)).collect();
        Self {
            recorder: Recorder::new(state),
            table: Vec::new(),
            full: Vec::new(),
            base: None,
            disabled: true,
            asked: None,
            model: Model::DualSense,
            selected: BUTTON_CROSS,
            hovered: None,
            button_focus: focus(BUTTON_DISABLE),
            target_focus: focus(BUTTON_DISABLE + 1),
            _subscriptions: subscriptions,
        }
    }

    /// Called by the owner whenever its value or context changes; cheap when
    /// nothing did. `base` is the global table: a profile saved before the
    /// table had all its sections inherits them from it. The user can switch
    /// the drawing, until another `model` is asked for; so keep passing the
    /// last known one while no controller is connected.
    pub fn set(&mut self, table: &[u8], base: Option<&[u8]>, model: Model, disabled: bool, cx: &mut Context<Self>) {
        let same_table = self.table == table && self.base.as_deref() == base;
        if same_table && self.asked == Some(model) && self.disabled == disabled {
            return;
        }
        if !same_table {
            self.table = table.to_vec();
            self.base = base.map(<[u8]>::to_vec);
            self.full = inherit_remap(table, base.unwrap_or_default());
        }
        if self.asked.replace(model) != Some(model) {
            self.model = model;
        }
        self.disabled = disabled;
        if disabled {
            self.recorder.stop(cx);
        }
        self.check_selection();
        cx.notify();
    }

    /// The selected source may not be there on this model or in this table.
    fn check_selection(&mut self) {
        let extended = is_touch_source(self.selected) || is_stick_source(self.selected);
        let there = if extended {
            usize::from(self.selected) < self.full.len()
        } else {
            self.selected < source_count(self.model)
        };
        if !there {
            self.selected = BUTTON_CROSS;
        }
    }

    fn select(&mut self, source: u8, cx: &mut Context<Self>) {
        if is_edge_only(source) {
            self.model = Model::DualSenseEdge;
        }
        self.selected = source;
        if is_touch_source(source) || is_stick_source(source) {
            self.recorder.stop(cx);
        }
        cx.notify();
    }

    fn show_model(&mut self, model: Model, cx: &mut Context<Self>) {
        self.model = model;
        self.check_selection();
        cx.notify();
    }

    fn follow_capture(&mut self, cx: &mut Context<Self>) {
        if !self.recorder.listening() {
            return;
        }
        if let Some(&button) = self.recorder.poll(cx).as_deref().and_then(<[u8]>::first) {
            self.select(button, cx);
        }
        cx.notify();
    }

    fn toggle_capture(&mut self, cx: &mut Context<Self>) {
        if self.recorder.listening() {
            self.recorder.stop(cx);
        } else {
            self.recorder.start(Capture::button(), cx, |this, cx| this.recorder.stop(cx));
        }
        cx.notify();
    }

    fn target(&self) -> u8 {
        self.full.get(usize::from(self.selected)).copied().unwrap_or(self.selected)
    }

    /// Lets `source` send `target`.
    fn map(&mut self, source: u8, target: u8, cx: &mut Context<Self>) {
        if !self.disabled {
            cx.emit(RemapChanged(with_mapping(&self.table, &self.full, source, target)));
        }
    }

    fn choose(&mut self, target: u8, cx: &mut Context<Self>) {
        if target != self.target() {
            self.map(self.selected, target, cx);
        }
    }

    /// Changes the stick section, which is there when a direction is selected.
    fn edit_stick(&mut self, change: impl FnOnce(&mut [u8]), cx: &mut Context<Self>) {
        if !self.disabled {
            let mut table = self.full.clone();
            change(&mut table);
            cx.emit(RemapChanged(table));
        }
    }

    // ---------- The controller ----------

    fn stage(&self, cx: &mut Context<Self>) -> Div {
        let touch = is_touch_source(self.selected);
        let stick = is_stick_source(self.selected);
        let listening = self.recorder.listening();
        let models = [Model::DualSense, Model::DualSenseEdge].map(|model| Choice::new(model, model.name())).to_vec();
        let model = cx.processor(|this: &mut Self, model, _, cx| this.show_model(model, cx));
        let capture = (!self.disabled && !touch && !stick && self.recorder.available(cx)).then(|| {
            let label = if listening { t!("remap.captureCancel") } else { t!("remap.capture") };
            let kind = if listening { primary_button("capture", label) } else { button("capture", label) };
            kind.small()
                .icon(icon("gamepad-2"))
                .toggled(listening)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_capture(cx)))
        });
        let mut kinds = vec![Segment::new(BUTTON_CROSS, t!("buttonsPage.title"))];
        if self.full.len() >= TOUCHPAD_REMAP_SIZE {
            kinds.push(Segment::new(TOUCH_FIRST, t!("remap.zones")));
        }
        if self.full.len() >= REMAP_REPORT_SIZE {
            kinds.push(Segment::new(STICK_FIRST, t!("remap.sticks")));
        }
        let kind = if touch {
            TOUCH_FIRST
        } else if stick {
            STICK_FIRST
        } else {
            BUTTON_CROSS
        };
        let kinds = (kinds.len() > 1).then(|| {
            let choose = cx.processor(|this: &mut Self, first, _, cx| this.select(first, cx));
            segmented_block("source-type", kind, kinds, false, cx, choose)
        });
        card(cx)
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_2()
            .px_5()
            .pt_4()
            .pb_5()
            .child(
                h_flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(segmented("model", &self.model, models, false, cx, model))
                    .children(capture),
            )
            .children(kinds)
            .map(|stage| {
                if touch {
                    stage.child(self.zones(cx))
                } else if stick {
                    stage.child(self.sticks(cx))
                } else {
                    let text = if listening { t!("remap.captureHint") } else { t!("remap.selectHint") };
                    stage.child(hint(text, cx).mb_2()).child(self.diagram(cx))
                }
            })
    }

    /// The drawing with one invisible button per control. The arrow keys walk
    /// them in id order; only the selected one is in the tab order.
    fn diagram(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let target = self.target();
        let highlighted =
            self.hovered.map(|(source, _)| source).into_iter().chain(self.recorder.captured().iter().copied());
        let mut marks: Vec<_> = highlighted.map(|source| (source, Mark::Highlighted)).collect();
        marks.push((self.selected, Mark::Selected));
        if target != self.selected {
            marks.push((target, Mark::Target));
        }
        let spots = hotspots(self.model);
        let changed = changed_mappings(&self.full);
        let dots =
            spots.iter().filter(|spot| changed.iter().any(|mapping| mapping.source == spot.source)).map(|spot| {
                let (x, y) = dot_position(spot, self.model);
                let dot = div().size(px(8.)).rounded_full().border_2().border_color(p.bg_card).bg(p.accent);
                dot.absolute().left(percent(x)).top(percent(y)).ml(px(-4.)).mt(px(-4.)).into_any_element()
            });
        let dots: Vec<_> = dots.collect();
        div()
            .id("diagram")
            .role(Role::Group)
            .aria_label(t!("remap.diagramLabel"))
            .relative()
            .w_full()
            .max_w(px(620.))
            .mx_auto()
            .aspect_ratio(aspect(self.model))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let count = usize::from(source_count(this.model));
                if let Some(next) = step(event, this.selected.into(), count) {
                    this.select(next as u8, cx);
                    this.button_focus[next].focus(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(div().absolute().inset_0().child(marked_artwork(self.model, marks, cx)))
            .children(spots.iter().flat_map(|spot| self.hotspot(spot, cx)).collect::<Vec<_>>())
            .children(dots)
    }

    fn hotspot(&self, spot: &Hotspot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = cx.palette();
        let source = spot.source;
        let selected = source == self.selected;
        let name = button_name(source);
        let areas = areas(spot, self.model).into_iter().enumerate().map(|(index, [left, top, width, height])| {
            let part = (source, index);
            div()
                .id(ElementId::NamedInteger(format!("hotspot-{index}").into(), source.into()))
                .absolute()
                .left(percent(left))
                .top(percent(top))
                .w(percent(width))
                .h(percent(height))
                .rounded(match spot.shape {
                    HotspotShape::Round | HotspotShape::Compact | HotspotShape::Ps => px(999.),
                    HotspotShape::Touchpad | HotspotShape::Paddle => px(18.),
                    HotspotShape::Wide | HotspotShape::Mute => px(10.),
                    HotspotShape::Dpad { .. } => px(4.),
                })
                .cursor_pointer()
                .tooltip(tooltip(name.clone()))
                .on_hover(cx.listener(move |this, inside, _, cx| {
                    if *inside {
                        this.hovered = Some(part);
                    } else if this.hovered == Some(part) {
                        this.hovered = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.select(source, cx)))
                .when(index == 0, |area| {
                    area.track_focus(&self.button_focus[usize::from(source)].clone().tab_stop(selected))
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
                        .focus_visible(|style| style.border_2().border_color(p.focus))
                })
                .into_any_element()
        });
        areas.collect()
    }

    /// A touchpad zone or stick direction with what it sends.
    fn tile(&self, source: u8, name: impl Into<SharedString>, cx: &mut Context<Self>) -> gpui_kit::Stateful<Div> {
        let p = cx.palette();
        let target = self.full.get(usize::from(source)).copied().unwrap_or(BUTTON_DISABLE);
        let mapped = target != BUTTON_DISABLE;
        let selected = source == self.selected;
        v_flex()
            .id(ElementId::NamedInteger("source".into(), source.into()))
            .role(Role::Button)
            .aria_label(source_name(source))
            .aria_toggled(if selected { Toggled::True } else { Toggled::False })
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .text_center()
            .gap_1()
            .p_2()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .bg(if selected { p.accent_soft } else { p.bg_card })
            .text_size(TEXT_SM)
            .text_color(if selected { p.accent_text } else { p.text_secondary })
            .cursor_pointer()
            .focus_visible(|style| style.border_color(p.focus))
            .when(!selected, |tile| tile.hover(|style| style.border_color(p.border_strong).bg(p.bg_subtle)))
            .on_click(cx.listener(move |this, _, _, cx| this.select(source, cx)))
            .child(name.into())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(mapped, |text| text.text_color(p.accent_text))
                    .child(if mapped { button_name(target) } else { "—".into() }),
            )
    }

    fn zones(&self, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let slot = self.selected - TOUCH_FIRST;
        let click = slot >= 4;
        let first = if click { TOUCH_FIRST + 4 } else { TOUCH_FIRST };
        let kinds = vec![Choice::new(TOUCH_FIRST, t!("remap.touch")), Choice::new(TOUCH_FIRST + 4, t!("remap.click"))];
        let choose = cx.processor(move |this: &mut Self, first, _, cx| this.select(first + slot % 4, cx));
        let mut row = |zones: [u8; 2]| {
            h_flex()
                .items_stretch()
                .gap_2()
                .children(zones.map(|zone| self.tile(first + zone, zone_name(zone), cx).min_h(px(100.))))
        };
        // The zones are numbered down the left column, then down the right one.
        let pad = v_flex().gap_2().child(row([0, 2])).child(row([1, 3]));
        extended()
            .child(segmented("touch-kind", &first, kinds, false, cx, choose))
            .child(centered_hint(if click { t!("remap.clickHint") } else { t!("remap.touchHint") }, cx))
            .child(
                div()
                    .w_full()
                    .max_w(px(390.))
                    .p_2()
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(p.border)
                    .bg(p.bg_inset)
                    .child(pad),
            )
            .child(centered_hint(t!("remap.mouseHint"), cx))
    }

    fn sticks(&self, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let direction = self.selected - STICK_FIRST;
        let first = if direction < 4 { STICK_FIRST } else { STICK_FIRST + 4 };
        let bit = 1 << direction;
        let threshold_at = STICK_THRESHOLD_OFFSET + usize::from(direction);
        let inactive = self.disabled || self.target() == BUTTON_DISABLE;
        let sticks =
            vec![Choice::new(STICK_FIRST, t!("remap.leftStick")), Choice::new(STICK_FIRST + 4, t!("remap.rightStick"))];
        let choose = cx.processor(move |this: &mut Self, first, _, cx| this.select(first + direction % 4, cx));
        let [up, down, left, right] = ["↑", "↓", "←", "→"].map(|arrow| div().text_size(TEXT_LG).child(arrow));
        let mut tile = |offset, arrow: Div| {
            // The arrow stands for the name, which the tile already has for a screen reader.
            self.tile(first + offset, "", cx).min_h(px(58.)).child(arrow.absolute().top(px(6.)))
        };
        let (up, down, left, right) = (tile(0, up), tile(1, down), tile(2, left), tile(3, right));
        let gap = || div().flex_1();
        let row = || h_flex().items_stretch().gap_2();
        let knob = div().size(px(54.)).rounded_full().border_1().border_color(p.border).bg(p.bg_inset);
        let knob = h_flex().flex_1().items_center().justify_center().child(knob);
        let compass = v_flex()
            .w_full()
            .max_w(px(390.))
            .gap_2()
            .child(row().child(gap()).child(up).child(gap()))
            .child(row().child(left).child(knob).child(right))
            .child(row().child(gap()).child(down).child(gap()));

        let threshold = RangeField::new(
            ElementId::NamedInteger("threshold".into(), self.selected.into()),
            t!("remap.threshold"),
            self.full[threshold_at].into(),
            10.0..=100.0,
            1.,
            cx.processor(move |this: &mut Self, value: f32, _, cx| {
                this.edit_stick(|table| table[threshold_at] = value.round() as u8, cx)
            }),
        )
        .unit("%")
        .disabled(inactive);
        let modes = [Segment::new(false, t!("remap.pulse")), Segment::new(true, t!("remap.hold"))];
        let set_hold = cx.processor(move |this: &mut Self, hold, _, cx| {
            this.edit_stick(
                |table| if hold { table[STICK_HOLD_MASK] |= bit } else { table[STICK_HOLD_MASK] &= !bit },
                cx,
            )
        });
        let hold = self.full[STICK_HOLD_MASK] & bit != 0;
        extended()
            .child(segmented("stick", &first, sticks, false, cx, choose))
            .child(centered_hint(t!("remap.stickHint"), cx))
            .child(compass)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(340.))
                    .gap_2()
                    .child(div().text_size(TEXT_SM).font_weight(FontWeight::MEDIUM).child(t!("remap.threshold")))
                    .child(threshold)
                    .child(segmented_block("output-mode", hold, modes, inactive, cx, set_hold)),
            )
    }

    // ---------- What the selected source sends ----------

    fn inspector(&self, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let target = self.target();
        let original = default_target(self.selected);
        let sends = if target == self.selected {
            t!("remap.sendsItself")
        } else if target == BUTTON_DISABLE {
            t!("remap.sendsNothing")
        } else {
            t!("remap.sends", button = button_name(target))
        };
        let reset = Button::new("reset-button")
            .ghost()
            .small()
            .icon(icon("rotate-ccw"))
            .label(t!("remap.resetButton"))
            .disabled(self.disabled || target == original)
            .on_click(cx.listener(move |this, _, _, cx| this.map(this.selected, original, cx)));
        card(cx)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(300.))
            .gap_4()
            .p_4()
            .child(
                v_flex().child(eyebrow(t!("remap.selected"), cx)).child(heading(source_name(self.selected))).child(
                    hint(sends, cx).mt(px(2.)).when(target != original, |text| {
                        text.text_color(p.accent_text).font_weight(FontWeight::MEDIUM)
                    }),
                ),
            )
            .child(self.targets(target, original, cx))
            .child(h_flex().child(reset))
    }

    /// All targets as one radio group: the arrow keys choose, Home and End jump.
    fn targets(&self, target: u8, original: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let groups: Vec<_> = target_groups(self.model).collect();
        let order: Vec<u8> = groups.iter().flat_map(|group| group.targets).copied().collect();
        let reachable = if order.contains(&target) { target } else { original };
        let item = |button: u8, cx: &mut Context<Self>| {
            let checked = button == target;
            let name = button_name(button);
            let name: SharedString =
                if button == original { format!("{name} · {}", t!("remap.default")).into() } else { name.into() };
            let focus = self.target_focus[usize::from(button)].clone().tab_stop(button == reachable && !self.disabled);
            h_flex()
                .id(ElementId::NamedInteger("target".into(), button.into()))
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_toggled(if checked { Toggled::True } else { Toggled::False })
                .track_focus(&focus)
                .min_w(px(34.))
                .h(px(28.))
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(if checked { p.accent } else { p.border_control })
                .when(button == original && !checked, |item| item.border_dashed().border_color(p.border_control_bottom))
                .bg(if checked { p.accent } else { p.bg_card })
                .text_size(TEXT_SM)
                .text_color(if checked { p.text_on_accent } else { p.text })
                .when(checked, |item| item.font_weight(FontWeight::SEMIBOLD))
                .focus_visible(|style| style.border_2().border_color(p.focus))
                .tooltip(tooltip(name))
                .when(self.disabled, |item| item.opacity(0.45))
                .when(!self.disabled, |item| {
                    item.cursor_pointer()
                        .when(!checked, |item| item.hover(|style| style.bg(p.bg_subtle)))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(button, cx)))
                })
        };
        let groups = groups.iter().map(|group| {
            let items = if group.targets[0] == 0 {
                // Laid out like the pad.
                v_flex().gap_1().children(
                    [[Some(7), Some(0), Some(1)], [Some(6), None, Some(2)], [Some(5), Some(4), Some(3)]].map(|row| {
                        h_flex().gap_1().children(row.map(|cell| match cell {
                            Some(button) => item(button, cx).w(px(34.)).child(dpad_arrow(button)).into_any_element(),
                            None => div().w(px(34.)).into_any_element(),
                        }))
                    }),
                )
            } else {
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(group.targets.iter().map(|&button| item(button, cx).px_2().child(button_name(button))))
            };
            let label = div()
                .text_size(TEXT_XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_tertiary)
                .child(t!(group.label));
            v_flex().gap(px(6.)).child(label).child(items)
        });
        let groups: Vec<_> = groups.collect();
        v_flex()
            .id("targets")
            .role(Role::RadioGroup)
            .aria_label(t!("remap.sendsLabel", button = source_name(self.selected)))
            .gap_3()
            .children(groups)
            .when(!self.disabled, |list| {
                list.on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let index = order.iter().position(|&button| button == this.target()).unwrap_or_default();
                    if let Some(next) = step(event, index, order.len()) {
                        this.target_focus[usize::from(order[next])].focus(window, cx);
                        this.choose(order[next], cx);
                        cx.stop_propagation();
                    }
                }))
            })
    }

    // ---------- What is changed ----------

    fn changes(&self, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let changes = changed_mappings(&self.full);
        let badge = h_flex()
            .justify_center()
            .min_w(px(20.))
            .h(px(20.))
            .px(px(6.))
            .rounded_full()
            .bg(p.bg_inset)
            .text_size(TEXT_XS)
            .text_color(p.text_secondary)
            .child(changes.len().to_string());
        let reset = Button::new("reset-all")
            .ghost()
            .small()
            .icon(icon("rotate-ccw"))
            .label(t!("remap.resetAll"))
            .disabled(self.disabled || changes.is_empty())
            .on_click(cx.listener(|this, _, _, cx| cx.emit(RemapChanged(identity_remap(this.full.len())))));
        let title = h_flex().gap_2().font_weight(FontWeight::SEMIBOLD).child(t!("remap.changedTitle")).child(badge);
        let list = if changes.is_empty() {
            div().text_color(p.text_secondary).child(t!("remap.noChanges"))
        } else {
            h_flex().flex_wrap().gap_2().children(changes.into_iter().map(|mapping| self.mapping(mapping, cx)))
        };
        card(cx).px_5().py_4().child(h_flex().justify_between().mb_3().child(title).child(reset)).child(list)
    }

    fn mapping(&self, Mapping { source, target }: Mapping, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let name = source_name(source);
        let sent = if target == BUTTON_DISABLE { t!("remap.nothing") } else { button_name(target) };
        let reset = t!("remap.resetOne", button = name);
        let part = |id: &'static str| {
            h_flex()
                .id(ElementId::NamedInteger(id.into(), source.into()))
                .role(Role::Button)
                .tab_index(0)
                .h(px(28.))
                .focus_visible(|style| style.bg(p.accent_soft_strong))
        };
        h_flex()
            .overflow_hidden()
            .rounded_full()
            .border_1()
            .border_color(if source == self.selected { p.accent } else { p.border })
            .bg(p.bg_subtle)
            .text_size(TEXT_SM)
            .child(
                part("mapping")
                    .aria_label(format!("{name} → {sent}"))
                    .gap(px(6.))
                    .pl_3()
                    .pr_1()
                    .cursor_pointer()
                    .hover(|style| style.bg(p.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(source, cx)))
                    .child(name)
                    .child(icon_sized("arrow-right", 13.).text_color(p.text_tertiary))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(sent)),
            )
            .child(
                part("mapping-reset")
                    .aria_label(reset.clone())
                    .tooltip(tooltip(reset))
                    .tab_stop(!self.disabled)
                    .w(px(28.))
                    .justify_center()
                    .text_color(p.text_secondary)
                    .when(!self.disabled, |button| {
                        button
                            .cursor_pointer()
                            .hover(|style| style.bg(p.bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.map(source, default_target(source), cx)))
                    })
                    .child(icon_sized("x", 13.)),
            )
    }
}

impl Render for RemapEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_4()
            .child(h_flex().items_stretch().gap_4().child(self.stage(cx)).child(self.inspector(cx)))
            .child(self.changes(cx))
    }
}

/// The column with touchpad zones or stick directions.
fn extended() -> Div {
    v_flex().items_center().gap_4().py_3()
}

fn centered_hint(text: impl Into<SharedString>, cx: &App) -> Div {
    hint(text, cx).text_center()
}

fn dpad_arrow(direction: u8) -> &'static str {
    ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"][usize::from(direction % 8)]
}

fn zone_name(zone: u8) -> Text {
    match zone {
        0 => t!("remap.topLeft"),
        1 => t!("remap.bottomLeft"),
        2 => t!("remap.topRight"),
        _ => t!("remap.bottomRight"),
    }
}

fn source_name(source: u8) -> Text {
    if is_touch_source(source) {
        let slot = source - TOUCH_FIRST;
        let kind = if slot < 4 { t!("remap.touch") } else { t!("remap.click") };
        format!("{kind} · {}", zone_name(slot % 4)).into()
    } else if is_stick_source(source) {
        button_name(STICK_TRIGGER_FIRST + source - STICK_FIRST)
    } else {
        button_name(source)
    }
}

/// The owner's table with one more mapping. Editing a button alone does not
/// store the sections it inherits; editing one of those does.
fn with_mapping(table: &[u8], full: &[u8], source: u8, target: u8) -> Vec<u8> {
    let mut next = if usize::from(source) < table.len() {
        table.to_vec()
    } else {
        let end = if is_touch_source(source) { TOUCHPAD_REMAP_SIZE } else { REMAP_REPORT_SIZE };
        full[..end.min(full.len())].to_vec()
    };
    set_mapping(&mut next, source, target);
    next
}

/// Where a button can be clicked: left, top, width and height in % of the
/// drawing. The arms of the d-pad share the square between them, each as a
/// second area.
fn areas(spot: &Hotspot, model: Model) -> Vec<[f32; 4]> {
    // Sizes are in % of the width, except for the touchpad.
    let height = aspect(model);
    let around = |width: f32, height: f32| vec![[spot.x - width / 2., spot.y - height / 2., width, height]];
    match spot.shape {
        HotspotShape::Round => around(6.4, 6.4 * height),
        HotspotShape::Compact => around(5.5, 5.5 * height),
        HotspotShape::Wide => around(8., 6. * height),
        HotspotShape::Ps => around(8.2, 6.3 * height),
        HotspotShape::Mute => around(9.5, 4.5 * height),
        HotspotShape::Paddle => around(11., 10. * height),
        HotspotShape::Touchpad => match model {
            Model::DualSense => around(44., 29.),
            Model::DualSenseEdge => around(36.2, 24.7),
        },
        HotspotShape::Dpad { span, arm } => {
            let (near, far, middle) = (arm, 100. - arm, 100. - 2. * arm);
            // Left, top, right and bottom in % of the square.
            let areas: &[[f32; 4]] = match spot.source {
                0 => &[[near, 0., far, near], [near + middle / 4., near, far - middle / 4., 50.]],
                1 => &[[far, 0., 100., near]],
                2 => &[[far, near, 100., far], [far - middle / 4., near, far, far]],
                3 => &[[far, far, 100., 100.]],
                4 => &[[near, far, far, 100.], [near + middle / 4., 50., far - middle / 4., far]],
                5 => &[[0., far, near, 100.]],
                6 => &[[0., near, near, far], [near, near, near + middle / 4., far]],
                _ => &[[0., 0., near, near]],
            };
            let x = |at: f32| spot.x + (at - 50.) / 100. * span;
            let y = |at: f32| spot.y + (at - 50.) / 100. * span * height;
            areas.iter().map(|&[l, t, r, b]| [x(l), y(t), x(r) - x(l), y(b) - y(t)]).collect()
        }
    }
}

/// The centre of the dot that marks a changed button.
fn dot_position(spot: &Hotspot, model: Model) -> (f32, f32) {
    if let HotspotShape::Dpad { span, .. } = spot.shape {
        let (x, y) = [(50., 0.), (85., 15.), (100., 50.), (85., 85.), (50., 100.), (15., 85.), (0., 50.), (15., 15.)]
            [usize::from(spot.source % 8)];
        return (spot.x + (x - 50.) / 100. * span, spot.y + (y - 50.) / 100. * span * aspect(model));
    }
    let [left, top, width, _] = areas(spot, model)[0];
    (left + width, top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_edit_does_not_store_inherited_sections() {
        let old = identity_remap(BUTTON_REMAP_COUNT);
        let mut global = identity_remap(REMAP_REPORT_SIZE);
        global[30] = 9;
        global[40] = 8;
        let full = inherit_remap(&old, &global);

        let button = with_mapping(&old, &full, 12, 13);
        assert_eq!((button.len(), button[12]), (28, 13));
        let zone = with_mapping(&old, &full, 28, 12);
        assert_eq!((zone.len(), zone[28], zone[30]), (37, 12, 9));
        let stick = with_mapping(&old, &full, 37, 12);
        assert_eq!((stick.len(), stick[37], stick[30], stick[40]), (55, 12, 9, 8));
    }

    #[test]
    fn every_source_has_its_own_name() {
        let mut names: Vec<_> = (0..45).filter(|source| ![27, 36].contains(source)).map(source_name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 43);
        assert_eq!((source_name(28), source_name(35)), ("Touch · Top left".into(), "Click · Bottom right".into()));
        assert_eq!(source_name(37), "Left stick up");
    }

    #[test]
    fn a_click_on_the_dpad_has_exactly_one_direction() {
        for model in [Model::DualSense, Model::DualSenseEdge] {
            let pad: Vec<_> = hotspots(model).into_iter().filter(|spot| spot.source < 8).collect();
            let HotspotShape::Dpad { span, .. } = pad[0].shape else { panic!("no d-pad") };
            let at = |x: f32, y: f32| -> Vec<u8> {
                let (x, y) = (pad[0].x + x * span / 2., pad[0].y + y * span / 2. * aspect(model));
                let hit = |[left, top, width, height]: [f32; 4]| {
                    (left..left + width).contains(&x) && (top..top + height).contains(&y)
                };
                pad.iter().filter(|spot| areas(spot, model).into_iter().any(hit)).map(|spot| spot.source).collect()
            };
            for (x, y) in (0..400).map(|i| ((i % 20) as f32 / 10.1 - 0.94, (i / 20) as f32 / 10.1 - 0.94)) {
                assert_eq!(at(x, y).len(), 1, "{model:?} {x} {y}");
            }
            let around =
                [(0., -0.9), (0.9, -0.9), (0.9, 0.), (0.9, 0.9), (0., 0.9), (-0.9, 0.9), (-0.9, 0.), (-0.9, -0.9)];
            for (direction, (x, y)) in (0..).zip(around) {
                assert_eq!(at(x, y), [direction]);
                assert_eq!(at(x / 6., y / 6.).len(), 1);
            }
            assert_eq!((at(0., -0.1), at(0.25, 0.), at(0., 0.1), at(-0.25, 0.)), (vec![0], vec![2], vec![4], vec![6]));
        }
    }

    #[test]
    fn buttons_stay_on_the_drawing_and_apart() {
        for model in [Model::DualSense, Model::DualSenseEdge] {
            let all: Vec<_> = hotspots(model).iter().map(|spot| (spot.source, areas(spot, model)[0])).collect();
            for &(source, [left, top, width, height]) in &all {
                assert!(left >= 0. && top >= 0. && left + width <= 100. && top + height <= 100., "{model:?} {source}");
                let centre = (left + width / 2., top + height / 2.);
                let over = |[left, top, width, height]: [f32; 4]| {
                    (left..left + width).contains(&centre.0) && (top..top + height).contains(&centre.1)
                };
                assert_eq!(all.iter().filter(|(_, area)| over(*area)).count(), 1, "{model:?} {source}");
            }
        }
    }
}
