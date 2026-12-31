//! Game profiles: another controller identity, or other buttons and shortcuts,
//! while a chosen game runs. They are stored on this PC, so they can be edited
//! without a dongle.

mod app_picker;
mod editor;
mod list;
mod notices;

use gpui_kit::{AppContext as _, App, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Window};
use rust_i18n::t;

use crate::i18n::plural;
use crate::model::profiles::exit_grace_options;
use crate::profiles::store::ProfileConfig;
use crate::ui::kit::*;
use crate::ui::state::AppState;
use editor::ProfileEditor;
use list::ProfileList;

pub struct ProfilesPage {
    state: Entity<AppState>,
    view: View,
}

enum View {
    List(Entity<ProfileList>),
    /// With the id of the profile it was made for.
    Editor(String, Entity<ProfileEditor>),
}

impl View {
    fn new(state: &Entity<AppState>, window: &mut Window, cx: &mut App) -> Self {
        match draft_id(state, cx) {
            Some(id) => Self::Editor(id.into(), cx.new(|cx| ProfileEditor::new(state.clone(), window, cx))),
            None => Self::List(cx.new(|cx| ProfileList::new(state.clone(), cx))),
        }
    }

    fn id(&self) -> Option<&str> {
        match self {
            Self::List(_) => None,
            Self::Editor(id, _) => Some(id),
        }
    }
}

fn draft_id<'a>(state: &Entity<AppState>, cx: &'a App) -> Option<&'a str> {
    state.read(cx).profile_draft.as_ref().map(|draft| draft.id.as_str())
}

impl ProfilesPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&state, window, |this, state, window, cx| {
            if this.view.id() != draft_id(&state, cx) {
                this.view = View::new(&state, window, cx);
            }
            cx.notify();
        })
        .detach();
        let view = View::new(&state, window, cx);
        Self { state, view }
    }

    /// The master switch, pause, exit grace and notifications. They apply at once.
    fn switching(&self, cx: &App) -> Group {
        let app = self.state.read(cx);
        let config = &app.profiles;
        let enabled = config.enabled;
        let row = |id: &'static str, description: &'static str| {
            let label = SharedString::from(t!(format!("profiles.switching.{id}")));
            (SettingRow::new(id, label.clone()).description(t!(format!("profiles.switching.{description}"))), label)
        };

        let (master, label) = row("enabledLabel", "enabledDescription");
        let turn = self.save(|config, on| config.enabled = on);
        let master = master.control(switch("profiles-enabled", label, enabled, false, turn));

        let (pause, label) = row("pausedLabel", "pausedDescription");
        let state = self.state.clone();
        let paused = app.settings.profiles_paused;
        let turn = move |on, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| state.update_settings(|settings| settings.profiles_paused = on, cx))
        };
        let pause = pause.disabled(!enabled).control(switch("profiles-paused", label, paused, !enabled, turn));

        let (grace, _) = row("exitGraceLabel", "exitGraceDescription");
        let options = exit_grace_options(config.exit_grace_seconds).into_iter().map(|seconds| {
            let label = match seconds {
                0 => t!("profiles.switching.exitGraceNone").into(),
                seconds => plural("profiles.switching.seconds", seconds as usize),
            };
            Choice::new(seconds, label)
        });
        let grace = grace.control(select(
            "exit-grace",
            Some(&config.exit_grace_seconds),
            options.collect(),
            "",
            false,
            self.save(|config, seconds| config.exit_grace_seconds = seconds),
        ));

        let (notify, label) = row("notifyLabel", "notifyDescription");
        let state = self.state.clone();
        let notify = notify.control(switch(
            "profiles-notify",
            label,
            app.settings.notify_profile_switch,
            false,
            move |on, _, cx| {
                state.update(cx, |state, cx| state.update_settings(|settings| settings.notify_profile_switch = on, cx))
            },
        ));

        Group::new(t!("profiles.switching.title"))
            .icon("sliders-horizontal")
            .flush()
            .children([master, pause, grace, notify])
    }

    /// Stores a change of the document made by a control.
    fn save<T: 'static>(
        &self,
        change: impl Fn(&mut ProfileConfig, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |value, _, cx| change_config(&state, cx, |config| change(config, value))
    }
}

/// Stores a change of the document, or says why it was not.
fn change_config(state: &Entity<AppState>, cx: &mut App, change: impl FnOnce(&mut ProfileConfig)) {
    state.update(cx, |state, cx| {
        let mut config = state.profiles.clone();
        change(&mut config);
        if let Err(message) = state.save_profiles(config, cx) {
            state.toast(Tone::Danger, t!("profiles.list.saveFailed", message = message), cx);
        }
    });
}

impl Render for ProfilesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = match &self.view {
            View::Editor(_, editor) => return editor.clone().into_any_element(),
            View::List(list) => list.clone(),
        };
        let any = !self.state.read(cx).profiles.profiles.is_empty();
        Page::new(t!("profiles.title"))
            .description(t!("profiles.description"))
            .children(notices::render(&self.state, false, cx))
            .child(list)
            .children(any.then(|| self.switching(cx)))
            .into_any_element()
    }
}
