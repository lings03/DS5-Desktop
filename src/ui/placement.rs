//! Where the user left the window: size, position and whether it was
//! maximized. The first time it has a fixed size, in the middle.

use std::path::PathBuf;

use gpui_kit::{point, px, size, App, Bounds, Pixels, Size, WindowBounds};
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "window.json";
const DEFAULT: Size<Pixels> = Size { width: px(1120.), height: px(760.) };
pub const MINIMUM: Size<Pixels> = Size { width: px(940.), height: px(620.) };

/// In logical pixels; the size to restore while maximized.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Placement {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

pub fn save(config_dir: Option<&PathBuf>, bounds: WindowBounds) {
    let (bounds, maximized) = match bounds {
        WindowBounds::Windowed(bounds) => (bounds, false),
        WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
    };
    let placement = Placement {
        x: bounds.origin.x.into(),
        y: bounds.origin.y.into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
        maximized,
    };
    let Some(dir) = config_dir else { return };
    if let Err(error) = crate::settings::write_json(&dir.join(FILE_NAME), &placement) {
        log::warn!("cannot keep the window size: {error}");
    }
}

pub fn load(config_dir: Option<&PathBuf>, cx: &App) -> WindowBounds {
    let screens: Vec<_> = cx.displays().iter().map(|display| display.visible_bounds()).collect();
    config_dir
        .and_then(|dir| std::fs::read(dir.join(FILE_NAME)).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .and_then(|placement| restore(placement, &screens))
        .unwrap_or_else(|| WindowBounds::centered(None, DEFAULT, cx))
}

/// `None` when the title bar would be on no screen, because one was unplugged
/// or its scaling changed.
fn restore(placement: Placement, screens: &[Bounds<Pixels>]) -> Option<WindowBounds> {
    let Placement { x, y, width, height, maximized } = placement;
    let bounds = Bounds {
        origin: point(px(x), px(y)),
        size: size(px(width).max(MINIMUM.width), px(height).max(MINIMUM.height)),
    };
    let title_bar = Bounds { origin: bounds.origin, size: size(bounds.size.width, px(32.)) };
    let reachable = screens.iter().any(|screen| {
        let seen = title_bar.intersect(screen);
        seen.size.width >= px(100.) && seen.size.height >= px(16.)
    });
    reachable.then_some(if maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Placement {
        Placement { x, y, width, height, maximized: false }
    }

    #[test]
    fn the_window_returns_only_to_a_screen_that_is_there() {
        let screens = [Bounds { origin: point(px(0.), px(0.)), size: size(px(1920.), px(1040.)) }];
        let WindowBounds::Windowed(bounds) = restore(at(300., 100., 1300., 800.), &screens).unwrap() else { panic!() };
        assert_eq!((bounds.origin.x, bounds.size.width, bounds.size.height), (px(300.), px(1300.), px(800.)));
        // Half off the screen is where the user put it.
        assert!(restore(at(-600., 100., 1120., 760.), &screens).is_some());
        assert!(restore(at(2400., 100., 1120., 760.), &screens).is_none(), "second screen unplugged");
        assert!(restore(at(300., -200., 1120., 760.), &screens).is_none(), "title bar above the screen");
        let WindowBounds::Windowed(small) = restore(at(0., 0., 10., 10.), &screens).unwrap() else { panic!() };
        assert_eq!(small.size, MINIMUM);
        let maximized = Placement { maximized: true, ..at(0., 0., 1120., 760.) };
        assert!(matches!(restore(maximized, &screens), Some(WindowBounds::Maximized(_))));
    }
}
