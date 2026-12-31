//! The notification window: small, topmost, in a corner of the work area. The
//! card slides in from the side of the screen and back out. It never takes focus
//! from a game.

use std::time::Duration;

use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex, Root, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, font, point, px, relative, size, Animation, AnimationExt as _, App, AppContext as _, Bounds, Context, Entity,
    FontWeight, InteractiveElement as _, IntoElement, LineFragment, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions,
};
use rust_i18n::t;

use super::kit::{icon_button, icon_sized};
use super::theme::*;
use super::state::{AppState, Route};
use crate::backend::Event;
use crate::flyout::{FlyoutKind, FlyoutPayload, Tone};
use crate::settings::Corner;

const VISIBLE: Duration = Duration::from_millis(4500);
const SLIDE: Duration = Duration::from_millis(260);
const WIDTH: Pixels = px(380.);
/// Transparent, around the card: its shadow is drawn here.
const MARGIN: Pixels = px(12.);
/// What is left for text beside the icon and the close button.
const TEXT_WIDTH: Pixels = px(380. - 24. - 14. - 36. - 12. - 36. - 2.);
const TITLE_LINE: Pixels = px(19.);
const DETAIL_LINE: Pixels = px(18.);

pub struct Flyout {
    state: Entity<AppState>,
    payload: FlyoutPayload,
    corner: Corner,
    hovered: bool,
    leaving: bool,
    _hide: Task<()>,
}

impl Flyout {
    /// Shows `payload` in place of the notification that is still up, if any.
    pub fn show(
        state: &Entity<AppState>,
        payload: FlyoutPayload,
        previous: Option<WindowHandle<Root>>,
        cx: &mut App,
    ) -> Task<Option<WindowHandle<Root>>> {
        if let Some(previous) = previous {
            let _ = previous.update(cx, |_, window, _| window.remove_window());
        }
        let Some(display) = cx.primary_display() else { return Task::ready(None) };
        let area = display.visible_bounds();
        let height = MARGIN * 2. + card_height(&payload, cx);
        // Flush with the side of the screen: the window clips the card there while
        // it slides.
        let corner = state.read(cx).settings.notify_corner;
        let origin = point(
            if corner.left() { area.left() } else { area.right() - WIDTH },
            if corner.top() { area.top() } else { area.bottom() - height },
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin, size: size(WIDTH, height) })),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: Some(display.id()),
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };
        let state = state.clone();
        let opened = cx.open_window(options, move |window, cx| {
            bare_window(window);
            let view = cx.new(|cx| {
                let hide = Self::hide_later(window, cx);
                Self { state, payload, corner, hovered: false, leaving: false, _hide: hide }
            });
            cx.new(|cx| Root::new(view, window, cx).bg(gpui_kit::transparent_black()))
        });
        cx.spawn(async move |_| opened.await.inspect_err(|error| log::warn!("flyout failed: {error}")).ok())
    }

    fn hide_later(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(VISIBLE).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.hovered {
                    this.leave(window, cx);
                }
            });
        })
    }

    /// Slides out, then closes.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving = true;
        self._hide = cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(SLIDE).await;
            let _ = cx.update(|window, _| window.remove_window());
        });
        cx.notify();
    }
}

/// Clicks must not activate the window, so a fullscreen game keeps running in
/// front. And only the card is to be seen: GPUI makes a window transparent with
/// an accent that tints it, and Windows 11 adds round corners and a shadow.
fn bare_window(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };
    let Ok(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) else {
        return;
    };
    let hwnd = handle.hwnd.get() as _;
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_NOACTIVATE as isize);
        for (attribute, value) in
            [(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND), (DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED)]
        {
            DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), 4);
        }
        clear_accent(hwnd);
    }
}

/// `SetWindowCompositionAttribute` has no header; GPUI looks it up as well.
unsafe fn clear_accent(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Attribute {
        kind: u32,
        data: *const [u32; 4],
        size: usize,
    }
    const WCA_ACCENT_POLICY: u32 = 19;
    let name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    let Some(set) = (unsafe { GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast()) }) else {
        return;
    };
    type Set = unsafe extern "system" fn(windows_sys::Win32::Foundation::HWND, *const Attribute) -> i32;
    // State 0 is "disabled"; the swap chain keeps its own transparency.
    let policy = [0u32; 4];
    let attribute = Attribute { kind: WCA_ACCENT_POLICY, data: &policy, size: size_of_val(&policy) };
    unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(set)(hwnd, &attribute) };
}

fn card_height(payload: &FlyoutPayload, cx: &App) -> Pixels {
    let lines = |text: &str, size: Pixels, weight: FontWeight| {
        let mut font = font(FONT_TEXT);
        font.weight = weight;
        font.fallbacks = Some(font_fallbacks());
        let mut wrapper = cx.text_system().line_wrapper(font, size);
        let breaks = wrapper.wrap_line(&[LineFragment::text(text)], TEXT_WIDTH, Default::default()).count();
        (breaks + 1) as f32
    };
    let mut height = px(14. * 2. + 2.) + px(16.) + TITLE_LINE * lines(&payload.title(), TEXT_MD, FontWeight::SEMIBOLD) + px(2.);
    if let Some(detail) = payload.detail() {
        height += DETAIL_LINE * lines(&detail, TEXT_SM, FontWeight::NORMAL) + px(2.);
    }
    if payload.battery_bar().is_some() {
        height += px(14.);
    }
    height
}

pub fn icon_name(payload: &FlyoutPayload) -> &'static str {
    match payload.kind {
        FlyoutKind::Connected => "gamepad-2",
        FlyoutKind::Disconnected => "unplug",
        FlyoutKind::BatteryLow => "battery-low",
        FlyoutKind::BatteryCritical => "battery-warning",
        FlyoutKind::ChargeComplete if payload.charging => "battery-charging",
        FlyoutKind::ChargeComplete => "battery-full",
        FlyoutKind::ProfileActivated | FlyoutKind::ProfileDeactivated => "layers",
        FlyoutKind::ProfileSwitchingSuspended => "pause-circle",
        FlyoutKind::UsbResources => "usb",
    }
}

impl Render for Flyout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let (accent, soft) = match self.payload.tone() {
            Tone::Neutral => (p.accent_text, p.accent_soft),
            Tone::Good => (p.success, p.success_soft),
            Tone::Warning => (p.warning_fill, p.warning_soft),
            Tone::Critical => (p.danger, p.danger_soft),
        };
        let (left, leaving) = (self.corner.left(), self.leaving);
        let bar = if self.payload.tone() == Tone::Neutral { p.success } else { accent };
        let close: Button = icon_button("flyout-close", "x", t!("common.close")).xsmall();
        div()
            .size_full()
            .overflow_hidden()
            .p(MARGIN)
            .font_family(FONT_TEXT)
            .text_color(p.text)
            .child(
                h_flex()
                    .id("flyout")
                    .size_full()
                    .relative()
                    .items_start()
                    .gap_3()
                    .p(px(14.))
                    .pr(px(36.))
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(p.border_strong)
                    .bg(p.bg_card)
                    .shadow_md()
                    .on_hover(cx.listener(|this, hovered, window, cx| {
                        this.hovered = *hovered;
                        if !hovered && !this.leaving {
                            this._hide = Self::hide_later(window, cx);
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.state.update(cx, |state, cx| {
                            // The one that says where to read on.
                            if this.payload.kind == FlyoutKind::UsbResources {
                                state.navigate(Route::Overview, cx);
                            }
                            state.app.send(Event::ShowWindow);
                        });
                        window.remove_window();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .size(px(36.))
                            .items_center()
                            .justify_center()
                            .rounded(RADIUS_MD)
                            .bg(soft)
                            .child(icon_sized(icon_name(&self.payload), 20.).text_color(accent)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(TEXT_XS)
                                    .line_height(px(16.))
                                    .text_color(p.text_tertiary)
                                    .child(t!("app.name")),
                            )
                            .child(
                                div()
                                    .line_height(TITLE_LINE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(self.payload.title())),
                            )
                            .children(self.payload.detail().map(|detail| {
                                div()
                                    .text_size(TEXT_SM)
                                    .line_height(DETAIL_LINE)
                                    .text_color(p.text_secondary)
                                    .child(SharedString::from(detail))
                            }))
                            .children(self.payload.battery_bar().map(|percent| {
                                div().mt_2().h(px(4.)).w_full().rounded_full().bg(p.bg_inset).child(
                                    div().h_full().rounded_full().bg(bar).w(relative(f32::from(percent) / 100.)),
                                )
                            })),
                    )
                    .when(self.hovered, |card| {
                        card.child(div().absolute().top_2().right_2().child(close.on_click(cx.listener(
                            |this, _, window, cx| {
                                cx.stop_propagation();
                                this.leave(window, cx);
                            },
                        ))))
                    })
                    .with_animation(
                        // Another id starts the animation anew.
                        if leaving { "flyout-out" } else { "flyout-in" },
                        Animation::new(SLIDE).with_easing(move |t| if leaving { t * t * t } else { 1. - (1. - t).powi(3) }),
                        move |card, progress| {
                            let away = if leaving { progress } else { 1. - progress };
                            card.left(WIDTH * away * if left { -1. } else { 1. })
                        },
                    ),
            )
    }
}
