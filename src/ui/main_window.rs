//! The window: sidebar, title bar buttons and the current page.

use gpui_kit::component::dialog::{DialogButtonProps, DialogFooter, DialogId};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Root, TitleBar, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, img, px, AnyView, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, Window, WindowControlArea, WindowHandle, WindowOptions,
};
use rust_i18n::t;

use super::kit::{button, external_link, icon_sized, Tone};
use super::{pages, placement};
use super::state::{AppState, Route, UiEvent};
use super::theme::*;
use crate::i18n::plural;
use crate::updates::firmware::Phase;

const SIDEBAR: f32 = 248.;
const TITLE_BAR: f32 = 32.;

pub struct MainWindow {
    state: Entity<AppState>,
    /// The open page. Its view is rebuilt when the route changes; what must
    /// survive that is in the state.
    page: (Route, AnyView),
    /// The progress dialog while the dongle is flashed.
    flashing: Option<DialogId>,
    /// "What is new" was opened in this window.
    notes_shown: bool,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn open(state: &Entity<AppState>, cx: &mut App) -> Task<gpui_kit::Result<WindowHandle<Root>>> {
        let options = WindowOptions {
            window_bounds: Some(placement::load(state.read(cx).app.config_dir(), cx)),
            window_min_size: Some(placement::MINIMUM),
            app_id: Some(crate::backend::IDENTIFIER.into()),
            ..TitleBar::window_options()
        };
        let state = state.clone();
        cx.open_window(options, move |window, cx| {
            window.set_window_title(&t!("app.name"));
            let view = cx.new(|cx| Self::new(state, window, cx));
            window.activate_window();
            cx.new(|cx| Root::new(view, window, cx))
        })
    }

    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = state.read(cx).app.clone();
        window.on_window_should_close(cx, move |window, _| {
            placement::save(app.config_dir(), window.window_bounds());
            if app.settings.snapshot().close_to_tray {
                app.set_window_open(false);
                return true;
            }
            // Quit decides: it may ask about unsaved edits in this window.
            app.send(crate::backend::Event::Quit);
            false
        });
        let subscriptions = vec![
            cx.observe_in(&state, window, |this, state, window, cx| {
                let route = state.read(cx).route;
                if this.page.0 != route {
                    this.page = (route, pages::view(route, &state, window, cx));
                }
                this.sync_dialogs(window, cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| this.sync_dialogs(window, cx)),
            cx.subscribe_in(&state, window, |this, _, event, window, cx| this.on_event(event, window, cx)),
            cx.observe_window_appearance(window, |this, _, cx| {
                let theme = this.state.read(cx).settings.theme;
                cx.defer(move |cx| super::theme::apply(theme, cx));
            }),
        ];
        let route = state.read(cx).route;
        let page = (route, pages::view(route, &state, window, cx));
        // Dialogs need the window's root, which is created around this view.
        cx.defer_in(window, |this, window, cx| this.sync_dialogs(window, cx));
        Self { state, page, flashing: None, notes_shown: false, _subscriptions: subscriptions }
    }

    /// Dialogs that follow the state, on any page and after the window was
    /// closed to the tray meanwhile.
    fn sync_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let flashing = state.flashing();
        // A restart into the tray must not bring the window up: wait for the user.
        let upgrade = state.desktop_update.upgrade.clone().filter(|_| !flashing && window.is_window_active());
        if flashing && self.flashing.is_none() {
            self.flashing = Some(self.show_flashing(window, cx));
        } else if let Some(id) = self.flashing.take_if(|_| !flashing) {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(upgrade) = upgrade.filter(|_| !self.notes_shown) {
            self.notes_shown = true;
            let state = self.state.clone();
            pages::settings::show_notes(Some(upgrade), window, cx, move |cx| {
                state.update(cx, |state, cx| state.acknowledge_upgrade(cx));
            });
        }
    }

    /// Nothing closes it but the end of the operation.
    fn show_flashing(&self, window: &mut Window, cx: &mut Context<Self>) -> DialogId {
        let state = self.state.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let app = state.read(cx);
            let waiting = app.firmware.phase == Phase::Waiting;
            let step = match app.firmware.phase {
                Phase::Rebooting => t!("updates.progress.rebooting"),
                Phase::Waiting => t!("updates.progress.waiting"),
                Phase::Writing => t!("updates.progress.writing"),
                _ => t!("updates.progress.downloading"),
            };
            let by_hand = waiting && !app.firmware_reboots;
            let help = if by_hand { t!("updates.firmware.waitingHelp") } else { t!("updates.firmware.doNotDisconnect") };
            let state = state.clone();
            dialog
                .title(t!("updates.firmware.title").into_owned())
                .close_button(false)
                .overlay_closable(false)
                .keyboard(false)
                .on_ok(|_, _, _| false)
                .on_cancel(|_, _, _| false)
                .child(
                    v_flex()
                        .gap_3()
                        .child(h_flex().gap_2().items_center().child(Spinner::new()).child(step))
                        .child(div().text_size(TEXT_SM).text_color(cx.palette().text_secondary).child(help)),
                )
                .when(waiting, |dialog| {
                    dialog.footer(DialogFooter::new().child(
                        button("cancel-flash", t!("updates.cancel"))
                            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.cancel_firmware(cx))),
                    ))
                })
        })
    }

    fn on_event(&mut self, event: &UiEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            UiEvent::Toast(tone, text) => {
                let text = text.clone();
                window.push_notification(
                    match tone {
                        Tone::Success => Notification::success(text),
                        Tone::Warning => Notification::warning(text),
                        Tone::Danger => Notification::error(text),
                        Tone::Info | Tone::Neutral => Notification::info(text),
                    },
                    cx,
                );
            }
            UiEvent::ConfirmQuit => {
                let app = self.state.read(cx).app.clone();
                window.open_alert_dialog(cx, move |dialog, _, _| {
                    let app = app.clone();
                    dialog
                        .title(t!("quit.title"))
                        .description(t!("quit.body"))
                        .button_props(
                            DialogButtonProps::default()
                                .ok_text(t!("quit.confirm"))
                                .cancel_text(t!("quit.cancel"))
                                .show_cancel(true),
                        )
                        .on_ok(move |_, _, cx| {
                            super::quit_now(&app, cx);
                            true
                        })
                });
            }
        }
    }

    fn nav_item(&self, route: Route, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let state = self.state.read(cx);
        let active = state.route == route;
        let unsaved = state.unsaved(route);
        let badge = route == Route::Settings && state.desktop_update.available;
        let label = SharedString::from(t!(route.label()));
        h_flex()
            .id(route.label())
            .role(gpui_kit::Role::Link)
            .aria_label(if unsaved > 0 {
                format!("{label}, {}", plural("staged.unsavedCount", unsaved)).into()
            } else {
                label.clone()
            })
            .tab_index(0)
            .relative()
            .h(px(36.))
            .px_3()
            .gap_3()
            .items_center()
            .rounded(RADIUS_SM)
            .hover(|style| style.bg(p.bg_hover))
            .active(|style| style.bg(p.bg_pressed))
            .focus_visible(|style| style.border_1().border_color(p.focus))
            .when(active, |item| {
                item.bg(p.bg_selected).font_weight(FontWeight::SEMIBOLD).child(
                    div().absolute().left_0().top(px(10.)).w(px(3.)).h(px(16.)).rounded_full().bg(p.accent),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.state.update(cx, |state, cx| state.navigate(route, cx))))
            .child(icon_sized(route.icon(), 18.).text_color(if active { p.accent_text } else { p.text_secondary }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(badge, |item| item.child(super::kit::tag(Tone::Info, t!("updates.desktop.newVersion"), cx)))
            .when(unsaved > 0, |item| item.child(div().size(px(7.)).flex_none().rounded_full().bg(p.accent)))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        v_flex()
            .w(px(SIDEBAR))
            .h_full()
            .flex_none()
            .px_2()
            .pb_3()
            .border_r_1()
            .border_color(p.border)
            .bg(p.bg_sidebar)
            .child(
                h_flex()
                    .window_control_area(WindowControlArea::Drag)
                    .h(px(52.))
                    .pt_3()
                    .px_3()
                    .mb_2()
                    .gap(px(10.))
                    .items_center()
                    .child(img("ds5/logo.svg").size(px(24.)))
                    .child(div().font_family(FONT_DISPLAY).font_weight(FontWeight::SEMIBOLD).child(t!("app.name"))),
            )
            .child(
                v_flex()
                    .id("navigation")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(2.))
                    .children(Route::MAIN.map(|route| self.nav_item(route, cx).into_any_element()))
                    .child(div().h(px(1.)).mx_3().my(px(6.)).bg(p.border))
                    .children(Route::APP.map(|route| self.nav_item(route, cx).into_any_element())),
            )
            .child(
                v_flex()
                    .pt_2()
                    .gap_2()
                    .child(pages::status::card(&self.state, cx))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .px_3()
                            .gap_1()
                            .text_size(TEXT_XS)
                            .text_color(p.text_tertiary)
                            .child(t!("about.basedOn"))
                            .child(external_link(
                                "credit",
                                "awalol/DS5Dongle",
                                "https://github.com/awalol/DS5Dongle",
                                cx,
                            )),
                    ),
            )
    }
}

/// Windows handles the clicks itself; hovering the middle one offers the snap
/// layouts.
fn window_controls(window: &Window, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    let maximized = window.is_maximized();
    let button = |id: &'static str, area, path: &'static str, label: SharedString, close: bool| {
        h_flex()
            .id(id)
            .window_control_area(area)
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .w(px(46.))
            .h_full()
            .items_center()
            .justify_center()
            .text_color(p.text)
            .hover(|style| {
                if close {
                    style.bg(gpui_kit::rgb(0xc42b1c)).text_color(gpui_kit::white())
                } else {
                    style.bg(p.bg_hover)
                }
            })
            .child(gpui_kit::svg().path(path).size(px(12.)).text_color(p.text))
    };
    let restore = if maximized { "ds5/window/restore.svg" } else { "ds5/window/maximize.svg" };
    let label = if maximized { t!("window.restore") } else { t!("window.maximize") };
    h_flex()
        .h(px(TITLE_BAR))
        .flex_none()
        .child(div().h_full().flex_1().window_control_area(WindowControlArea::Drag))
        .child(button("minimize", WindowControlArea::Min, "ds5/window/minimize.svg", t!("window.minimize").into(), false))
        .child(button("maximize", WindowControlArea::Max, restore, label.into(), false))
        .child(button("close", WindowControlArea::Close, "ds5/window/close.svg", t!("common.close").into(), true))
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let mut font = gpui_kit::font(FONT_TEXT);
        font.fallbacks = Some(font_fallbacks());
        h_flex()
            .size_full()
            .font(font)
            .text_size(TEXT_MD)
            .line_height(px(20.))
            .bg(p.bg_app)
            .text_color(p.text)
            .child(self.sidebar(cx))
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(window_controls(window, cx))
                    .child(div().flex_1().min_h_0().child(self.page.1.clone())),
            )
    }
}
