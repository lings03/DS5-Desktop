//! The global shortcut slots: the shortcuts editor bound to the dongle.

use gpui_kit::component::Sizable as _;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Subscription, Window,
};
use rust_i18n::t;

use super::shared::{device_gate, pending_reconnect, profile_override, Gate, UnsavedBar};
use crate::model::buttons::ShortcutSlot;
use crate::model::profiles::MappingPart;
use crate::model::shortcuts::needs_keyboard_interface;
use crate::ui::editors::shortcuts::{ShortcutsChanged, ShortcutsEditor};
use crate::ui::kit::*;
use crate::ui::state::{AppState, Busy, Phase, Route};

pub struct ShortcutsPage {
    state: Entity<AppState>,
    editor: Entity<ShortcutsEditor>,
    _subscription: Subscription,
}

impl ShortcutsPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| ShortcutsEditor::new(state.clone(), window, cx));
        cx.observe(&state, |page, _, cx| {
            page.follow(cx);
            cx.notify();
        })
        .detach();
        let subscription = cx.subscribe(&editor, |page, _, ShortcutsChanged(slots), cx| {
            page.state.update(cx, |state, cx| {
                state.session.shortcuts.edit(|draft| *draft = *slots);
                cx.notify();
            });
        });
        let mut page = Self { state, editor, _subscription: subscription };
        page.follow(cx);
        page
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let session = &self.state.read(cx).session;
        let saving = session.busy == Some(Busy::SavingShortcuts);
        let editable = session.shortcuts.editable() && session.phase == Phase::Ready && !saving;
        if let Some(draft) = session.shortcuts.draft().copied() {
            // The markers stay while the dongle and with it the base is away, as the edits do.
            let mut base = draft;
            for slot in session.shortcuts.changed() {
                base[slot] = if draft[slot].is_disabled() { ShortcutSlot::STARTER } else { ShortcutSlot::DISABLED };
            }
            self.editor.update(cx, |editor, cx| editor.set(&draft, Some(&base), !editable, cx));
        }
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = &self.state.read(cx).session;
        let draft = session.shortcuts.draft();
        let changed = session.shortcuts.changed().len();
        let blocked: Option<SharedString> = if !session.shortcuts.editable() {
            Some(t!("staged.blockedDisconnected").into())
        } else if draft.is_some_and(|slots| slots.iter().any(|slot| slot.problem().is_some())) {
            Some(t!("shortcuts.blockedInvalid").into())
        } else {
            None
        };
        let (save, discard) = (self.state.clone(), self.state.clone());
        let saving = self.state.read(cx).session.busy == Some(Busy::SavingShortcuts);
        let bar = UnsavedBar { blocked, ..UnsavedBar::new(changed, saving) }.render(
            move |_, cx| save.update(cx, |state, cx| state.save_shortcuts(cx)),
            move |_, cx| {
                discard.update(cx, |state, cx| {
                    state.session.shortcuts.discard();
                    cx.notify();
                })
            },
            cx,
        );
        let page = Page::new(t!("shortcuts.title")).description(t!("shortcuts.description")).wide().footer(bar);
        let notice = match device_gate(&self.state, draft.is_some(), changed, cx) {
            Gate::Blocked(instead) => return page.child(instead),
            Gate::Open(notice) => notice,
        };
        let keyboard_off = match (session.config.base(), draft) {
            (Some(config), Some(slots)) => needs_keyboard_interface(slots, config),
            _ => false,
        };
        let keyboard_off = keyboard_off.then(|| {
            let state = self.state.clone();
            let open = button("open-dongle", t!("nav.dongle"))
                .small()
                .icon(icon("arrow-right"))
                .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Dongle, cx)));
            Notice::new(Tone::Warning)
                .title(t!("shortcuts.keyboardOffTitle"))
                .child(t!("shortcuts.keyboardOffBody"))
                .action(open)
        });
        page.children(notice)
            .children(keyboard_off)
            .children(pending_reconnect(&self.state, cx))
            .children(profile_override(&self.state, MappingPart::Shortcuts, cx))
            .child(self.editor.clone())
    }
}
