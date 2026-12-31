//! One view per page. They read the shared [`AppState`] and keep only what may
//! be lost when the user goes to another page.

pub mod about;
pub mod buttons;
pub mod dongle;
pub mod firmware;
pub mod overview;
pub mod pairings;
pub mod profiles;
pub mod settings;
pub mod shared;
pub mod shortcuts;
pub mod status;

use gpui_kit::{AnyView, App, AppContext as _, Entity, Window};

use super::state::{AppState, Route};

pub fn view(route: Route, state: &Entity<AppState>, window: &mut Window, cx: &mut App) -> AnyView {
    let state = state.clone();
    match route {
        Route::Settings => cx.new(|cx| settings::SettingsPage::new(state, cx)).into(),
        Route::About => cx.new(|cx| about::AboutPage::new(state, cx)).into(),
        Route::Buttons => cx.new(|cx| buttons::ButtonsPage::new(state, window, cx)).into(),
        Route::Shortcuts => cx.new(|cx| shortcuts::ShortcutsPage::new(state, window, cx)).into(),
        Route::Dongle => cx.new(|cx| dongle::DonglePage::new(state, window, cx)).into(),
        Route::Profiles => cx.new(|cx| profiles::ProfilesPage::new(state, window, cx)).into(),
        Route::Pairings => cx.new(|cx| pairings::PairingsPage::new(state, window, cx)).into(),
        Route::Firmware => cx.new(|cx| firmware::FirmwarePage::new(state, window, cx)).into(),
        _ => cx.new(|cx| overview::OverviewPage::new(state, cx)).into(),
    }
}
