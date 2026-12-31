//! Editors for the button table and the shortcut slots. They know nothing
//! about the dongle: a page or a game profile gives them a table and gets the
//! edited one back.

pub mod remap;
pub mod shortcuts;

use std::rc::Rc;

use gpui_kit::component::searchable_list::{SearchableListDelegate, SearchableListItem};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, IndexPath};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, relative, AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Toggled, Window,
};

use super::kit::{icon_sized, OnChange};
use super::state::{AppState, Phase};
use super::theme::*;
use crate::model::input::{Capture, CAPTURE_WINDOW};

/// "Press it on the controller", one capture at a time. The editor polls it
/// whenever the shared state changes, and stops it when it goes away.
struct Recorder {
    state: Entity<AppState>,
    running: Option<(Capture, Task<()>)>,
}

impl Recorder {
    fn new(state: Entity<AppState>) -> Self {
        Self { state, running: None }
    }

    /// A controller is there to capture from.
    fn available(&self, cx: &App) -> bool {
        self.state.read(cx).session.phase == Phase::Ready
    }

    fn listening(&self) -> bool {
        self.running.is_some()
    }

    /// The buttons of this capture so far.
    fn captured(&self) -> &[u8] {
        self.running.as_ref().map_or(&[], |(capture, _)| capture.captured())
    }

    fn start<E: 'static>(
        &mut self,
        capture: Capture,
        cx: &mut Context<E>,
        on_timeout: impl FnOnce(&mut E, &mut Context<E>) + 'static,
    ) {
        self.stop(cx);
        self.state.update(cx, |state, cx| state.begin_capture(cx));
        let timeout = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CAPTURE_WINDOW).await;
            let _ = this.update(cx, |this, cx| {
                on_timeout(this, cx);
                cx.notify();
            });
        });
        self.running = Some((capture, timeout));
    }

    fn stop(&mut self, cx: &mut App) {
        if self.running.take().is_some() {
            self.state.update(cx, |state, _| state.end_capture());
        }
    }

    /// Takes the buttons held right now. Returns the capture once it is complete.
    fn poll(&mut self, cx: &mut App) -> Option<Vec<u8>> {
        let (capture, _) = self.running.as_mut()?;
        let session = &self.state.read(cx).session;
        let done = if session.phase == Phase::Ready { Some(capture.update(&session.pressed)?) } else { None };
        self.stop(cx);
        done
    }
}

/// Secondary text above a heading.
fn eyebrow(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(TEXT_SM).text_color(cx.palette().text_secondary).child(text.into())
}

fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(FONT_DISPLAY)
        .text_size(TEXT_XL)
        .line_height(px(28.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(TEXT_SM).line_height(px(18.)).text_color(cx.palette().text_secondary).child(text.into())
}

/// The value differs from what is stored.
fn changed_dot(cx: &App) -> Div {
    div().flex_none().size(px(7.)).rounded_full().bg(cx.palette().accent)
}

fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView + 'static {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// One option of a set, drawn as a box: a gesture or a modifier key. The
/// caller adds the role and what a click does.
fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.palette();
    let label = label.into();
    h_flex()
        .id(id)
        .aria_label(label.clone())
        .aria_toggled(if checked { Toggled::True } else { Toggled::False })
        .tab_index(0)
        .tab_stop(enabled)
        .min_w_0()
        .items_center()
        .justify_center()
        .text_center()
        .px(px(8.))
        .py(px(3.))
        .rounded(RADIUS_SM)
        .border_1()
        .border_color(if checked { p.accent } else { p.border_control })
        .bg(if checked { p.accent_soft } else { p.bg_card })
        .text_size(TEXT_SM)
        .line_height(px(16.))
        .text_color(if checked { p.accent_text } else { p.text })
        .when(checked, |item| item.font_weight(FontWeight::SEMIBOLD))
        .focus_visible(|style| style.border_color(p.focus).shadow_xs())
        .when(!enabled, |item| item.opacity(0.4))
        .when(enabled, |item| item.cursor_pointer())
        .when(enabled && !checked, |item| item.hover(|style| style.bg(p.bg_subtle)))
        .child(div().min_w_0().child(label))
}

struct Segment<T> {
    value: T,
    label: SharedString,
    icon: Option<&'static str>,
    /// Why it cannot be chosen right now.
    blocked: Option<SharedString>,
}

impl<T> Segment<T> {
    fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self { value, label: label.into(), icon: None, blocked: None }
    }
}

/// A segmented control over the full width. Its segments share the width and
/// wrap long labels.
fn segmented_block<T: Copy + PartialEq + 'static>(
    id: &'static str,
    value: T,
    segments: impl IntoIterator<Item = Segment<T>>,
    disabled: bool,
    cx: &App,
    on_change: impl Fn(T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = cx.palette();
    let on_change: OnChange<T> = Rc::new(on_change);
    h_flex()
        .w_full()
        .items_stretch()
        .p(px(2.))
        .gap(px(2.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(p.border)
        .bg(p.bg_inset)
        .when(disabled, |row| row.opacity(0.6))
        .children(segments.into_iter().enumerate().map(|(index, segment)| {
            let selected = segment.value == value;
            let enabled = !disabled && segment.blocked.is_none();
            let on_change = on_change.clone();
            h_flex()
                .id((id, index))
                .role(Role::RadioButton)
                .aria_label(segment.label.clone())
                .aria_selected(selected)
                .tab_index(0)
                .tab_stop(enabled)
                .flex_1()
                .min_w_0()
                .min_h(px(26.))
                .px_2()
                .py_1()
                .gap(px(6.))
                .items_center()
                .justify_center()
                .text_center()
                .line_height(px(18.))
                .rounded(RADIUS_SM)
                .text_color(if selected { p.text } else { p.text_secondary })
                .focus_visible(|style| style.border_1().border_color(p.focus))
                .when(selected, |item| item.bg(p.segment).font_weight(FontWeight::SEMIBOLD).shadow_xs())
                .when(!enabled && !disabled, |item| item.opacity(0.45))
                .when(enabled && !selected, |item| {
                    item.cursor_pointer()
                        .hover(|style| style.bg(p.bg_hover).text_color(p.text))
                        .on_click(move |_, window, cx| on_change(segment.value, window, cx))
                })
                .when_some(segment.blocked, |item, reason| item.tooltip(tooltip(reason)))
                .children(segment.icon.map(|name| icon_sized(name, 14.)))
                .child(div().min_w_0().child(segment.label))
        }))
}

/// A set of options with an optional title.
#[derive(Clone, PartialEq)]
struct OptionGroup {
    title: SharedString,
    options: Vec<(u16, SharedString)>,
}

/// One of many options, in a list with a search field.
#[derive(IntoElement)]
struct Picker {
    id: &'static str,
    label: SharedString,
    value: u16,
    groups: Vec<OptionGroup>,
    disabled: bool,
    invalid: bool,
    on_change: OnChange<u16>,
}

impl Picker {
    fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        value: u16,
        groups: Vec<OptionGroup>,
        on_change: impl Fn(u16, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id, label: label.into(), value, groups, disabled: false, invalid: false, on_change: Rc::new(on_change) }
    }

    fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    fn invalid(self, invalid: bool) -> Self {
        Self { invalid, ..self }
    }
}

#[derive(Clone)]
struct PickerItem(u16, SharedString);

impl SearchableListItem for PickerItem {
    type Value = u16;

    fn title(&self) -> SharedString {
        self.1.clone()
    }

    fn value(&self) -> &u16 {
        &self.0
    }
}

/// The options that match the search, in their groups.
struct PickerList {
    groups: Vec<OptionGroup>,
    shown: Vec<(SharedString, Vec<PickerItem>)>,
}

impl PickerList {
    fn new(groups: Vec<OptionGroup>) -> Self {
        let mut list = Self { groups, shown: Vec::new() };
        list.filter("");
        list
    }

    fn filter(&mut self, query: &str) {
        let shown = self.groups.iter().map(|group| {
            let items = group.options.iter().map(|(value, label)| PickerItem(*value, label.clone()));
            (group.title.clone(), items.filter(|item| item.matches(query)).collect::<Vec<_>>())
        });
        self.shown = shown.filter(|(_, items)| !items.is_empty()).collect();
    }
}

impl SearchableListDelegate for PickerList {
    type Item = PickerItem;

    fn sections_count(&self, _: &App) -> usize {
        self.shown.len()
    }

    fn render_section_header(&self, section: usize, _: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let (title, _) = self.shown.get(section).filter(|(title, _)| !title.is_empty())?;
        Some(hint(title.clone(), cx).px_2().py(px(4.)).into_any_element())
    }

    fn items_count(&self, section: usize) -> usize {
        self.shown.get(section).map_or(0, |(_, items)| items.len())
    }

    fn item(&self, ix: IndexPath) -> Option<&PickerItem> {
        self.shown.get(ix.section)?.1.get(ix.row)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        PickerItem: SearchableListItem<Value = V>,
        V: PartialEq,
    {
        self.shown.iter().enumerate().find_map(|(section, (_, items))| {
            let row = items.iter().position(|item| item.value() == value)?;
            Some(IndexPath::default().section(section).row(row))
        })
    }

    fn perform_search(&mut self, query: &str, _: &mut Window, _: &mut App) -> Task<()> {
        self.filter(query.trim());
        Task::ready(())
    }
}

struct PickerState {
    select: Entity<SelectState<PickerList>>,
    groups: Vec<OptionGroup>,
    on_change: OnChange<u16>,
    _subscription: Subscription,
}

impl RenderOnce for Picker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, label, value, groups, disabled, invalid, on_change } = self;
        let state = window.use_keyed_state(id, cx, |window, cx| {
            let list = PickerList::new(groups.clone());
            let selected = list.position(&value);
            let select = cx.new(|cx| SelectState::new(list, selected, window, cx).searchable(true));
            let subscription = cx.subscribe_in(&select, window, |this: &mut PickerState, _, event, window, cx| {
                let SelectEvent::Confirm(chosen) = event;
                if let Some(chosen) = *chosen {
                    this.on_change.clone()(chosen, window, cx);
                }
                // The owner may have kept its value.
                cx.notify();
            });
            PickerState { select, groups: groups.clone(), on_change: on_change.clone(), _subscription: subscription }
        });
        let select = state.update(cx, |state, cx| {
            state.on_change = on_change;
            let regrouped = state.groups != groups;
            state.select.update(cx, |select, cx| {
                if regrouped {
                    select.set_items(PickerList::new(groups.clone()), window, cx);
                }
                if regrouped || select.selected_value() != Some(&value) {
                    select.set_selected_value(&value, window, cx);
                }
            });
            state.groups = groups;
            state.select.clone()
        });
        let p = cx.palette();
        div().w_full().child(
            Select::new(&select)
                .id(id)
                .accessibility_label(label)
                .disabled(disabled)
                .bg(p.bg_card)
                .when(invalid, |select| select.border_color(p.danger)),
        )
    }
}

/// A labelled field of a form.
fn field(label: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    let label = div()
        .text_size(TEXT_SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.palette().text_secondary)
        .child(label.into());
    div().flex().flex_col().min_w_0().gap(px(6.)).child(label).child(control)
}

/// Where the arrow keys, Home or End lead from `index`. Goes round at the ends.
fn step(event: &KeyDownEvent, index: usize, len: usize) -> Option<usize> {
    if event.keystroke.modifiers.modified() || len == 0 {
        return None;
    }
    Some(match event.keystroke.key.as_str() {
        "right" | "down" => (index + 1) % len,
        "left" | "up" => (index + len - 1) % len,
        "home" => 0,
        "end" => len - 1,
        _ => return None,
    })
}

/// A share of the width or height of the parent, in percent.
fn percent(value: f32) -> gpui_kit::DefiniteLength {
    relative(value / 100.)
}
