//! The building blocks every page uses. Small functions returning elements;
//! controls are controlled: the caller owns the value and re-renders.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, ClickEvent, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Window,
};
use rust_i18n::t;

use super::theme::*;

/// A Lucide icon from `assets/icons`, by file name.
pub fn icon(name: &str) -> Icon {
    Icon::empty().path(format!("ds5/icons/{name}.svg"))
}

pub fn icon_sized(name: &str, size: f32) -> Icon {
    icon(name).size(px(size)).flex_none()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Success,
    Warning,
    Danger,
    Neutral,
}

impl Tone {
    pub fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Info => p.accent_text,
            Self::Success => p.success,
            Self::Warning => p.warning,
            Self::Danger => p.danger,
            Self::Neutral => p.text_secondary,
        }
    }

    pub fn soft(self, p: &Palette) -> Hsla {
        match self {
            Self::Info => p.accent_soft,
            Self::Success => p.success_soft,
            Self::Warning => p.warning_soft,
            Self::Danger => p.danger_soft,
            Self::Neutral => p.bg_inset,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Info | Self::Neutral => "info",
            Self::Success => "check-circle-2",
            Self::Warning => "alert-triangle",
            Self::Danger => "octagon-alert",
        }
    }
}

/// The surface content sits on.
pub fn card(cx: &App) -> Div {
    let p = cx.palette();
    div().rounded(RADIUS_LG).border_1().border_color(p.border).bg(p.bg_card)
}

// ---------- Page ----------

/// A page: header, body, and a footer that stays at the bottom of the window.
#[derive(IntoElement)]
pub struct Page {
    title: SharedString,
    key: Option<SharedString>,
    description: Option<SharedString>,
    leading: Option<AnyElement>,
    actions: Option<AnyElement>,
    footer: Option<AnyElement>,
    wide: bool,
    children: Vec<AnyElement>,
}

impl Page {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            key: None,
            description: None,
            leading: None,
            actions: None,
            footer: None,
            wide: false,
            children: Vec::new(),
        }
    }

    /// Keeps the scroll position while the title of the same page changes.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Above the title, e.g. a way back to a list.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    /// On the right of the header.
    pub fn actions(mut self, element: impl IntoElement) -> Self {
        self.actions = Some(element.into_any_element());
        self
    }

    pub fn footer(mut self, element: Option<impl IntoElement>) -> Self {
        self.footer = element.map(|element| element.into_any_element());
        self
    }

    /// The wider column of the editors.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Page {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let width = if self.wide { CONTENT_WIDE } else { CONTENT_WIDTH };
        let id = ElementId::Name(self.key.unwrap_or_else(|| self.title.clone()));
        let column = || v_flex().w_full().max_w(width).mx_auto().px_8();
        v_flex()
            .size_full()
            .min_h_0()
            .child(
                // Keyed by title: another page starts at the top again.
                div().id(id).flex_1().min_h_0().overflow_y_scroll().child(
                    column()
                        .pt_2()
                        .pb_6()
                        .gap_6()
                        .child(
                            h_flex()
                                .items_end()
                                .gap_4()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .children(self.leading)
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .text_size(TEXT_2XL)
                                                .line_height(px(33.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(self.title),
                                        )
                                        .children(self.description.map(|text| {
                                            div().max_w(px(640.)).text_color(p.text_secondary).child(text)
                                        })),
                                )
                                .children(self.actions),
                        )
                        .children(self.children),
                ),
            )
            .children(self.footer.map(|footer| column().pb_4().child(footer)))
    }
}

// ---------- Groups and rows ----------

/// A titled card. Setting rows inside are separated by hairlines.
#[derive(IntoElement)]
pub struct Group {
    title: Option<SharedString>,
    description: Option<SharedString>,
    icon: Option<&'static str>,
    actions: Option<AnyElement>,
    flush: bool,
    bare: bool,
    children: Vec<AnyElement>,
}

impl Group {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self { title: Some(title.into()), ..Self::untitled() }
    }

    pub fn untitled() -> Self {
        Self {
            title: None,
            description: None,
            icon: None,
            actions: None,
            flush: false,
            bare: false,
            children: Vec::new(),
        }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn actions(mut self, element: impl IntoElement) -> Self {
        self.actions = Some(element.into_any_element());
        self
    }

    /// For setting rows, which bring their own padding.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// No card: the content brings its own.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
}

impl ParentElement for Group {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Group {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let header = self.title.map(|title| {
            h_flex()
                .items_center()
                .gap_3()
                .children(self.icon.map(|name| icon_sized(name, 16.).text_color(p.text_secondary)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(TEXT_LG).font_weight(FontWeight::SEMIBOLD).child(title))
                        .children(
                            self.description
                                .map(|text| div().text_size(TEXT_SM).text_color(p.text_secondary).child(text)),
                        ),
                )
                .children(self.actions)
        });
        let body = if self.bare {
            v_flex().gap_3().children(self.children)
        } else if self.flush {
            let last = self.children.len().saturating_sub(1);
            card(cx).flex().flex_col().overflow_hidden().children(self.children.into_iter().enumerate().map(
                |(index, row)| div().when(index < last, |row| row.border_b_1().border_color(p.border)).child(row),
            ))
        } else {
            card(cx).flex().flex_col().gap_3().p_4().children(self.children)
        };
        v_flex().gap_3().children(header).child(body)
    }
}

/// Label and description on the left, a control on the right.
#[derive(IntoElement)]
pub struct SettingRow {
    id: SharedString,
    label: SharedString,
    description: Option<AnyElement>,
    details: Option<AnyElement>,
    tags: Vec<AnyElement>,
    control: Option<AnyElement>,
    stacked: bool,
    changed: bool,
    disabled: bool,
    children: Vec<AnyElement>,
}

impl SettingRow {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            details: None,
            tags: Vec::new(),
            control: None,
            stacked: false,
            changed: false,
            disabled: false,
            children: Vec::new(),
        }
    }

    /// One short line, always visible.
    pub fn description(mut self, text: impl IntoElement) -> Self {
        self.description = Some(text.into_any_element());
        self
    }

    /// A longer explanation behind "Learn more".
    pub fn details(mut self, content: impl IntoElement) -> Self {
        self.details = Some(content.into_any_element());
        self
    }

    /// A small tag after the label.
    pub fn tag(mut self, tag: impl IntoElement) -> Self {
        self.tags.push(tag.into_any_element());
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// The control goes under the text, at full width.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// The value differs from what the dongle holds.
    pub fn changed(mut self, changed: bool) -> Self {
        self.changed = changed;
        self
    }

    /// Greys out the text. The control has its own switch.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Extra content under the row, such as a notice.
impl ParentElement for SettingRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let open = window.use_keyed_state(ElementId::Name(format!("{}-details", self.id).into()), cx, |_, _| false);
        let expanded = *open.read(cx);
        let more = self.details.is_some().then(|| {
            let label = if expanded { t!("common.showLess") } else { t!("common.learnMore") };
            let chevron = icon_sized("chevron-down", 12.);
            h_flex()
                .id(ElementId::Name(format!("{}-more", self.id).into()))
                .gap_1()
                .items_center()
                .text_color(p.accent_text)
                .cursor_pointer()
                .child(label)
                .child(if expanded { chevron.rotate(gpui_kit::radians(std::f32::consts::PI)) } else { chevron })
                .on_click(move |_, _, cx| open.update(cx, |open, cx| (*open = !*open, cx.notify()).1))
        });
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .when(self.disabled, |text| text.opacity(0.5))
            .child(
                h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child(self.label))
                    .when(self.changed, |row| row.child(div().size(px(7.)).rounded_full().bg(p.accent)))
                    .children(self.tags),
            )
            .children(
                self.description.map(|text| div().text_size(TEXT_SM).text_color(p.text_secondary).child(text)),
            )
            .children(more.map(|more| div().flex().text_size(TEXT_SM).child(more)));
        let main = if self.stacked {
            v_flex().gap_3().child(text).children(self.control)
        } else {
            h_flex().items_center().gap_6().child(text).children(self.control.map(|c| div().flex_none().child(c)))
        };
        v_flex()
            .px_4()
            .py_3()
            .gap_3()
            .child(main)
            .children(self.details.filter(|_| expanded).map(|details| {
                div()
                    .max_w(px(640.))
                    .rounded(RADIUS_MD)
                    .bg(p.bg_subtle)
                    .p_3()
                    .text_size(TEXT_SM)
                    .text_color(p.text_secondary)
                    .child(details)
            }))
            .children(self.children)
    }
}

// ---------- Messages ----------

/// An inline message inside a page. Actions sit beside the text.
#[derive(IntoElement)]
pub struct Notice {
    tone: Tone,
    title: Option<SharedString>,
    icon: Option<&'static str>,
    actions: Vec<AnyElement>,
    dismiss: Option<Button>,
    children: Vec<AnyElement>,
}

impl Notice {
    pub fn new(tone: Tone) -> Self {
        Self { tone, title: None, icon: None, actions: Vec::new(), dismiss: None, children: Vec::new() }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn on_dismiss(
        mut self,
        id: impl Into<ElementId>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.dismiss = Some(icon_button(id, "x", t!("common.dismissWarning")).xsmall().on_click(handler));
        self
    }
}

impl ParentElement for Notice {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        h_flex()
            .items_start()
            .gap_3()
            .p_3()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(p.border)
            .bg(self.tone.soft(&p))
            .children(self.dismiss)
            .child(
                div()
                    .pt(px(2.))
                    .child(icon_sized(self.icon.unwrap_or(self.tone.icon()), 16.).text_color(self.tone.color(&p))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .children(self.title.map(|title| div().font_weight(FontWeight::SEMIBOLD).child(title)))
                    .children((!self.children.is_empty()).then(|| {
                        v_flex().gap_1().text_size(TEXT_SM).text_color(p.text_secondary).children(self.children)
                    })),
            )
            .children((!self.actions.is_empty()).then(|| h_flex().flex_none().gap_2().children(self.actions)))
    }
}

pub fn tag(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    tag_frame(tone, cx).child(text.into())
}

/// A tag with an icon before its text.
pub fn icon_tag(tone: Tone, name: &str, text: impl Into<SharedString>, cx: &App) -> Div {
    tag_frame(tone, cx).flex().items_center().gap_1().child(icon_sized(name, 11.)).child(text.into())
}

fn tag_frame(tone: Tone, cx: &App) -> Div {
    let p = cx.palette();
    div()
        .flex_none()
        .rounded(px(4.))
        .px(px(6.))
        .py(px(1.))
        .bg(tone.soft(&p))
        .text_size(TEXT_XS)
        .font_weight(FontWeight::MEDIUM)
        .text_color(tone.color(&p))
}

/// Nothing to list yet.
pub fn empty(icon_name: &str, title: impl Into<SharedString>, body: impl Into<SharedString>, cx: &App) -> Div {
    let p = cx.palette();
    v_flex()
        .items_center()
        .gap_2()
        .py_10()
        .px_6()
        .text_center()
        .child(icon_sized(icon_name, 28.).text_color(p.text_tertiary))
        .child(div().text_size(TEXT_LG).font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .child(div().max_w(px(460.)).text_color(p.text_secondary).child(body.into()))
}

// ---------- Controls ----------

/// The standard button. `Button::new(..)` with `.primary()`, `.danger()` or
/// `.ghost()` gives the other kinds.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).outline()
}

pub fn primary_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).primary()
}

/// A borderless button with only an icon. The label is its tooltip and what a
/// screen reader says.
pub fn icon_button(id: impl Into<ElementId>, name: &str, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id).ghost().icon(icon(name)).tooltip(label.clone()).accessibility_label(label)
}

pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Switch {
    Switch::new(id)
        .checked(checked)
        .disabled(disabled)
        .accessibility_label(label)
        .on_change(move |value, window, cx| on_change(*value, window, cx))
}

/// Shared change handler of a control with several parts.
pub type OnChange<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct Choice<T> {
    pub value: T,
    pub label: SharedString,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self { value, label: label.into() }
    }
}

/// One of a few options, all visible.
pub fn segmented<T: Clone + PartialEq + 'static>(
    id: impl Into<SharedString>,
    value: &T,
    choices: Vec<Choice<T>>,
    disabled: bool,
    cx: &App,
    on_change: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let p = cx.palette();
    let id = id.into();
    let on_change: OnChange<T> = Rc::new(on_change);
    h_flex()
        .p(px(2.))
        .gap(px(2.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(p.border)
        .bg(p.bg_inset)
        .when(disabled, |row| row.opacity(0.6))
        .children(choices.into_iter().enumerate().map(|(index, choice)| {
            let selected = choice.value == *value;
            let on_change = on_change.clone();
            h_flex()
                .id(ElementId::NamedInteger(id.clone(), index as u64))
                .role(gpui_kit::Role::RadioButton)
                .aria_label(choice.label.clone())
                .aria_selected(selected)
                .tab_index(0)
                .h(px(26.))
                .px_3()
                .items_center()
                .justify_center()
                .rounded(RADIUS_SM)
                .text_color(if selected { p.text } else { p.text_secondary })
                .focus_visible(|style| style.border_1().border_color(p.focus))
                .when(selected, |item| item.bg(p.segment).font_weight(FontWeight::SEMIBOLD).shadow_xs())
                .when(!disabled && !selected, |item| {
                    item.hover(|style| style.bg(p.bg_hover).text_color(p.text))
                        .on_click(move |_, window, cx| on_change(choice.value.clone(), window, cx))
                })
                .child(choice.label)
        }))
}

/// One of many options, in a menu. `placeholder` shows while nothing matches.
pub fn select<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    value: Option<&T>,
    choices: Vec<Choice<T>>,
    placeholder: impl Into<SharedString>,
    disabled: bool,
    on_change: impl Fn(T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let current = value.and_then(|value| choices.iter().find(|choice| choice.value == *value));
    let label = current.map_or_else(|| placeholder.into(), |choice| choice.label.clone());
    let selected = value.cloned();
    let on_change: OnChange<T> = Rc::new(on_change);
    let button = Button::new(id).label(label).outline().dropdown_caret(true).disabled(disabled);
    button.min_w(px(160.)).justify_between().dropdown_menu(move |menu, _, _| {
        choices.iter().fold(menu.scrollable(choices.len() > 10).max_h(px(320.)), |menu, choice| {
            let on_change = on_change.clone();
            let value = choice.value.clone();
            menu.item(
                PopupMenuItem::new(choice.label.clone())
                    .checked(selected.as_ref() == Some(&choice.value))
                    .on_click(move |_, window, cx| on_change(value.clone(), window, cx)),
            )
        })
    })
}

/// A slider with an exact number box; both edit the same value.
#[derive(IntoElement)]
pub struct RangeField {
    id: ElementId,
    label: SharedString,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    digits: usize,
    unit: Option<SharedString>,
    note: Option<SharedString>,
    disabled: bool,
    on_change: OnChange<f32>,
}

struct RangeState {
    slider: Entity<SliderState>,
    input: Entity<InputState>,
    value: f32,
    editing: bool,
    on_change: OnChange<f32>,
    _subscriptions: [Subscription; 2],
}

impl RangeField {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: f32,
        range: std::ops::RangeInclusive<f32>,
        step: f32,
        on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            min: *range.start(),
            max: *range.end(),
            step,
            digits: 0,
            unit: None,
            note: None,
            disabled: false,
            on_change: Rc::new(on_change),
        }
    }

    /// Decimals in the number box.
    pub fn digits(mut self, digits: usize) -> Self {
        self.digits = digits;
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Text under the slider for a value with a special meaning.
    pub fn note(mut self, note: Option<impl Into<SharedString>>) -> Self {
        self.note = note.map(Into::into);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The nearest step inside the range.
fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let steps = ((value.clamp(min, max) - min) / step).round();
    ((min + steps * step) * 1000.).round() / 1000.
}

impl RenderOnce for RangeField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let Self { min, max, step, digits, value, .. } = self;
        let initial = self.on_change.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            let slider = cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value));
            let input = cx.new(|cx| InputState::new(window, cx).default_value(format!("{value:.digits$}")));
            let commit = move |this: &mut RangeState, window: &mut Window, cx: &mut gpui_kit::Context<RangeState>| {
                this.editing = false;
                let typed = this.input.read(cx).value().trim().replace(',', ".").parse::<f32>().ok();
                let next = typed.filter(|v| v.is_finite()).map_or(this.value, |v| snap(v, min, max, step));
                this.input.update(cx, |input, cx| input.set_value(format!("{next:.digits$}"), window, cx));
                if (next - this.value).abs() > f32::EPSILON {
                    this.on_change.clone()(next, window, cx);
                }
            };
            let subscriptions = [
                cx.subscribe_in(&slider, window, move |this: &mut RangeState, _, event, window, cx| {
                    if let SliderEvent::Change(next) = event {
                        let next = snap(next.start(), min, max, step);
                        if (next - this.value).abs() > f32::EPSILON {
                            this.on_change.clone()(next, window, cx);
                        }
                    }
                }),
                cx.subscribe_in(&input, window, move |this: &mut RangeState, _, event, window, cx| match event {
                    InputEvent::Focus => this.editing = true,
                    InputEvent::Blur | InputEvent::PressEnter { .. } => commit(this, window, cx),
                    InputEvent::Change => {}
                }),
            ];
            RangeState { slider, input, value, editing: false, on_change: initial, _subscriptions: subscriptions }
        });
        // The caller owns the value: follow it, except under the user's cursor.
        state.update(cx, |state, cx| {
            state.on_change = self.on_change;
            if (state.value - value).abs() > f32::EPSILON {
                state.value = value;
                state.slider.update(cx, |slider, cx| {
                    if (slider.value().start() - value).abs() > f32::EPSILON {
                        slider.set_value(value, window, cx);
                    }
                });
                if !state.editing {
                    state.input.update(cx, |input, cx| input.set_value(format!("{value:.digits$}"), window, cx));
                }
            }
        });
        let (slider, input) = {
            let state = state.read(cx);
            (state.slider.clone(), state.input.clone())
        };
        v_flex()
            .w(px(300.))
            .gap(px(2.))
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div().flex_1().child(
                            Slider::new(&slider)
                                .horizontal()
                                .disabled(self.disabled)
                                .accessibility_label(self.label.clone()),
                        ),
                    )
                    .child(
                        div().w(px(84.)).flex_none().child(
                            Input::new(&input)
                                .small()
                                .disabled(self.disabled)
                                .when_some(self.unit, |input, unit| {
                                    input.suffix(div().text_size(TEXT_SM).text_color(p.text_tertiary).child(unit))
                                }),
                        ),
                    ),
            )
            .children(self.note.map(|note| div().text_size(TEXT_XS).text_color(p.text_tertiary).child(note)))
    }
}

/// Opens in the default browser.
pub fn external_link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    url: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    let p = cx.palette();
    let url = url.into();
    h_flex()
        .id(id)
        .gap_1()
        .items_center()
        .cursor_pointer()
        .text_color(p.accent_text)
        .hover(|style| style.underline())
        .on_click(move |_, _, cx| cx.open_url(&url))
        .child(label.into())
}

#[cfg(test)]
mod tests {
    use super::snap;

    #[test]
    fn typed_values_snap_to_a_step_in_range() {
        assert_eq!(snap(33.4, 0., 100., 5.), 35.);
        assert_eq!(snap(-4., 0., 100., 5.), 0.);
        assert_eq!(snap(9., 1., 2., 0.05), 2.);
        assert_eq!(snap(1.23, 1., 2., 0.05), 1.25);
    }
}
