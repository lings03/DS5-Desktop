//! The controllers paired with the dongle, and what this PC calls them.

use std::cell::Cell;

use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogButtonProps, DialogFooter, DialogId};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, App, AppContext as _, Context, Entity, Focusable as _, FontWeight, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window,
};
use rust_i18n::t;

use super::shared::{device_gate, Gate};
use crate::device::protocol::{Address, PairingAction, Pairings};
use crate::model::names::{mac, ColorChoice};
use crate::ui::kit::*;
use crate::ui::state::{AppState, Phase, Route};
use crate::ui::theme::*;

const NICKNAME_LENGTH: usize = 32;

pub struct PairingsPage {
    state: Entity<AppState>,
    dialog: Option<(DialogId, Subject)>,
}

struct Row {
    address: Address,
    online: bool,
    stored: bool,
}

/// The connected controller first, then the saved ones in the dongle's order.
fn rows(list: &Pairings) -> Vec<Row> {
    let others = list.saved.iter().filter(|address| Some(**address) != list.active);
    list.active
        .iter()
        .chain(others)
        .map(|address| Row {
            address: *address,
            online: Some(*address) == list.active,
            stored: list.saved.contains(address),
        })
        .collect()
}

impl Row {
    fn actions(&self) -> impl Iterator<Item = PairingAction> {
        let forget = if self.online { PairingAction::Unpair } else { PairingAction::Remove };
        self.online.then_some(PairingAction::Disconnect).into_iter().chain(self.stored.then_some(forget))
    }
}

/// The key of an action below `pairings`.
fn key(action: PairingAction) -> &'static str {
    match action {
        PairingAction::Disconnect => "disconnect",
        PairingAction::Remove => "remove",
        PairingAction::Unpair => "unpair",
    }
}

/// What an open dialog is about: an action to confirm, or the name.
#[derive(Debug, Clone, Copy)]
struct Subject {
    session: u64,
    address: Address,
    action: Option<PairingAction>,
}

impl Subject {
    /// A replugged dongle, another controller or a running operation ends the
    /// dialog: a confirmation is for what the user saw.
    fn holds(&self, session: Option<u64>, list: Option<&Pairings>, busy: bool) -> bool {
        let row = list.filter(|list| !list.busy).and_then(|list| {
            rows(list).into_iter().find(|row| row.address == self.address)
        });
        session == Some(self.session)
            && !busy
            && row.is_some_and(|row| self.action.is_none_or(|action| row.actions().any(|offered| offered == action)))
    }
}

impl PairingsPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&state, window, |this, _, window, cx| {
            this.close_stale_dialog(window, cx);
            cx.notify();
        })
        .detach();
        Self { state, dialog: None }
    }

    fn close_stale_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, subject)) = self.dialog else { return };
        let session = &self.state.read(cx).session;
        let list = session.status.as_ref().and_then(|status| status.pairings.as_ref());
        if !subject.holds(session.info.as_ref().map(|info| info.session), list, session.busy.is_some()) {
            self.dialog = None;
            window.close_dialog_by_id(id, cx);
        }
    }

    fn subject(&self, address: Address, action: Option<PairingAction>, cx: &App) -> Option<Subject> {
        let session = self.state.read(cx).session.info.as_ref()?.session;
        Some(Subject { session, address, action })
    }

    fn confirm(&mut self, address: Address, action: PairingAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(subject) = self.subject(address, Some(action), cx) else { return };
        let state = self.state.clone();
        let id = window.open_alert_dialog(cx, move |dialog, _, _| {
            let state = state.clone();
            let key = key(action);
            let danger = action != PairingAction::Disconnect;
            dialog
                .title(t!(format!("pairings.confirm.{key}"), address = mac(&address)).into_owned())
                .description(t!(format!("pairings.effect.{key}")).into_owned())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(t!(format!("pairings.{key}")))
                        .ok_variant(if danger { ButtonVariant::Danger } else { ButtonVariant::Primary })
                        .cancel_text(t!("updates.cancel"))
                        .show_cancel(true),
                )
                .on_ok(move |_, _, cx| {
                    state.update(cx, |state, cx| state.manage_pairing(action, address, cx));
                    true
                })
        });
        self.dialog = Some((id, subject));
    }

    fn edit(&mut self, address: Address, window: &mut Window, cx: &mut Context<Self>) {
        let Some(subject) = self.subject(address, None, cx) else { return };
        let editor = cx.new(|cx| Editor::new(self.state.clone(), mac(&address), window, cx));
        let focus = Cell::new(true);
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            if focus.replace(false) {
                editor.read(cx).input.focus_handle(cx).focus(window, cx);
            }
            let (reset, submit, save) = (editor.clone(), editor.clone(), editor.clone());
            dialog
                .title(t!("pairings.editTitle").into_owned())
                .child(editor.clone())
                .on_ok(move |_, _, cx| submit.update(cx, |editor, cx| editor.save(cx)))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("reset")
                                .ghost()
                                .label(t!("pairings.reset"))
                                .on_click(move |_, window, cx| reset.update(cx, |editor, cx| editor.reset(window, cx))),
                        )
                        .child(
                            button("cancel", t!("updates.cancel")).on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(primary_button("save", t!("pairings.save")).on_click(move |_, window, cx| {
                            if save.update(cx, |editor, cx| editor.save(cx)) {
                                window.close_dialog(cx);
                            }
                        })),
                )
        });
        self.dialog = Some((id, subject));
    }

    fn row(&self, row: Row, list: &Pairings, disabled: bool, cx: &mut Context<Self>) -> SettingRow {
        let address = row.address;
        let id = mac(&address);
        let name = self.state.read(cx).names.get(&id);
        let title = name.title();
        let connected = if row.online {
            tag(Tone::Success, t!("status.connected"), cx)
                .flex()
                .flex_row_reverse()
                .items_center()
                .gap_1()
                .child(icon_sized("bluetooth-connected", 11.))
        } else {
            tag(Tone::Neutral, t!("status.notConnected"), cx)
        };
        let actions: Vec<_> = row
            .actions()
            .map(|action| {
                button(SharedString::from(format!("{}-{id}", key(action))), t!(format!("pairings.{}", key(action))))
                    .icon(icon(if action == PairingAction::Disconnect { "unplug" } else { "trash-2" }))
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm(address, action, window, cx)))
            })
            .collect();
        let edit = icon_button(SharedString::from(format!("edit-{id}")), "pencil", t!("pairings.edit", name = title))
            .xsmall()
            .disabled(disabled)
            .on_click(cx.listener(move |this, _, window, cx| this.edit(address, window, cx)));
        let model = (!name.nickname.is_empty()).then(|| format!("{} · ", name.default_name(name.color)));
        SettingRow::new(id.clone(), title)
            .tag(edit)
            .tag(connected)
            .when(!row.stored && !list.busy, |row| row.tag(tag(Tone::Warning, t!("pairings.unsaved"), cx)))
            .description(h_flex().flex_wrap().children(model).child(div().font_family(FONT_MONO).child(id)))
            .control(h_flex().gap_2().children(actions))
    }

    fn list(&self, list: &Pairings, cx: &mut Context<Self>) -> Group {
        let p = cx.palette();
        let disabled = list.busy || self.state.read(cx).session.busy.is_some();
        let (saved, capacity) = (list.saved.len(), usize::from(list.capacity));
        let meter = (0..capacity).map(|slot| {
            div().w(px(18.)).h(px(6.)).rounded_full().bg(if slot < saved { p.accent } else { p.border_strong })
        });
        let rows: Vec<_> = rows(list).into_iter().map(|row| self.row(row, list, disabled, cx)).collect();
        Group::new(t!("pairings.saved"))
            .icon("gamepad-2")
            .flush()
            .actions(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{saved} / {capacity}")))
                    .child(h_flex().gap(px(3.)).children(meter)),
            )
            .when(rows.is_empty(), |group| group.child(div().p_4().child(t!("pairings.empty"))))
            .children(rows)
    }
}

impl Render for PairingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = Page::new(t!("pairings.title")).description(t!("pairings.description"));
        let session = &self.state.read(cx).session;
        let status = session.status.clone();
        let notice = match device_gate(&self.state, session.phase == Phase::Ready, 0, cx) {
            Gate::Blocked(content) => return page.child(content),
            Gate::Open(notice) => notice,
        };
        let page = page.children(notice);
        let Some(status) = status else {
            return page.child(Notice::new(Tone::Info).child(t!("status.reading")));
        };
        let Some(list) = status.pairings else {
            let state = self.state.clone();
            let update = button("to-firmware", t!("updates.firmware.title"))
                .small()
                .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Firmware, cx)));
            return page.child(Notice::new(Tone::Warning).child(t!("pairings.unsupported")).action(update));
        };
        let hint = if list.busy { t!("pairings.closing") } else { t!("pairings.hint") };
        page.child(self.list(&list, cx)).child(Notice::new(Tone::Info).icon("bluetooth").child(hint))
    }
}

/// The form for the name and colour of a controller.
struct Editor {
    state: Entity<AppState>,
    /// The address as the names are stored.
    id: String,
    input: Entity<InputState>,
    color: ColorChoice,
    failed: bool,
}

impl Editor {
    fn new(state: Entity<AppState>, id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = state.read(cx).names.get(&id);
        let color = name.color;
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(name.nickname.clone())
                .placeholder(name.default_name(color))
                .validate(|text, _| text.chars().count() <= NICKNAME_LENGTH)
        });
        Self { state, id, input, color, failed: false }
    }

    fn set_color(&mut self, color: ColorChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.color = color;
        let placeholder = self.state.read(cx).names.get(&self.id).default_name(color);
        self.input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        cx.notify();
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        self.set_color(ColorChoice::Auto, window, cx);
    }

    /// True once it is stored.
    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let name = self.input.read(cx).value();
        let saved = self.state.update(cx, |state, cx| {
            cx.notify();
            state.names.save(&self.id, &name, self.color)
        });
        if let Err(error) = &saved {
            log::warn!("cannot save a controller name: {error}");
        }
        self.failed = saved.is_err();
        cx.notify();
        saved.is_ok()
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let field = |label: SharedString| {
            div().text_size(TEXT_SM).font_weight(FontWeight::MEDIUM).text_color(p.text_secondary).child(label)
        };
        let auto = match self.state.read(cx).names.get(&self.id).finish {
            Some(finish) => t!("pairings.detected", color = finish),
            None => t!("common.auto"),
        };
        let mut choices =
            vec![Choice::new(ColorChoice::Auto, auto), Choice::new(ColorChoice::None, t!("pairings.noColor"))];
        choices.extend(ColorChoice::COLORS.into_iter().filter_map(|color| Some(Choice::new(color, color.name()?))));
        let editor = cx.entity();
        let color = select("color", Some(&self.color), choices, "", false, move |color, window, cx| {
            editor.update(cx, |editor, cx| editor.set_color(color, window, cx));
        });
        v_flex()
            .gap_4()
            .child(div().font_family(FONT_MONO).text_color(p.text_secondary).child(self.id.clone()))
            .child(
                v_flex()
                    .gap_2()
                    .child(field(t!("pairings.nickname").into()))
                    .child(Input::new(&self.input).aria_label(t!("pairings.nickname"))),
            )
            .child(v_flex().gap_2().child(field(t!("pairings.color").into())).child(color))
            .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(t!("pairings.localHelp")))
            .when(self.failed, |form| form.child(Notice::new(Tone::Danger).child(t!("pairings.nameFailed"))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIVE: Address = [1, 2, 3, 4, 5, 6];
    const OFFLINE: Address = [10, 11, 12, 13, 14, 15];

    fn list(active: Option<Address>, saved: &[Address], busy: bool) -> Pairings {
        let mut payload = [0; 63];
        payload[2] = 1;
        payload[3] = u8::from(active.is_some());
        payload[16..20].copy_from_slice(&[b'P', 1, 4, saved.len() as u8]);
        payload[20..26].copy_from_slice(&active.unwrap_or_default());
        for (slot, address) in saved.iter().enumerate() {
            payload[26 + slot * 6..][..6].copy_from_slice(address);
        }
        payload[51] = u8::from(busy);
        crate::device::protocol::parse_extended_status(&payload).unwrap().pairings.unwrap()
    }

    fn shown(list: &Pairings) -> Vec<(Address, Vec<PairingAction>)> {
        rows(list).iter().map(|row| (row.address, row.actions().collect())).collect()
    }

    #[test]
    fn the_connected_controller_is_first_and_each_offers_its_own_actions() {
        use PairingAction::*;
        assert_eq!(
            shown(&list(Some(LIVE), &[OFFLINE, LIVE], false)),
            [(LIVE, vec![Disconnect, Unpair]), (OFFLINE, vec![Remove])]
        );
        // Connected, but the dongle did not keep the pairing.
        let unsaved = list(Some(LIVE), &[OFFLINE], false);
        assert_eq!(shown(&unsaved), [(LIVE, vec![Disconnect]), (OFFLINE, vec![Remove])]);
        assert!(!rows(&unsaved)[0].stored);
        assert_eq!(shown(&list(None, &[OFFLINE], false)), [(OFFLINE, vec![Remove])]);
        assert!(shown(&list(None, &[], false)).is_empty());
    }

    #[test]
    fn a_link_change_ends_an_open_confirmation() {
        let subject = Subject { session: 7, address: LIVE, action: Some(PairingAction::Unpair) };
        let before = list(Some(LIVE), &[OFFLINE, LIVE], false);
        assert!(subject.holds(Some(7), Some(&before), false));
        assert!(!subject.holds(Some(7), Some(&before), true), "another operation runs");
        assert!(!subject.holds(Some(8), Some(&before), false), "the dongle was plugged in again");
        assert!(!subject.holds(None, None, false));
        assert!(!subject.holds(Some(7), Some(&list(Some(LIVE), &[OFFLINE, LIVE], true)), false));
        let after = list(Some(OFFLINE), &[OFFLINE, LIVE], false);
        assert!(!subject.holds(Some(7), Some(&after), false), "it would now be a removal");
        // Its name can still be edited, until it is gone from the list.
        let name = Subject { action: None, ..subject };
        assert!(name.holds(Some(7), Some(&after), false));
        assert!(!name.holds(Some(7), Some(&list(Some(OFFLINE), &[OFFLINE], false)), false));
    }
}
