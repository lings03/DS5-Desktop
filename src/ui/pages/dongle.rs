//! The settings stored on the dongle. They are edited as a draft and written
//! together.

mod color;
mod form;
mod lights;
mod warnings;

use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, Disableable as _};
use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window,
};
use rust_i18n::t;

use super::shared::{device_gate, pending_reconnect, reconnect_bar, Dismissed, Gate, UnsavedBar};
use crate::model::config::ConfigField;
use crate::model::device::needs_usb_reconnect;
use crate::ui::kit::*;
use crate::ui::state::{AppState, Busy, Phase};
use form::Form;
use warnings::Warning;

pub struct DonglePage {
    state: Entity<AppState>,
    dismissed: Dismissed,
    /// Offer the USB reconnect that the last save needs, until it is answered.
    reconnect_offer: bool,
}

impl DonglePage {
    pub fn new(state: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let dismissed = Dismissed::load(state.read(cx).app.config_dir().map(PathBuf::as_path));
        cx.observe(&state, |page, _, cx| {
            page.follow_warnings(cx);
            cx.notify();
        })
        .detach();
        let mut page = Self { state, dismissed, reconnect_offer: false };
        page.follow_warnings(cx);
        page
    }

    /// A dismissed warning comes back once its condition has changed.
    fn follow_warnings(&mut self, cx: &App) {
        if let Some(draft) = self.state.read(cx).session.config.draft() {
            for warning in Warning::ALL {
                self.dismissed.follow(warning.setting(), warning.reason(draft));
            }
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            let usb = state.session.config.changed().into_iter().any(needs_usb_reconnect);
            state.save_config(cx, move |state, rejected, cx| {
                if rejected.is_empty() {
                    state.toast(Tone::Success, t!("staged.saved"), cx);
                } else {
                    state.toast(Tone::Danger, t!("dongle.rejected", fields = labels(&rejected)), cx);
                }
                let _ = page.update(cx, |page, cx| {
                    page.reconnect_offer = usb;
                    cx.notify();
                });
            });
        });
    }

    fn footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = cx.entity();
        let session = &self.state.read(cx).session;
        let config = &session.config;
        let draft = config.draft()?;
        let changed = config.changed().len();
        if changed > 0 {
            let problems: Vec<_> = draft.invalid_fields().into_iter().map(ConfigField::problem).collect();
            let blocked: Option<SharedString> = if !config.editable() {
                Some(t!("staged.blockedDisconnected").into())
            } else {
                (!problems.is_empty()).then(|| problems.join(" · ").into())
            };
            let bar = UnsavedBar { blocked, ..UnsavedBar::new(changed, session.busy == Some(Busy::SavingConfig)) };
            let state = self.state.clone();
            let discard = move |_: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| {
                    state.session.config.discard();
                    cx.notify();
                })
            };
            let save = move |_: &mut Window, cx: &mut App| page.update(cx, |page, cx| page.save(cx));
            return bar.render(save, discard, cx).map(IntoElement::into_any_element);
        }
        let pending = session.pending_usb_fields();
        if !self.reconnect_offer || pending.is_empty() {
            return None;
        }
        let state = self.state.clone();
        let reconnect = move |_: &mut Window, cx: &mut App| state.update(cx, |state, cx| state.reconnect_usb(cx));
        let later = move |_: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                page.reconnect_offer = false;
                cx.notify();
            })
        };
        let busy = session.busy == Some(Busy::Reconnecting);
        Some(reconnect_bar(labels(&pending).into(), busy, reconnect, later, cx).into_any_element())
    }

    /// Read the dongle again, and go back to the defaults.
    fn actions(&self, editable: bool, cx: &App) -> Option<impl IntoElement> {
        let session = &self.state.read(cx).session;
        let draft = session.config.draft()?;
        let defaults = draft.defaults();
        let state = self.state.clone();
        let reload = icon_button("reload", "refresh-cw", t!("dongle.reload"))
            .loading(session.busy == Some(Busy::Reloading))
            .disabled(!editable || session.config.dirty())
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.reload(cx)));
        let state = self.state.clone();
        let restore = Button::new("restore-defaults")
            .ghost()
            .icon(icon("rotate-ccw"))
            .label(t!("dongle.restoreDefaults"))
            .tooltip(t!("dongle.restoreDefaultsHint"))
            .disabled(!editable || draft.changes(&defaults).is_empty())
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    state.session.config.edit(|config| *config = defaults);
                    cx.notify();
                })
            });
        Some(h_flex().gap_1().child(reload).child(restore))
    }
}

impl Render for DonglePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = &self.state.read(cx).session;
        let draft = session.config.draft().copied();
        let changed = session.config.changed();
        let editable =
            session.config.editable() && session.phase == Phase::Ready && session.busy != Some(Busy::SavingConfig);
        let mut page = Page::new(t!("dongle.title")).description(t!("dongle.description")).footer(self.footer(cx));
        if let Some(actions) = self.actions(editable, cx) {
            page = page.actions(actions);
        }
        let notice = match device_gate(&self.state, draft.is_some(), changed.len(), cx) {
            Gate::Blocked(instead) => return page.child(instead),
            Gate::Open(notice) => notice,
        };
        let this = cx.entity();
        let form = draft.map(|draft| Form {
            state: &self.state,
            page: &this,
            dismissed: &self.dismissed,
            draft,
            changed: &changed,
            disabled: !editable,
            cx,
        });
        page.children(notice)
            .children(pending_reconnect(&self.state, cx))
            .children(form.map(Form::groups).into_iter().flatten())
    }
}

/// The names of some settings, for a sentence.
fn labels(fields: &[ConfigField]) -> String {
    let labels: Vec<_> = fields.iter().copied().map(ConfigField::label).collect();
    labels.join(&t!("common.listSeparator"))
}
