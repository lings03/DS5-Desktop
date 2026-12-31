//! The global button table: the remap editor bound to the one on the dongle.

use gpui_kit::{AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window};
use rust_i18n::t;

use super::shared::{device_gate, profile_override, Gate, UnsavedBar};
use crate::model::profiles::MappingPart;
use crate::shell::Model;
use crate::ui::editors::remap::{RemapChanged, RemapEditor};
use crate::ui::kit::*;
use crate::ui::state::{AppState, Busy, Phase};

pub struct ButtonsPage {
    state: Entity<AppState>,
    editor: Entity<RemapEditor>,
    /// The last controller seen; its drawing stays while it is away.
    model: Model,
    _subscription: Subscription,
}

impl ButtonsPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| RemapEditor::new(state.clone(), window, cx));
        cx.observe(&state, |page, _, cx| {
            page.follow(cx);
            cx.notify();
        })
        .detach();
        let subscription = cx.subscribe(&editor, |page, _, RemapChanged(table), cx| {
            page.state.update(cx, |state, cx| {
                state.session.remap.edit(|draft| draft.clone_from(table));
                cx.notify();
            });
        });
        let mut page = Self { state, editor, model: Model::DualSense, _subscription: subscription };
        page.follow(cx);
        page
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let session = &self.state.read(cx).session;
        let saving = session.busy == Some(Busy::SavingRemap);
        let editable = session.remap.editable() && session.phase == Phase::Ready && !saving;
        self.model = session.identity().map_or(self.model, |identity| identity.real);
        if let Some(draft) = session.remap.draft().cloned() {
            self.editor.update(cx, |editor, cx| editor.set(&draft, None, self.model, !editable, cx));
        }
    }
}

impl Render for ButtonsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let remap = &self.state.read(cx).session.remap;
        let (has_draft, changed) = (remap.draft().is_some(), remap.changed().len());
        let blocked = (!remap.editable()).then(|| t!("staged.blockedDisconnected").into());
        let (save, discard) = (self.state.clone(), self.state.clone());
        let saving = self.state.read(cx).session.busy == Some(Busy::SavingRemap);
        let bar = UnsavedBar { blocked, ..UnsavedBar::new(changed, saving) }.render(
            move |_, cx| save.update(cx, |state, cx| state.save_remap(cx)),
            move |_, cx| {
                discard.update(cx, |state, cx| {
                    state.session.remap.discard();
                    cx.notify();
                })
            },
            cx,
        );
        let page = Page::new(t!("buttonsPage.title"))
            .description(t!("buttonsPage.description"))
            .wide()
            .footer(bar)
            .children(profile_override(&self.state, MappingPart::Remap, cx));
        match device_gate(&self.state, has_draft, changed, cx) {
            Gate::Blocked(instead) => page.child(instead),
            Gate::Open(notice) => page.children(notice).child(self.editor.clone()),
        }
    }
}
