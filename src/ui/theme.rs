//! Design tokens: one neutral ramp, one accent and three status hues used
//! sparingly, in a light and a dark set. The component library is given the
//! same colours, so its controls and ours match.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode as ComponentMode};
use gpui_kit::{px, rgba, App, FontFallbacks, Hsla, Pixels, SharedString, WindowAppearance};

use crate::i18n::{self, Language};
use crate::settings::ThemeMode;

pub const TEXT_XS: Pixels = px(11.);
pub const TEXT_SM: Pixels = px(12.);
pub const TEXT_MD: Pixels = px(14.);
pub const TEXT_LG: Pixels = px(16.);
pub const TEXT_XL: Pixels = px(20.);
pub const TEXT_2XL: Pixels = px(26.);
pub const TEXT_HERO: Pixels = px(52.);

pub const RADIUS_SM: Pixels = px(6.);
pub const RADIUS_MD: Pixels = px(8.);
pub const RADIUS_LG: Pixels = px(12.);

/// The width of a page's content column, and of an editor's.
pub const CONTENT_WIDTH: Pixels = px(880.);
pub const CONTENT_WIDE: Pixels = px(1120.);

pub const FONT_TEXT: &str = "Segoe UI Variable Text";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_MONO: &str = "Cascadia Mono";

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_app: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_card: Hsla,
    pub bg_subtle: Hsla,
    pub bg_inset: Hsla,
    pub bg_hover: Hsla,
    pub bg_pressed: Hsla,
    pub bg_selected: Hsla,
    pub bg_overlay: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub border_control: Hsla,
    pub border_control_bottom: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub text_disabled: Hsla,
    pub text_on_accent: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_pressed: Hsla,
    pub accent_text: Hsla,
    pub accent_soft: Hsla,
    pub accent_soft_strong: Hsla,
    pub focus: Hsla,
    pub success: Hsla,
    pub success_soft: Hsla,
    pub warning: Hsla,
    pub warning_fill: Hsla,
    pub warning_soft: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub art_line: Hsla,
    pub art_line_strong: Hsla,
    /// The raised segment of a segmented control.
    pub segment: Hsla,
}

fn color(value: u32) -> Hsla {
    rgba(value).into()
}

impl Palette {
    fn light() -> Self {
        Self {
            bg_app: color(0xf3f3f4ff),
            bg_sidebar: color(0xececeeff),
            bg_card: color(0xffffffff),
            bg_subtle: color(0xf7f7f8ff),
            bg_inset: color(0xefeff1ff),
            bg_hover: color(0x0000000b),
            bg_pressed: color(0x00000014),
            bg_selected: color(0x0000000f),
            bg_overlay: color(0xffffffeb),
            border: color(0x00000017),
            border_strong: color(0x0000002b),
            border_control: color(0x00000024),
            border_control_bottom: color(0x00000042),
            text: color(0x1b1b1fff),
            text_secondary: color(0x5d6068ff),
            text_tertiary: color(0x868991ff),
            text_disabled: color(0xa9abb1ff),
            text_on_accent: color(0xffffffff),
            accent: color(0x0a62c2ff),
            accent_hover: color(0x0b57aaff),
            accent_pressed: color(0x0c4d95ff),
            accent_text: color(0x0a5bb5ff),
            accent_soft: color(0x0a62c21a),
            accent_soft_strong: color(0x0a62c22e),
            focus: color(0x0a62c2ff),
            success: color(0x107c41ff),
            success_soft: color(0x107c411a),
            warning: color(0x8f5400ff),
            warning_fill: color(0xc27700ff),
            warning_soft: color(0xc277001f),
            danger: color(0xc42b1cff),
            danger_soft: color(0xc42b1c17),
            art_line: color(0x8a909bff),
            art_line_strong: color(0x5d6470ff),
            segment: color(0xffffffff),
        }
    }

    fn dark() -> Self {
        Self {
            bg_app: color(0x1d1d1fff),
            bg_sidebar: color(0x19191bff),
            bg_card: color(0x2a2a2dff),
            bg_subtle: color(0x262629ff),
            bg_inset: color(0x222225ff),
            bg_hover: color(0xffffff0e),
            bg_pressed: color(0xffffff17),
            bg_selected: color(0xffffff13),
            bg_overlay: color(0x2a2a2df0),
            border: color(0xffffff14),
            border_strong: color(0xffffff26),
            border_control: color(0xffffff1c),
            border_control_bottom: color(0xffffff2e),
            text: color(0xf3f3f5ff),
            text_secondary: color(0xb4b6bcff),
            text_tertiary: color(0x8b8e95ff),
            text_disabled: color(0x64666cff),
            text_on_accent: color(0x071827ff),
            accent: color(0x64aaffff),
            accent_hover: color(0x7ab6ffff),
            accent_pressed: color(0x559de9ff),
            accent_text: color(0x7ab6ffff),
            accent_soft: color(0x64aaff21),
            accent_soft_strong: color(0x64aaff38),
            focus: color(0x8cc0ffff),
            success: color(0x5fcf8dff),
            success_soft: color(0x5fcf8d1f),
            warning: color(0xf2b544ff),
            warning_fill: color(0xe0a030ff),
            warning_soft: color(0xf2b54421),
            danger: color(0xff8d80ff),
            danger_soft: color(0xff8d801f),
            art_line: color(0x8c929dff),
            art_line_strong: color(0xc3c8d0ff),
            segment: color(0x3a3a3eff),
        }
    }
}

pub trait ActivePalette {
    fn palette(&self) -> Palette;
}

impl ActivePalette for App {
    fn palette(&self) -> Palette {
        if self.theme().is_dark() {
            Palette::dark()
        } else {
            Palette::light()
        }
    }
}

/// The Han characters differ between the languages that use them, so each
/// needs its own font behind the Latin one.
pub fn font_fallbacks() -> FontFallbacks {
    let han = match i18n::language() {
        Language::TraditionalChinese => "Microsoft JhengHei UI",
        Language::Japanese => "Yu Gothic UI",
        _ => "Microsoft YaHei UI",
    };
    FontFallbacks::from_fonts(vec!["Segoe UI".into(), han.into()])
}

/// Applies a theme choice to every window.
pub fn apply(mode: ThemeMode, cx: &mut App) {
    let dark = match mode {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => {
            matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
        }
    };
    let (mode, p) =
        if dark { (ComponentMode::Dark, Palette::dark()) } else { (ComponentMode::Light, Palette::light()) };
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = SharedString::from(FONT_TEXT);
        theme.font_size = TEXT_MD;
        theme.radius = RADIUS_SM;
        theme.radius_lg = RADIUS_LG;
        let c = &mut theme.colors;
        // Inputs and outlined buttons are filled with it. The window paints itself.
        c.background = p.bg_card;
        c.foreground = p.text;
        c.muted = p.bg_inset;
        c.muted_foreground = p.text_secondary;
        c.border = p.border;
        c.input = p.border_control_bottom;
        c.ring = p.focus;
        c.caret = p.text;
        c.selection = p.accent_soft_strong;
        c.accent = p.bg_hover;
        c.accent_foreground = p.text;
        c.popover = p.bg_card;
        c.popover_foreground = p.text;
        c.primary = p.accent;
        c.primary_hover = p.accent_hover;
        c.primary_active = p.accent_pressed;
        c.primary_foreground = p.text_on_accent;
        c.button_primary = p.accent;
        c.button_primary_hover = p.accent_hover;
        c.button_primary_active = p.accent_pressed;
        c.button_primary_foreground = p.text_on_accent;
        c.secondary = p.bg_card;
        c.secondary_hover = p.bg_subtle;
        c.secondary_active = p.bg_inset;
        c.secondary_foreground = p.text;
        c.button = p.bg_card;
        c.button_hover = p.bg_subtle;
        c.button_active = p.bg_inset;
        c.button_foreground = p.text;
        c.button_secondary = p.bg_card;
        c.button_secondary_hover = p.bg_subtle;
        c.button_secondary_active = p.bg_inset;
        c.button_secondary_foreground = p.text;
        c.danger = p.danger;
        c.danger_foreground = p.text_on_accent;
        c.button_danger = p.danger;
        c.button_danger_foreground = p.text_on_accent;
        c.warning = p.warning_fill;
        c.success = p.success;
        c.info = p.accent;
        c.link = p.accent_text;
        c.link_hover = p.accent_text;
        c.link_active = p.accent_text;
        c.list = p.bg_card;
        c.list_hover = p.bg_hover;
        c.list_active = p.bg_selected;
        c.slider_bar = p.accent;
        c.slider_thumb = p.accent;
        c.switch = p.border_strong;
        c.switch_thumb = p.bg_card;
        c.progress_bar = p.accent;
        c.scrollbar_thumb = p.border_strong;
        c.scrollbar_thumb_hover = p.text_tertiary;
        c.title_bar = p.bg_app;
        c.group_box = p.bg_card;
    });
}
