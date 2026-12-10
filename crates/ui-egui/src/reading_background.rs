//! The reading background: what the document area shows behind and around the pages
//! (Preferences ▸ Reading colours, and the full screen menu's background items).
//!
//! Display only. Nothing here reaches the PDF: the setting lives in the app's persisted state and
//! the picture is read from disk each session. The page colour itself comes from the
//! reading-colours setting ([`pdfcraft_render::ReadingColors`]); this module covers the area the
//! pages don't cover.

use std::path::PathBuf;

use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Ui};

/// The largest side a background picture keeps: bigger files are halved to this, so one picture
/// can't ask the GPU for more than a few megabytes. The same cap the page's own paper uses, so one
/// picture behaves the same size wherever the reader puts it.
pub const MAX_SIDE: usize = pdfcraft_render::MAX_IMAGE_SIDE as usize;

/// The "dim" canvas colour the full screen menu offers: dark enough to kill the glare around a
/// page, light enough that the page's own shadow still reads.
pub const DIM: [u8; 3] = [0x20, 0x21, 0x24];

/// What shows behind and around the pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CanvasBackground {
    /// The interface theme's pasteboard, as before the setting existed.
    #[default]
    Follow,
    /// A solid sRGB colour.
    Color([u8; 3]),
    /// A picture on disk, stretched or repeated.
    Image {
        /// The file the picture was picked from; re-read after a restart.
        path: PathBuf,
        /// Repeat at natural size instead of stretching to the window.
        tile: bool,
    },
}

impl CanvasBackground {
    /// Reads a control-channel or tool value: `follow`, `#rrggbb`, or a picture path. `tile`
    /// only means something for a path and keeps the current choice when omitted.
    /// Errors are actionable strings.
    pub fn parse(value: &str, tile: Option<bool>) -> Result<Self, String> {
        match value.trim() {
            "" => Err("the background is required: follow, #rrggbb, or a picture path".into()),
            "follow" => Ok(Self::Follow),
            v if v.starts_with('#') => Ok(Self::Color(pdfcraft_render::parse_rgb_hex("background", v)?)),
            path => Ok(Self::Image { path: PathBuf::from(path), tile: tile.unwrap_or(false) }),
        }
    }

    /// The setting's name for echoes and the accessibility label.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Follow => "follow",
            Self::Color(_) => "color",
            Self::Image { .. } => "image",
        }
    }

    /// The colour as lowercase `#rrggbb`, or `None` unless a solid colour is chosen.
    pub fn color_hex(&self) -> Option<String> {
        let Self::Color([r, g, b]) = *self else { return None };
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    }

    /// The picture's path for display, or `None`.
    pub fn path_text(&self) -> Option<String> {
        let Self::Image { path, .. } = self else { return None };
        Some(path.display().to_string())
    }

    pub fn tiles(&self) -> bool {
        matches!(self, Self::Image { tile: true, .. })
    }

    /// The setting for the persisted state. An empty or over-long path isn't stored: the restore
    /// side would only reject it.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Follow => serde_json::Value::String("follow".into()),
            Self::Color(_) => serde_json::json!({ "mode": "color", "color": self.color_hex() }),
            Self::Image { path, tile } => match path.as_os_str().to_str().filter(|p| !p.is_empty() && p.len() <= MAX_PATH_CHARS) {
                Some(p) => serde_json::json!({ "mode": "image", "path": p, "tile": tile }),
                None => serde_json::Value::String("follow".into()),
            },
        }
    }

    /// Reads back [`Self::to_json`]. Settings are untrusted: anything malformed is `Follow`.
    pub fn from_json(v: &serde_json::Value) -> Self {
        if v == &serde_json::Value::String("follow".into()) {
            return Self::Follow;
        }
        let Some(mode) = v["mode"].as_str() else { return Self::Follow };
        match mode {
            "color" => v["color"].as_str().and_then(|s| pdfcraft_render::parse_rgb_hex("background", s).ok()).map(Self::Color).unwrap_or_default(),
            "image" => match v["path"].as_str().filter(|p| !p.is_empty() && p.len() <= MAX_PATH_CHARS) {
                Some(path) => Self::Image { path: PathBuf::from(path), tile: v["tile"].as_bool().unwrap_or(false) },
                None => Self::Follow,
            },
            _ => Self::Follow,
        }
    }
}

/// The longest path the settings keep for a background picture.
const MAX_PATH_CHARS: usize = 4_096;

/// A decoded background picture, ready to draw.
pub struct CanvasImage {
    /// The file it came from; the cache key.
    pub path: PathBuf,
    pub texture: TextureHandle,
    /// Texture sides in pixels.
    pub size: [usize; 2],
}

/// Reads and decodes `path`, halving it past [`MAX_SIDE`]. The error says what the user should
/// do differently; the caller then keeps the previous background and reports it.
pub fn load_canvas_image(ctx: &egui::Context, path: &std::path::Path) -> Result<CanvasImage, String> {
    let bytes = read_file(path).map_err(|e| format!("can't read {} ({e})", path.display()))?;
    let img = craft_image_codecs::decode(&bytes).map_err(|e| format!("{} isn't a picture PdfCraft can read ({e})", path.display()))?;
    let rgba = img.convert(craft_image_codecs::ChannelLayout::Rgba, craft_image_codecs::SampleType::U8).into_data();
    let (w, h, rgba) = pdfcraft_render::halve_rgba(img.width() as usize, img.height() as usize, rgba, MAX_SIDE);
    if w == 0 || h == 0 {
        return Err(format!("{} is an empty picture", path.display()));
    }
    let color = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    let texture = ctx.load_texture("canvas-background", color, TextureOptions::LINEAR);
    Ok(CanvasImage { path: path.to_path_buf(), texture, size: [w, h] })
}

/// The bytes of a chosen file: the disk natively, where the web has no path, the file the picker
/// handed back.
#[cfg(not(target_arch = "wasm32"))]
fn read_file(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}

/// On the web, the bytes under a path from a previous session (the setting only holds paths).
#[cfg(target_arch = "wasm32")]
fn read_file(_path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no file system"))
}

/// Paints the background of the document area over `rect`, before the canvas draws, and nothing
/// otherwise: `Follow` leaves the panel's theme pasteboard showing, a colour is the pasteboard's own
/// job (`document_area_at` hands it to the canvas, which paints it around the pages and under them),
/// and a picture whose texture hasn't loaded (or belongs to another file) draws no stale image.
pub fn paint(ui: &Ui, rect: Rect, background: &CanvasBackground, image: Option<&CanvasImage>) {
    match background {
        CanvasBackground::Follow | CanvasBackground::Color(_) => {}
        CanvasBackground::Image { tile, .. } => {
            let Some(image) = image.filter(|img| img.is_for(background)) else { return };
            let painter = ui.painter_at(rect);
            let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            if !tile {
                painter.image(image.texture.id(), rect, whole, Color32::WHITE);
                return;
            }
            // Natural size, so a texture or a paper grain doesn't stretch with the window. A tiny
            // picture over a big window would mean tens of thousands of quads, so the tile grows
            // until the count fits MAX_TILES.
            let mut step = egui::vec2(image.size[0].max(1) as f32, image.size[1].max(1) as f32).max(egui::vec2(8.0, 8.0));
            let cells = |step: egui::Vec2| (rect.width() / step.x).ceil() as u64 * (rect.height() / step.y).ceil() as u64;
            if cells(step) > MAX_TILES {
                step *= (cells(step) as f64 / MAX_TILES as f64).sqrt() as f32;
            }
            let mut y = rect.min.y;
            while y < rect.max.y {
                let mut x = rect.min.x;
                while x < rect.max.x {
                    let cell = Rect::from_min_max(egui::pos2(x, y), egui::pos2((x + step.x).min(rect.max.x), (y + step.y).min(rect.max.y)));
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(cell.width() / step.x, cell.height() / step.y));
                    painter.image(image.texture.id(), cell, uv, Color32::WHITE);
                    x += step.x;
                }
                y += step.y;
            }
        }
    }
}

/// The most tiled quads one frame draws.
const MAX_TILES: u64 = 1_024;

impl CanvasImage {
    /// Whether the texture is the one this setting names: the drawing skips a background whose
    /// picture hasn't loaded yet.
    pub fn is_for(&self, background: &CanvasBackground) -> bool {
        matches!(background, CanvasBackground::Image { path, .. } if *path == self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_names_the_theme_a_colour_or_a_picture() {
        assert_eq!(CanvasBackground::parse("follow", None).unwrap(), CanvasBackground::Follow);
        assert_eq!(CanvasBackground::parse(" #202124 ", None).unwrap(), CanvasBackground::Color([0x20, 0x21, 0x24]));
        let picture = CanvasBackground::parse("a.png", Some(true)).unwrap();
        assert_eq!(picture, CanvasBackground::Image { path: PathBuf::from("a.png"), tile: true });
        assert!(picture.tiles());
        // Without a choice, a picture stretches.
        assert!(!CanvasBackground::parse("a.png", None).unwrap().tiles());
        assert_eq!(CanvasBackground::parse("#202124", None).unwrap().color_hex().as_deref(), Some("#202124"));
        for bad in ["", "   ", "#12345", "#1234567"] {
            assert!(CanvasBackground::parse(bad, None).is_err(), "{bad:?}");
        }
        // Anything else names a picture, so a path is never mistaken for a colour.
        assert_eq!(CanvasBackground::parse("C:/pics/grain.png", None).unwrap().name(), "image");
    }

    #[test]
    fn settings_round_trip_and_untrusted_values_fall_back_to_the_theme() {
        let cases = [
            CanvasBackground::Follow,
            CanvasBackground::Color([1, 2, 3]),
            CanvasBackground::Image { path: PathBuf::from("a.png"), tile: true },
            CanvasBackground::Image { path: PathBuf::from("a.png"), tile: false },
        ];
        for background in &cases {
            assert_eq!(&CanvasBackground::from_json(&background.to_json()), background, "{}", background.name());
        }
        for bad in [
            serde_json::Value::Null,
            serde_json::json!("image"),
            serde_json::json!({ "mode": "color", "color": "zzz" }),
            serde_json::json!({ "mode": "image" }),
            serde_json::json!({ "mode": "image", "path": "" }),
            serde_json::json!({ "mode": "nope" }),
        ] {
            assert_eq!(CanvasBackground::from_json(&bad), CanvasBackground::Follow, "{bad}");
        }
    }
}
