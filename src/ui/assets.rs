//! Bundled files: the icons of the pages (Lucide, ISC licence) and those the
//! component library draws itself.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/assets"]
#[include = "icons/*.svg"]
#[include = "window/*.svg"]
#[include = "*.svg"]
struct Files;

/// Ours have a prefix, so a library icon of the same name stays as it is.
const PREFIX: &str = "ds5/";

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match path.strip_prefix(PREFIX) {
            Some(own) => Ok(Files::get(own).map(|file| file.data)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

/// The text of a bundled SVG, for artwork that is recoloured before drawing.
pub fn svg(name: &str) -> String {
    Files::get(name).map(|file| String::from_utf8_lossy(&file.data).into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_load_from_both_sources() {
        for path in ["ds5/icons/house.svg", "ds5/logo.svg", "icons/check.svg"] {
            assert!(Assets.load(path).unwrap().is_some(), "{path}");
        }
        assert!(svg("dualsense.svg").contains("<svg"));
    }
}
