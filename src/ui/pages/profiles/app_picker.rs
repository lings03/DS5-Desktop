//! "Add a running app": the programs that have a window open.

use std::cell::Cell;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use rust_i18n::t;

use crate::model::profiles::{add_executable, filter_apps, name_from_title, ProfileDraft};
use crate::profiles::watcher::{visible_apps, RunningApp};
use crate::ui::kit::*;
use crate::ui::pages::shared::follow;
use crate::ui::state::AppState;
use crate::ui::theme::*;

struct AppPicker {
    state: Entity<AppState>,
    /// `None` while they are looked up.
    apps: Option<Vec<RunningApp>>,
    search: Entity<InputState>,
    /// Add the full path instead of the file name.
    use_path: bool,
}

pub fn open(state: &Entity<AppState>, window: &mut Window, cx: &mut App) {
    let picker = cx.new(|cx| AppPicker::new(state.clone(), window, cx));
    let opening = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if opening.replace(false) {
            picker.read(cx).search.clone().update(cx, |search, cx| search.focus(window, cx));
        }
        let refresh = {
            let picker = picker.clone();
            Button::new("refresh")
                .ghost()
                .icon(icon("refresh-cw"))
                .label(t!("profiles.picker.refresh"))
                .disabled(picker.read(cx).apps.is_none())
                .on_click(move |_, _, cx| picker.update(cx, |picker, cx| picker.load(cx)))
        };
        let done = primary_button("done", t!("profiles.picker.done")).on_click(|_, window, cx| window.close_dialog(cx));
        dialog
            .title(SharedString::from(t!("profiles.picker.title")))
            .w(px(560.))
            // Enter in the search field is not "done".
            .on_ok(|_, _, _| false)
            .child(picker.clone())
            .footer(DialogFooter::new().justify_between().child(refresh).child(done))
    });
}

impl AppPicker {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        follow(&state, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t!("profiles.picker.searchPlaceholder")));
        cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let mut picker = Self { state, apps: None, search, use_path: false };
        picker.load(cx);
        picker
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.apps = None;
        let apps = cx.background_executor().spawn(async { visible_apps() });
        cx.spawn(async move |this, cx| {
            let apps = apps.await;
            let _ = this.update(cx, |this, cx| {
                this.apps = Some(apps);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn row(&self, index: usize, app: &RunningApp, cx: &App) -> AnyElement {
        let p = cx.palette();
        let entry = app.path.as_ref().filter(|_| self.use_path).unwrap_or(&app.exe_name).clone();
        let listed = |draft: &ProfileDraft| !add_executable(&mut draft.executables.clone(), &entry);
        let added = self.state.read(cx).profile_draft.as_ref().is_some_and(listed);
        let title = SharedString::from(if app.title.is_empty() { &app.exe_name } else { &app.title });
        let name = name_from_title(&app.title, &app.exe_name);
        let action = if added { t!("profiles.picker.added") } else { t!("profiles.picker.add") };
        let sign = h_flex()
            .flex_none()
            .size(px(30.))
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .border_1()
            .border_color(if added { gpui_kit::transparent_black() } else { p.border })
            .bg(if added { p.success_soft } else { p.bg_card })
            .text_color(if added { p.success } else { p.text_secondary })
            .child(icon_sized(if added { "check" } else { "app-window" }, 16.));
        let line = |text: &str| div().truncate().text_size(TEXT_XS).line_height(px(16.)).child(text.to_owned());
        let state = self.state.clone();
        let shown = entry.clone();
        h_flex()
            .id(("app", index))
            .role(gpui_kit::Role::Button)
            .aria_label(format!("{title}, {action}"))
            .w_full()
            .min_h(px(48.))
            .px(px(10.))
            .py(px(6.))
            .gap_3()
            .items_center()
            .rounded(RADIUS_SM)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .when(!added, |row| {
                row.tab_index(0)
                    .cursor_pointer()
                    .hover(|style| style.bg(p.bg_hover))
                    .focus_visible(|style| style.border_color(p.focus))
                    .on_click(move |_, _, cx| {
                        state.update(cx, |state, cx| {
                            let Some(draft) = &mut state.profile_draft else { return };
                            if add_executable(&mut draft.executables, &entry) && draft.name.trim().is_empty() {
                                draft.name.clone_from(&name);
                            }
                            cx.notify();
                        })
                    })
            })
            .child(sign)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(TEXT_SM).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(line(&shown).font_family(FONT_MONO).text_color(p.text_secondary))
                    .when(self.use_path && app.path.is_none(), |text| {
                        text.child(line(&t!("profiles.picker.noPath")).text_color(p.warning))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if added { p.text_tertiary } else { p.accent_text })
                    .child(action),
            )
            .into_any_element()
    }
}

impl Render for AppPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let query = self.search.read(cx).value();
        let message = |text: SharedString| {
            div().px_4().py_8().text_center().text_size(TEXT_SM).text_color(p.text_secondary).child(text)
        };
        let shown = match self.apps.as_deref() {
            None => h_flex()
                .py_10()
                .gap_3()
                .items_center()
                .justify_center()
                .text_color(p.text_secondary)
                .child(Spinner::new().small())
                .child(t!("profiles.picker.loading"))
                .into_any_element(),
            Some([]) => message(t!("profiles.picker.empty").into()).into_any_element(),
            Some(apps) => {
                let found = filter_apps(apps, &query);
                if found.is_empty() {
                    message(t!("profiles.picker.noMatch", query = query.trim()).into()).into_any_element()
                } else {
                    let rows = found.into_iter().enumerate().map(|(index, app)| self.row(index, app, cx));
                    v_flex().p_1().children(rows).into_any_element()
                }
            }
        };
        v_flex()
            .gap_3()
            .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(t!("profiles.picker.description")))
            .child(
                Input::new(&self.search)
                    .aria_label(t!("profiles.picker.search"))
                    .cleanable(true)
                    .prefix(icon_sized("search", 14.).text_color(p.text_tertiary)),
            )
            .child(
                Checkbox::new("use-path")
                    .label(SharedString::from(t!("profiles.picker.usePath")))
                    .checked(self.use_path)
                    .on_change(cx.listener(|this, on, _, cx| {
                        this.use_path = *on;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(p.text_secondary)
                            .child(t!("profiles.picker.usePathHint")),
                    ),
            )
            .child(
                div()
                    .id("apps")
                    .h(px(320.))
                    .overflow_y_scroll()
                    .rounded(RADIUS_MD)
                    .border_1()
                    .border_color(p.border)
                    .bg(p.bg_subtle)
                    .child(shown),
            )
    }
}
