//! Why profiles are not applied right now. The most important first: firmware
//! that cannot apply them, switching that was stopped, the user's own
//! switches, then a missing controller.

use gpui_kit::component::{v_flex, Sizable as _};
use gpui_kit::{App, Entity, IntoElement, ParentElement as _, Styled as _};
use rust_i18n::t;

use super::change_config;
use crate::profiles::engine::FirmwareSupport;
use crate::ui::kit::*;
use crate::ui::state::AppState;

/// `compact` leaves out what only matters next to the list.
pub fn render(state: &Entity<AppState>, compact: bool, cx: &App) -> Option<impl IntoElement> {
    let engine = &state.read(cx).engine;
    let unsupported = engine.firmware == FirmwareSupport::Unsupported;
    let mut notices = Vec::new();

    if unsupported {
        let text = if compact { t!("profiles.state.unsupportedShort") } else { t!("profiles.state.unsupportedBody") };
        notices.push(Notice::new(Tone::Warning).title(t!("profiles.state.unsupportedTitle")).child(text));
    }
    if engine.suspended.is_some() && engine.enabled && !engine.paused {
        let state = state.clone();
        let resume = primary_button("resume-identity", t!("profiles.state.resumeSwitching")).small();
        notices.push(
            Notice::new(Tone::Warning)
                .title(t!("profiles.state.suspendedTitle"))
                .child(t!("profiles.state.suspendedBody"))
                .action(resume.on_click(move |_, _, cx| {
                    if let Some(profiles) = state.read(cx).app.profiles() {
                        profiles.resume();
                    }
                })),
        );
    }
    if !compact && !engine.enabled {
        let state = state.clone();
        let turn_on = button("turn-on-profiles", t!("profiles.state.turnOn")).small();
        notices.push(
            Notice::new(Tone::Neutral)
                .title(t!("profiles.state.offTitle"))
                .child(t!("profiles.state.offBody"))
                .action(turn_on.on_click(move |_, _, cx| change_config(&state, cx, |config| config.enabled = true))),
        );
    } else if !compact && engine.paused {
        let state = state.clone();
        let resume = button("resume-profiles", t!("profiles.state.resume")).small().icon(icon("play"));
        notices.push(
            Notice::new(Tone::Info)
                .icon("pause")
                .title(t!("profiles.state.pausedTitle"))
                .child(t!("profiles.state.pausedBody"))
                .action(resume.on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| state.update_settings(|settings| settings.profiles_paused = false, cx))
                })),
        );
    }
    if !engine.device_present && !unsupported {
        notices.push(
            Notice::new(Tone::Neutral)
                .icon("unplug")
                .title(t!("profiles.state.noDeviceTitle"))
                .child(t!("profiles.state.noDeviceBody")),
        );
    }
    (!notices.is_empty()).then(|| v_flex().gap_3().children(notices))
}
