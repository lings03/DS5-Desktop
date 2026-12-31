//! The line drawings of the controllers, adapted from daidr/dualsense-tester
//! (MIT). A stylesheet colours the bundled SVG for the theme and the marked
//! buttons before it is drawn.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use gpui_kit::{
    canvas, point, px, size, App, Bounds, Context, DevicePixels, Hsla, IntoElement, Pixels, RenderImage, RenderOnce,
    Rgba, Styled as _, SvgRenderer, SvgSize, Task, Window,
};

use super::assets;
use super::theme::ActivePalette as _;
use crate::shell::Model;

/// The line widths are in pixels at any size, as is the glow of a marked part.
const LINE: f32 = 2.2;
const EDGE_HAIRLINE: f32 = 1.6;
const GLOW: f32 = 6.;

/// How a button stands out. Where two share a part the later one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    /// Under the pointer, or pressed on the controller.
    Highlighted,
    Selected,
    /// What the selected one sends.
    Target,
}

/// Width divided by height.
pub fn aspect(model: Model) -> f32 {
    let (width, height) = view_box(model);
    width / height
}

fn view_box(model: Model) -> (f32, f32) {
    match model {
        Model::DualSense => (1117., 892.),
        Model::DualSenseEdge => (1313., 1037.),
    }
}

/// Fills the width it is given.
pub fn artwork(model: Model, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    Artwork { model, ink: Ink { line: p.art_line_strong, accent: p.accent, target: p.success }, parts: BTreeMap::new() }
}

/// The drawing under the button map, with marks by button id.
pub fn marked_artwork(model: Model, marks: impl IntoIterator<Item = (u8, Mark)>, cx: &App) -> impl IntoElement {
    let mut parts = BTreeMap::new();
    for (part, mark) in
        marks.into_iter().flat_map(|(button, mark)| parts_of(model, button).iter().map(move |p| (*p, mark)))
    {
        parts.entry(part).and_modify(|shown: &mut Mark| *shown = mark.max(*shown)).or_insert(mark);
    }
    let p = cx.palette();
    Artwork { model, ink: Ink { line: p.art_line, accent: p.accent, target: p.success }, parts }
}

/// The ids of the shapes that draw a button.
#[rustfmt::skip]
fn parts_of(model: Model, button: u8) -> &'static [&'static str] {
    const DUALSENSE: [&[&str]; 23] = [
        &["dpad-up"],
        &["dpad-up", "dpad-right"],
        &["dpad-right"],
        &["dpad-right", "dpad-down"],
        &["dpad-down"],
        &["dpad-down", "dpad-left"],
        &["dpad-left"],
        &["dpad-left", "dpad-up"],
        &["square"], &["cross"], &["circle"], &["triangle"],
        &["l1"], &["r1"], &["l2"], &["r2"],
        &["create", "create-icon"], &["options", "options-icon"],
        &["l3group"], &["r3group"], &["ps"], &["touchpad"], &["mute"],
    ];
    const DUALSENSE_EDGE: [&[&str]; 27] = [
        &["ActiveDPad", "DPadUp"],
        &["ActiveDPad", "DPadUp", "ActiveDPad2", "DPadRight"],
        &["ActiveDPad2", "DPadRight"],
        &["ActiveDPad2", "DPadRight", "ActiveDPad1", "DPadDown"],
        &["ActiveDPad1", "DPadDown"],
        &["ActiveDPad1", "DPadDown", "ActiveDPad3", "DPadLeft"],
        &["ActiveDPad3", "DPadLeft"],
        &["ActiveDPad3", "DPadLeft", "ActiveDPad", "DPadUp"],
        &["Active_Square", "Square"], &["Active_Cross", "Cross"],
        &["Active_Circle", "Circle"], &["Active_Triangle", "Triangle"],
        // The file calls R1 "L2" and L2 / R2 "LT" / "RT".
        &["Active_L1"], &["Active_L2"], &["Active_LT", "LT"], &["Active_RT", "RT"],
        &["Active_Create", "Create"], &["Active_Option", "Option"],
        &["LSBorder", "Active_LS"], &["RSBorder", "Active_RS"], &["PS"], &["Touchpad"], &["Active_Mute", "Mute"],
        &["Active_LFn", "LFnPattern"], &["Active_RFn", "RFnPattern"],
        &["Active_LBack", "LBack"], &["Active_RBack", "RBack"],
    ];
    let parts = match model {
        Model::DualSense => DUALSENSE.get(usize::from(button)),
        Model::DualSenseEdge => DUALSENSE_EDGE.get(usize::from(button)),
    };
    parts.copied().unwrap_or_default()
}

/// The bundled drawing with classes in place of its own colours, so that the
/// stylesheet decides: `line` is an outline, `solid` a filled shape.
fn drawing(model: Model) -> String {
    match model {
        Model::DualSense => assets::svg("dualsense.svg")
            .replace(r#"style="fill:none;stroke:#7c8aa0;stroke-width:4px;""#, r#"class="line""#)
            .replace(r#"style="fill:#7c8aa0;"#, r#"class="solid" style=""#),
        Model::DualSenseEdge => assets::svg("dualsense-edge.svg")
            .replace(r#"style="fill:none;stroke:#000;stroke-width:2.5px;""#, r#"class="line""#)
            .replace(r#"style="fill:#f25e0d;"#, r#"style=""#),
    }
}

fn hex(color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.into();
    let byte = |value: f32| (value * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b), byte(a))
}

fn mix(color: Hsla, other: Hsla, share: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (color.into(), other.into());
    let blend = |a: f32, b: f32| a * share + b * (1. - share);
    Rgba { r: blend(a.r, b.r), g: blend(a.g, b.g), b: blend(a.b, b.b), a: 1. }.into()
}

#[derive(Clone, Copy)]
struct Ink {
    line: Hsla,
    accent: Hsla,
    target: Hsla,
}

/// `width` is that of the drawing on the screen, in logical pixels.
fn stylesheet(model: Model, ink: Ink, parts: &BTreeMap<&str, Mark>, width: f32) -> String {
    let unit = view_box(model).0 / width;
    let (stroke, hairline, glow) = (LINE * unit, EDGE_HAIRLINE * unit, GLOW * unit);
    let base = hex(ink.line);
    let mut css =
        format!(".line {{ fill: none; stroke: {base}; stroke-width: {stroke:.2} }} .solid {{ fill: {base} }}");
    css += match model {
        Model::DualSense => "#t1 { display: none } #t2 { display: none }",
        Model::DualSenseEdge => {
            "#Background path { display: none } #Cover path { display: none } #TPPattern { opacity: 0.18 }"
        }
    };
    if model == Model::DualSenseEdge {
        let _ = write!(css, "#Main {{ fill: {base}; stroke: {base}; stroke-width: {hairline:.2} }}");
        for stick in ["Active_LS", "Active_RS"] {
            let _ = write!(
                css,
                "#Cover #{stick} {{ display: inline; fill: none; stroke: {base}; stroke-width: {stroke:.2} }}"
            );
        }
    }
    for (part, mark) in parts {
        let (color, fill, shine) = match mark {
            Mark::Highlighted => (mix(ink.accent, ink.line, 0.65), ink.accent.opacity(0.16), None),
            Mark::Selected => (ink.accent, ink.accent.opacity(0.3), Some(ink.accent.opacity(0.35))),
            Mark::Target => (ink.target, ink.target.opacity(0.26), Some(ink.target.opacity(0.3))),
        };
        let (color, fill) = (hex(color), hex(fill));
        if let Some(shine) = shine {
            let _ = write!(css, "#{part} {{ filter: drop-shadow(0 0 {glow:.2} {}) }}", hex(shine));
        }
        let _ = match model {
            Model::DualSenseEdge => write!(
                css,
                "#Main #{part} {{ fill: {color}; stroke: {color} }} #Main #{part}.line {{ fill: none }}
                 #Background #{part} {{ display: inline; fill: {fill} }} #Cover #{part} {{ stroke: {color} }}"
            ),
            Model::DualSense => {
                // The surface of the button: a shape of its own in a group.
                let surface = match *part {
                    "cross" | "square" | "circle" | "triangle" => {
                        format!("#{part} circle {{ fill: {fill} }} #{part} circle:first-child {{ fill: none }}")
                    }
                    part if part.starts_with("dpad") => format!("#{part} path:first-child {{ fill: {fill} }}"),
                    "l3group" | "r3group" | "ps" | "create-icon" | "options-icon" => String::new(),
                    _ => format!("#{part} {{ fill: {fill} }}"),
                };
                write!(
                    css,
                    "#{part}.line {{ stroke: {color} }} #{part} .line {{ stroke: {color} }}
                     #{part}.solid {{ fill: {color} }} #{part} .solid {{ fill: {color} }} {surface}"
                )
            }
        };
    }
    css
}

/// Everything a raster image of a drawing depends on.
#[derive(PartialEq)]
struct Key {
    model: Model,
    css: String,
    /// In device pixels.
    width: i32,
}

fn rasterize(renderer: &SvgRenderer, key: &Key) -> Option<Arc<RenderImage>> {
    let mut svg = drawing(key.model);
    let root = svg.find("<svg").and_then(|start| Some(start + svg[start..].find('>')? + 1))?;
    svg.insert_str(root, &format!("<style>{}</style>", key.css));
    let width = SvgSize::Size(size(DevicePixels(key.width), DevicePixels(0)));
    let image = renderer.parse_svg(svg.as_bytes()).and_then(|svg| renderer.render_parsed(&svg, width));
    image.inspect_err(|error| log::error!("cannot draw the controller: {error}")).ok()
}

/// The image on the screen. The next one is drawn in the background while this
/// one stays, so following the pointer neither blocks nor flickers.
#[derive(Default)]
struct Shown {
    image: Option<(Key, Arc<RenderImage>)>,
    next: Option<Task<()>>,
}

impl Shown {
    fn follow(&mut self, key: Key, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let renderer = cx.svg_renderer();
        match &self.image {
            None => self.image = rasterize(&renderer, &key).map(|image| (key, image)),
            Some((shown, _)) if *shown != key && self.next.is_none() => {
                let work =
                    cx.background_executor().spawn(async move { rasterize(&renderer, &key).map(|image| (key, image)) });
                self.next = Some(cx.spawn(async move |this, cx| {
                    let next = work.await;
                    let _ = this.update(cx, |this, cx| {
                        this.next = None;
                        if next.is_some() {
                            this.release(cx);
                            this.image = next;
                            cx.notify();
                        }
                    });
                }));
            }
            Some(_) => {}
        }
        self.image.as_ref().map(|(_, image)| image.clone())
    }

    /// The window keeps a copy in video memory until it is told.
    fn release(&mut self, cx: &mut App) {
        if let Some((_, image)) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}

#[derive(IntoElement)]
struct Artwork {
    model: Model,
    ink: Ink,
    parts: BTreeMap<&'static str, Mark>,
}

impl RenderOnce for Artwork {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = window.use_keyed_state("artwork", cx, |_, cx| {
            cx.on_release(Shown::release).detach();
            Shown::default()
        });
        let Self { model, ink, parts } = self;
        canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let width = bounds.size.width.as_f32();
                if width < 1. {
                    return None;
                }
                let css = stylesheet(model, ink, &parts, width);
                let key = Key { model, css, width: (width * window.scale_factor()).round() as i32 };
                shown.update(cx, |shown, cx| shown.follow(key, cx))
            },
            |bounds, image, window, _| {
                let Some(image) = image else { return };
                let scale = window.scale_factor();
                let pixels = image.size(0);
                // On whole device pixels when it was made for this size, else stretched for a moment.
                let fits = pixels.width.0 == (bounds.size.width.as_f32() * scale).round() as i32;
                let snap = |value: Pixels| px((value.as_f32() * scale).round() / scale);
                let area = if fits {
                    Bounds {
                        origin: point(snap(bounds.origin.x), snap(bounds.origin.y)),
                        size: pixels.map(|side| px(side.0 as f32 / scale)),
                    }
                } else {
                    bounds
                };
                if let Err(error) = window.paint_image(area, area, Default::default(), image, 0, false) {
                    log::error!("cannot show the controller: {error}");
                }
            },
        )
        .w_full()
        .aspect_ratio(aspect(model))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::rgba;

    use crate::model::remap::source_count;

    fn image(model: Model, marks: &[(&'static str, Mark)]) -> Arc<RenderImage> {
        let [line, accent, target] = [0x8a909bff, 0x0a62c2ff, 0x107c41ff].map(|color| rgba(color).into());
        let css = stylesheet(model, Ink { line, accent, target }, &marks.iter().copied().collect(), 320.);
        rasterize(&SvgRenderer::new(Arc::new(())), &Key { model, css, width: 320 }).unwrap()
    }

    #[test]
    fn every_button_has_its_shapes_and_marking_them_shows() {
        for model in [Model::DualSense, Model::DualSenseEdge] {
            let drawing = drawing(model);
            let plain = image(model, &[]);
            assert_eq!(plain.size(0).width.0, 320);
            for button in 0..source_count(model) {
                assert!(!parts_of(model, button).is_empty());
                for part in parts_of(model, button) {
                    assert!(drawing.contains(&format!(r#"id="{part}""#)), "{part}");
                    let marked = image(model, &[(part, Mark::Highlighted)]);
                    assert_ne!(marked.as_bytes(0), plain.as_bytes(0), "{part}");
                }
            }
        }
    }

    #[test]
    fn no_shape_keeps_the_colours_of_the_file() {
        for model in [Model::DualSense, Model::DualSenseEdge] {
            let drawing = drawing(model);
            assert!(!drawing.contains("stroke:#") && !drawing.contains("fill:#"), "{model:?}");
        }
    }
}
