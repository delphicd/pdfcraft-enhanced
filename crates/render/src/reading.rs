//! The "reading colours" view setting (Acrobat's Replace Document Colors): solid text and
//! line-art paints are remapped for readability while rendering. Display only — the document
//! itself never changes. The setting flows into [`craft_pdf::raster::Options`] through
//! `RenderConfig`.

/// Every mode name [`ReadingColors::parse`] accepts, in the order the error messages list them.
/// The automation tool schema reads this, so a new preset cannot be accepted but left unlisted.
pub const MODE_NAMES: [&str; 8] =
    ["off", "black-on-white", "white-on-black", "yellow-on-black", "green-on-black", "eye-comfort", "parchment", "custom"];

/// The reading-colours setting for one document. `params: None` means off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReadingColors {
    /// The colours and flags, or `None` when the setting is off.
    pub params: Option<ReadingParams>,
}

/// Colours and flags of the reading-colours mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReadingParams {
    /// The sRGB colour that dark paints are mapped towards.
    pub text: [u8; 3],
    /// The sRGB colour that light paints are mapped towards.
    pub background: [u8; 3],
    /// When `true`, only near-black paints are mapped; lighter ones keep their colour.
    pub only_black: bool,
    /// When `true`, line-art paints are mapped in addition to text paints.
    pub line_art: bool,
}

impl ReadingColors {
    /// Black text on a white page.
    pub const BLACK_ON_WHITE: Self =
        Self { params: Some(ReadingParams { text: [0x00, 0x00, 0x00], background: [0xff, 0xff, 0xff], only_black: false, line_art: true }) };
    /// White text on a black page.
    pub const WHITE_ON_BLACK: Self =
        Self { params: Some(ReadingParams { text: [0xff, 0xff, 0xff], background: [0x00, 0x00, 0x00], only_black: false, line_art: true }) };
    /// Yellow text on a black page.
    pub const YELLOW_ON_BLACK: Self =
        Self { params: Some(ReadingParams { text: [0xff, 0xff, 0x00], background: [0x00, 0x00, 0x00], only_black: false, line_art: true }) };
    /// Green text on a black page.
    pub const GREEN_ON_BLACK: Self =
        Self { params: Some(ReadingParams { text: [0x00, 0xff, 0x00], background: [0x00, 0x00, 0x00], only_black: false, line_art: true }) };
    /// Black text on a soft green page: the low-glare reading background.
    pub const EYE_COMFORT: Self =
        Self { params: Some(ReadingParams { text: [0x1a, 0x1a, 0x1a], background: [0xc7, 0xed, 0xcc], only_black: false, line_art: true }) };
    /// Dark brown text on a warm parchment page.
    pub const PARCHMENT: Self =
        Self { params: Some(ReadingParams { text: [0x3b, 0x2f, 0x1c], background: [0xf4, 0xe8, 0xcf], only_black: false, line_art: true }) };

    /// Parses tool/settings input. `mode` is one of `off | black-on-white | white-on-black |
    /// yellow-on-black | green-on-black | eye-comfort | parchment | custom`; `custom` needs
    /// `text` and `background` as `#rrggbb`; the flags override the preset defaults when given.
    /// `off` ignores colours. Errors are actionable strings.
    pub fn parse(mode: &str, text: Option<&str>, background: Option<&str>, only_black: Option<bool>, line_art: Option<bool>) -> Result<Self, String> {
        // Every mode accepts the flags: they override the preset defaults, and are the custom
        // mode's own values.
        let with_flags = |mut colors: Self| {
            if let Some(p) = colors.params.as_mut() {
                if let Some(v) = only_black {
                    p.only_black = v;
                }
                if let Some(v) = line_art {
                    p.line_art = v;
                }
            }
            colors
        };
        match mode {
            "off" => Ok(Self::default()),
            "black-on-white" => Ok(with_flags(Self::BLACK_ON_WHITE)),
            "white-on-black" => Ok(with_flags(Self::WHITE_ON_BLACK)),
            "yellow-on-black" => Ok(with_flags(Self::YELLOW_ON_BLACK)),
            "green-on-black" => Ok(with_flags(Self::GREEN_ON_BLACK)),
            "eye-comfort" => Ok(with_flags(Self::EYE_COMFORT)),
            "parchment" => Ok(with_flags(Self::PARCHMENT)),
            "custom" => match (text, background) {
                (None, None) => Err("custom needs text and background as #rrggbb".into()),
                (None, Some(_)) => Err("custom needs text as #rrggbb".into()),
                (Some(_), None) => Err("custom needs background as #rrggbb".into()),
                (Some(text), Some(background)) => Ok(with_flags(Self {
                    params: Some(ReadingParams {
                        text: parse_rgb_hex("text", text)?,
                        background: parse_rgb_hex("background", background)?,
                        only_black: false,
                        line_art: true,
                    }),
                })),
            },
            other => Err(format!("unknown mode {other:?}; expected one of: {}", MODE_NAMES.join(", "))),
        }
    }

    /// The mode name for echoes and display: `"off"`, a preset name, or `"custom"`.
    pub fn mode_name(&self) -> &'static str {
        match self.params {
            None => "off",
            Some(params) => {
                if Some(params) == Self::BLACK_ON_WHITE.params {
                    "black-on-white"
                } else if Some(params) == Self::WHITE_ON_BLACK.params {
                    "white-on-black"
                } else if Some(params) == Self::YELLOW_ON_BLACK.params {
                    "yellow-on-black"
                } else if Some(params) == Self::GREEN_ON_BLACK.params {
                    "green-on-black"
                } else if Some(params) == Self::EYE_COMFORT.params {
                    "eye-comfort"
                } else if Some(params) == Self::PARCHMENT.params {
                    "parchment"
                } else {
                    "custom"
                }
            }
        }
    }

    /// The text colour as lowercase `#rrggbb`, or `None` when off.
    pub fn text_hex(&self) -> Option<String> {
        self.params.map(|p| rgb_hex(p.text))
    }

    /// The background colour as lowercase `#rrggbb`, or `None` when off.
    pub fn background_hex(&self) -> Option<String> {
        self.params.map(|p| rgb_hex(p.background))
    }

    /// Custom colours with this page background and an ink that reads on it: the shape the
    /// "custom eye comfort colour" dialog applies when the ink follows the page. Flags match the
    /// solid presets, so a chosen colour behaves like the built-in ones.
    pub fn with_background(background: [u8; 3]) -> Self {
        Self { params: Some(ReadingParams { text: readable_text_on(background), background, only_black: false, line_art: true }) }
    }
}

impl From<ReadingParams> for craft_pdf::raster::ColorReplacement {
    fn from(p: ReadingParams) -> Self {
        craft_pdf::raster::ColorReplacement { text: p.text, background: p.background, only_black: p.only_black, line_art: p.line_art }
    }
}

/// A picture the reader puts under the page as its background instead of a solid colour. The bytes are
/// the picture as decoded, at its own size, in straight (not premultiplied) RGBA8, row-major; the
/// caller caps how big a picture reaches here.
///
/// This is a display setting only, like [`ReadingColors`]: it rides on the raster, never into the
/// document, and a print preview renders without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingImage {
    /// RGBA8 bytes: `width * height * 4` of them.
    pub rgba: std::sync::Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    /// Repeat the picture at its own size across the page, rather than stretching one copy over it.
    pub tile: bool,
}

/// The largest picture accepted as page paper: 2048 per side is 16 MB of bytes, more than any page
/// shows at the sizes the viewer rasterizes at, and small enough that a render pass over a page of
/// pixels stays off the UI thread's critical path.
pub const MAX_IMAGE_SIDE: u32 = 2048;

impl ReadingImage {
    /// The picture from decoded bytes, sized and shaped as this type requires. `None` when the size
    /// doesn't match the bytes, when a side is zero, or when a side passes [`MAX_IMAGE_SIDE`] — a
    /// caller that has a bigger picture halves it first, so a 60-megapixel photo cannot stall a render.
    #[must_use]
    pub fn new(rgba: std::sync::Arc<[u8]>, width: u32, height: u32, tile: bool) -> Option<Self> {
        if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
            return None;
        }
        let words = u64::from(width).checked_mul(u64::from(height))?;
        if rgba.len() as u64 != words.checked_mul(4)? {
            return None;
        }
        Some(Self { rgba, width, height, tile })
    }

    /// The same picture, stretched (`false`) or repeated (`true`). Shares the bytes, so switching the
    /// way a paper covers a page costs nothing.
    #[must_use]
    pub fn tiled(&self, tile: bool) -> Self {
        Self { rgba: self.rgba.clone(), width: self.width, height: self.height, tile }
    }

    /// The picture's own average colour, sampled on a stride so the answer costs a bounded amount
    /// whatever the picture's size. The dialog reads it for the ink colour and the contrast it can
    /// promise: with a picture as the page, the page's colour is a range, and the range's middle is
    /// what a reader judges readability against.
    #[must_use]
    pub fn mean_colour(&self) -> [u8; 3] {
        let pixels = (self.width as usize) * (self.height as usize);
        // At most a few thousand samples: enough for an average, cheap enough to run every frame.
        let step = (pixels / 4096).max(1);
        let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
        let mut at = 0usize;
        while at < pixels {
            let Some([cr, cg, cb, ca]) = self.pixel(at) else { break };
            // A transparent corner of a picture is not part of its colour: a fully clear pixel would
            // pull an otherwise bright paper toward black and ask for white ink.
            if ca > 0 {
                r += u64::from(cr);
                g += u64::from(cg);
                b += u64::from(cb);
                n += 1;
            }
            at += step;
        }
        if n == 0 {
            return [0xff, 0xff, 0xff];
        }
        [(r / n) as u8, (g / n) as u8, (b / n) as u8]
    }

    /// The picture's RGBA8 bytes at pixel `i`, or `None` past its data. Never panics on a malformed
    /// length: [`Self::new`] checked it, and a hand-built value still only reads inside it.
    fn pixel(&self, i: usize) -> Option<[u8; 4]> {
        let at = i.checked_mul(4)?;
        let b = self.rgba.get(at..at + 4)?;
        Some([b[0], b[1], b[2], b[3]])
    }
}

/// Halves a `w`×`h` RGBA buffer until both sides fit `max_side`. Averaging 2×2 blocks keeps a
/// downscaled picture smooth; an odd trailing row or column is dropped so the indexing stays exact.
/// Shared by everything that turns a file's picture into something small enough to draw or lay under
/// a page (the canvas background, the page's paper), so one limit governs both.
#[must_use]
pub fn halve_rgba(mut w: usize, mut h: usize, mut rgba: Vec<u8>, max_side: usize) -> (usize, usize, Vec<u8>) {
    while (w > max_side || h > max_side) && w > 1 && h > 1 {
        let out_w = w / 2;
        let out_h = h / 2;
        let mut out = vec![0u8; out_w * out_h * 4];
        for oy in 0..out_h {
            for ox in 0..out_w {
                let src = |x: usize, y: usize| (y * w + x) * 4;
                let mut sum = [0u16; 4];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let i = src(ox * 2 + dx, oy * 2 + dy);
                        // The buffer is the caller's own at w×h×4, and the indices stay inside it;
                        // `get` keeps the loop total even if a caller passes a short buffer.
                        if let Some(px) = rgba.get(i..i + 4) {
                            for (slot, value) in sum.iter_mut().zip(px) {
                                *slot += u16::from(*value);
                            }
                        }
                    }
                }
                let o = (oy * out_w + ox) * 4;
                for (slot, total) in out[o..o + 4].iter_mut().zip(sum) {
                    *slot = (total / 4) as u8;
                }
            }
        }
        rgba = out;
        w = out_w;
        h = out_h;
    }
    (w, h, rgba)
}

/// A pixel this far (or nearer) from the page's own colour, in any channel, is the page's background:
/// the clear, or a page that paints a white or tinted box over it. Past `KEY_KEEP` a pixel is the
/// document's own and is left alone. Between them the paper shows through by degrees, so anti-aliased
/// text keeps its shape instead of growing a hard halo.
const KEY_PAGE: i32 = 6;
/// See [`KEY_PAGE`].
const KEY_KEEP: i32 = 26;

/// Lays a [`ReadingImage`] under a rendered page: every pixel that is the page's own background colour
/// becomes the paper, and everything the document painted stays. `page` is the colour the page cleared
/// to — the reading background, or plain white with reading colours off.
///
/// Geometry is in device pixels: `raster` is this buffer's own size, `full` the whole page's size at
/// this scale, and `origin` where this raster begins inside that page (its top-left for a whole-page
/// render, the tile's corner for a tile) — so a page rendered in tiles assembles into one continuous
/// picture. Stretched, one copy of the picture covers the page; tiled, it repeats at one of its pixels
/// per PDF point, so it scales with the page the way printed paper does.
pub fn underlay(
    image: &ReadingImage,
    page: [u8; 3],
    raster: [u32; 2],
    full: [u32; 2],
    origin: [u32; 2],
    scale: f32,
    pixels: &mut crate::pixels::Pixels,
) {
    let (cols, rows) = (raster[0] as usize, raster[1] as usize);
    let (iw, ih) = (image.width as usize, image.height as usize);
    if cols == 0 || rows == 0 || full[0] == 0 || full[1] == 0 || pixels.len() < cols.saturating_mul(rows).saturating_mul(4) {
        return;
    }
    // One picture pixel per PDF point when tiled; one copy spread across the page when stretched. Both
    // carried as a fixed step along a row, so a page of pixels costs an add per pixel, not a division.
    let (step_x, step_y) = if image.tile {
        let per = if scale.is_finite() && scale > 0.0 { f64::from(1.0 / scale) } else { 1.0 };
        (per, per)
    } else {
        (
            iw.saturating_sub(1) as f64 / f64::from(full[0].saturating_sub(1).max(1)),
            ih.saturating_sub(1) as f64 / f64::from(full[1].saturating_sub(1).max(1)),
        )
    };
    let [pr, pg, pb] = page;
    for (row, line) in pixels.bytes_mut().chunks_exact_mut(cols * 4).take(rows).enumerate() {
        let iy = map_axis(f64::from(origin[1]) + f64::from(row as u32) * step_y, ih, image.tile);
        // A row is exactly `cols` pixels wide, so splitting it by fours leaves no remainder.
        for (col, px) in line.chunks_mut(4).enumerate() {
            let ix = map_axis(f64::from(origin[0]) + f64::from(col as u32) * step_x, iw, image.tile);
            let Some([ar, ag, ab, aa]) = image.pixel(iy * iw + ix) else { continue };
            let (br, bg, bb, ba) = (px[0], px[1], px[2], px[3]);
            // The paper premultiplied: the raster is premultiplied, and a weighted sum of two
            // premultiplied colours is their valid premultiplied blend.
            let paper = [ar, ag, ab].map(|c| u32::from(c) * u32::from(aa) / 255);
            // Nothing painted here, so the paper shows whole regardless of its colour. Otherwise
            // compare the page's colour against what the pixel *is*, not its alpha-weighted bytes: a
            // half-transparent tint over the page is the same colour, merely lighter.
            let near = if ba == 0 {
                0
            } else {
                let own = [br, bg, bb].map(|c| u32::from(c) * 255 / u32::from(ba));
                (u64::from(own[0]).abs_diff(u64::from(pr)) as i32)
                    .max(u64::from(own[1]).abs_diff(u64::from(pg)) as i32)
                    .max(u64::from(own[2]).abs_diff(u64::from(pb)) as i32)
            };
            if near > KEY_KEEP {
                continue;
            }
            // 0 at the page's own colour, 1 at the keep threshold: how much of the document stays.
            let keep = if near <= KEY_PAGE { 0.0 } else { f64::from(near - KEY_PAGE) / f64::from(KEY_KEEP - KEY_PAGE) };
            let mix = |painted: u32, paper: u32| (f64::from(painted) * keep + f64::from(paper) * (1.0 - keep)).round().clamp(0.0, 255.0) as u8;
            px[0] = mix(u32::from(br), paper[0]);
            px[1] = mix(u32::from(bg), paper[1]);
            px[2] = mix(u32::from(bb), paper[2]);
            px[3] = mix(u32::from(ba), u32::from(aa));
        }
    }
}

/// Which picture pixel lands on page coordinate `at` along an axis `len` pixels wide: wrapped when the
/// paper repeats, clamped to its edges when one copy is stretched. `len` is at least 1 by [`ReadingImage::new`].
fn map_axis(at: f64, len: usize, tile: bool) -> usize {
    let at = at.round();
    if tile { at.rem_euclid(len as f64).min((len - 1) as f64) as usize } else { at.clamp(0.0, (len - 1) as f64) as usize }
}

/// Parses a colour given as `#rrggbb` — exactly this shape, either case of digits. The error
/// names the argument and the expected shape. Also used for the canvas background colour.
pub fn parse_rgb_hex(name: &str, value: &str) -> Result<[u8; 3], String> {
    let invalid = || format!("invalid {name} colour {value:?}; expected #rrggbb (six hex digits, e.g. #00ff00)");
    let Some(digits) = value.strip_prefix('#') else { return Err(invalid()) };
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut rgb = [0u8; 3];
    for (i, channel) in rgb.iter_mut().enumerate() {
        // Length and charset are checked above, so the parse cannot actually fail; the mapping
        // only keeps it total without panicking.
        *channel = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).map_err(|_| invalid())?;
    }
    Ok(rgb)
}

/// Formats sRGB bytes as lowercase `#rrggbb`.
pub fn rgb_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// The lowest contrast body text should have against its page (WCAG 2.2 AA for normal text).
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// WCAG relative luminance of an sRGB colour (0 for black, 1 for white).
fn luminance(rgb: [u8; 3]) -> f32 {
    let channel = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = rgb;
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// The contrast ratio between two sRGB colours, 1 (identical) to 21 (black on white), as WCAG
/// defines it. Used to tell the reader whether a colour they picked is still readable.
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// The ink that reads best on `background`: one of the soft near-black or near-white the reading
/// presets use when either clears the body-text ratio, so a page stays low-glare. A mid-tone page
/// gives neither of them 4.5:1, so it falls back to whichever of pure black or pure white reads
/// better on it — the worst case of which is still 4.58:1.
pub fn readable_text_on(background: [u8; 3]) -> [u8; 3] {
    let dark = [0x1a, 0x1a, 0x1a];
    let light = [0xf2, 0xf2, 0xf2];
    let ratio = |ink: [u8; 3]| contrast_ratio(ink, background);
    let soft = if ratio(dark) >= ratio(light) { dark } else { light };
    if ratio(soft) >= MIN_TEXT_CONTRAST {
        return soft;
    }
    let black = [0x00, 0x00, 0x00];
    let white = [0xff, 0xff, 0xff];
    if ratio(black) >= ratio(white) { black } else { white }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::Pixels;

    /// A page colour written the way the dialog and the tools write it.
    fn rgb(hex: &str) -> [u8; 3] {
        parse_rgb_hex("colour", hex).expect("a test colour")
    }

    #[test]
    fn parse_round_trips_every_mode() {
        let off = ReadingColors::parse("off", None, None, None, None).unwrap();
        assert_eq!(off, ReadingColors::default());
        assert_eq!(off.mode_name(), "off");
        assert_eq!(off.text_hex(), None);
        assert_eq!(off.background_hex(), None);
        // `off` ignores colour and flag arguments.
        assert_eq!(ReadingColors::parse("off", Some("zzz"), Some("#000000"), Some(true), Some(false)).unwrap(), off);

        for (mode, text, background) in [
            ("black-on-white", "#000000", "#ffffff"),
            ("white-on-black", "#ffffff", "#000000"),
            ("yellow-on-black", "#ffff00", "#000000"),
            ("green-on-black", "#00ff00", "#000000"),
            ("eye-comfort", "#1a1a1a", "#c7edcc"),
            ("parchment", "#3b2f1c", "#f4e8cf"),
        ] {
            let colors = ReadingColors::parse(mode, None, None, None, None).unwrap();
            assert_eq!(colors.mode_name(), mode, "{mode}");
            assert_eq!(colors.text_hex().as_deref(), Some(text), "{mode}");
            assert_eq!(colors.background_hex().as_deref(), Some(background), "{mode}");
            let params = colors.params.unwrap();
            assert!(!params.only_black && params.line_art, "{mode}");
        }

        // The flags override the preset defaults; a changed preset is no longer one.
        let overridden = ReadingColors::parse("white-on-black", None, None, Some(true), Some(false)).unwrap();
        let params = overridden.params.unwrap();
        assert!(params.only_black && !params.line_art);
        assert_eq!(overridden.mode_name(), "custom");

        // `custom` takes either case of hex and echoes lowercase.
        let custom = ReadingColors::parse("custom", Some("#AaBbCc"), Some("#123456"), Some(true), None).unwrap();
        assert_eq!(custom.mode_name(), "custom");
        assert_eq!(custom.text_hex().as_deref(), Some("#aabbcc"));
        assert_eq!(custom.background_hex().as_deref(), Some("#123456"));
        let params = custom.params.unwrap();
        assert!(params.only_black && params.line_art);
    }

    #[test]
    fn soft_presets_read_dark_on_light_without_a_glare() {
        // The eye-comfort and parchment pages are dark text on a light page, but not the full
        // white of `black-on-white`: the point of these presets is a dimmer paper.
        let luminance = |rgb: [u8; 3]| 0.2126 * f32::from(rgb[0]) + 0.7152 * f32::from(rgb[1]) + 0.0722 * f32::from(rgb[2]);
        for colors in [ReadingColors::EYE_COMFORT, ReadingColors::PARCHMENT] {
            let params = colors.params.unwrap();
            assert!(luminance(params.text) < luminance(params.background), "{} is not dark-on-light", colors.mode_name());
            assert!(luminance(params.background) < luminance([0xff, 0xff, 0xff]) - 10.0, "{} still glares", colors.mode_name());
        }
    }

    #[test]
    fn parse_rejects_unknown_mode() {
        assert_eq!(
            ReadingColors::parse("nope", None, None, None, None),
            Err(format!("unknown mode \"nope\"; expected one of: {}", MODE_NAMES.join(", ")))
        );
    }

    #[test]
    fn every_listed_mode_reports_the_name_it_was_parsed_from() {
        for name in MODE_NAMES {
            let colors = match name {
                "custom" => ReadingColors::parse(name, Some("#112233"), Some("#eeffff"), None, None).unwrap(),
                other => ReadingColors::parse(other, None, None, None, None).unwrap(),
            };
            assert_eq!(colors.mode_name(), name, "{name} echoes a different mode");
        }
    }

    #[test]
    fn parse_rejects_malformed_hex() {
        for bad in ["zzz", "000000", "#000", "#0000000", "#00g000", ""] {
            assert_eq!(
                ReadingColors::parse("custom", Some(bad), Some("#000000"), None, None),
                Err(format!("invalid text colour {bad:?}; expected #rrggbb (six hex digits, e.g. #00ff00)")),
                "{bad}"
            );
        }
        assert_eq!(
            ReadingColors::parse("custom", Some("#000000"), Some("ffffff"), None, None),
            Err("invalid background colour \"ffffff\"; expected #rrggbb (six hex digits, e.g. #00ff00)".to_string())
        );
    }

    #[test]
    fn parse_rejects_custom_missing_colours() {
        assert_eq!(ReadingColors::parse("custom", None, None, None, None), Err("custom needs text and background as #rrggbb".to_string()));
        assert_eq!(ReadingColors::parse("custom", None, Some("#000000"), None, None), Err("custom needs text as #rrggbb".to_string()));
        assert_eq!(ReadingColors::parse("custom", Some("#000000"), None, None, None), Err("custom needs background as #rrggbb".to_string()));
    }

    #[test]
    fn the_solid_presets_read_at_body_text_contrast() {
        // The readability the dialog promises isn't a new idea: every built-in page already meets it,
        // so a reader moving from a preset to a chosen colour doesn't lose ground.
        for colors in [
            ReadingColors::BLACK_ON_WHITE,
            ReadingColors::WHITE_ON_BLACK,
            ReadingColors::YELLOW_ON_BLACK,
            ReadingColors::GREEN_ON_BLACK,
            ReadingColors::EYE_COMFORT,
            ReadingColors::PARCHMENT,
        ] {
            let p = colors.params.unwrap();
            assert!(contrast_ratio(p.text, p.background) >= MIN_TEXT_CONTRAST, "{} is hard to read", colors.mode_name());
        }
    }

    #[test]
    fn an_auto_ink_reads_on_any_page_colour() {
        // Whatever page the picker can land on, the derived ink keeps body-text contrast: the
        // mid-tones are where a pleasant colour would otherwise turn into unreadable text.
        let mut worst = (f32::MAX, [0u8; 3], [0u8; 3]);
        for channel in 0..=255usize {
            let grey = [channel as u8; 3];
            let tint = [channel as u8, 0x80, 255 - channel as u8];
            for page in [grey, tint] {
                let ink = readable_text_on(page);
                let ratio = contrast_ratio(ink, page);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{ink:?} on {page:?} is only {ratio:.2}");
                if ratio < worst.0 {
                    worst = (ratio, ink, page);
                }
            }
        }
        // The picker is deterministic, and never the page's own colour.
        assert_eq!(readable_text_on(rgb("#c7edcc")), readable_text_on(rgb("#c7edcc")));
        assert_ne!(worst.1, worst.2);
        assert!(worst.0 >= MIN_TEXT_CONTRAST, "worst case {}", worst.0);
    }

    #[test]
    fn a_chosen_page_colour_reports_itself_as_custom() {
        let colors = ReadingColors::with_background(rgb("#d7e3ef"));
        assert_eq!(colors.mode_name(), "custom");
        assert_eq!(colors.background_hex().as_deref(), Some("#d7e3ef"));
        let p = colors.params.unwrap();
        assert!(!p.only_black && p.line_art, "a chosen colour remaps what the presets remap");
        // Reaching a preset's exact colours reads as that preset, not as a third thing.
        assert_eq!(ReadingColors::with_background(rgb("#c7edcc")), ReadingColors::EYE_COMFORT);
    }

    /// A raster as the type stores it: one word per pixel, its bytes in R, G, B, A memory order.
    fn pack(rgb: [u8; 3], a: u8) -> u32 {
        u32::from(rgb[0]) | u32::from(rgb[1]) << 8 | u32::from(rgb[2]) << 16 | u32::from(a) << 24
    }

    fn unpack(word: u32) -> ([u8; 3], u8) {
        ([word as u8, (word >> 8) as u8, (word >> 16) as u8], (word >> 24) as u8)
    }

    /// A one-colour picture, `side` by `side`.
    fn flat(colour: [u8; 3], side: u32, tile: bool) -> ReadingImage {
        let bytes: Vec<u8> = (0..side * side).flat_map(|_| [colour[0], colour[1], colour[2], 255]).collect();
        ReadingImage::new(bytes.into(), side, side, tile).expect("a test picture")
    }

    #[test]
    fn a_picture_over_the_limit_halves_by_averaging() {
        // Two greys in a 4×4 field: halving to 2 keeps each block's mean, and the alpha.
        let mut rgba = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                let v = if x < 2 && y < 2 {
                    60
                } else if x >= 2 && y >= 2 {
                    180
                } else {
                    120
                };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let (w, h, out) = halve_rgba(4, 4, rgba.clone(), 2);
        assert_eq!((w, h), (2, 2));
        assert_eq!(&out[0..4], &[60, 60, 60, 255], "the top-left block");
        assert_eq!(&out[4..8], &[120, 120, 120, 255]);
        assert_eq!(&out[8..12], &[120, 120, 120, 255]);
        assert_eq!(&out[12..16], &[180, 180, 180, 255]);
        // Under the limit the buffer is untouched, and an odd side drops its last row and column.
        let (w, h, same) = halve_rgba(4, 4, rgba, 4);
        assert_eq!((w, h), (4, 4));
        assert_eq!(same.len(), 64);
        let (w, h, _) = halve_rgba(5, 5, vec![7u8; 100], 2);
        assert_eq!((w, h), (2, 2), "an odd edge drops");
    }

    #[test]
    fn a_paper_accepts_only_a_picture_whose_bytes_match_its_size() {
        // 2x2 opaque.
        let good: Vec<u8> = (0..4).flat_map(|_| [1, 2, 3, 255]).collect();
        assert!(ReadingImage::new(good.clone().into(), 2, 2, false).is_some());
        // A byte length that isn't a whole picture, a side with no pixels, a side past the cap: all
        // refused rather than rendered as a torn or oversized page.
        assert!(ReadingImage::new(good[..6].into(), 2, 2, false).is_none());
        assert!(ReadingImage::new(good[..8].into(), 2, 1, false).is_some(), "a 2x1 strip is 8 bytes");
        assert!(ReadingImage::new(good.clone().into(), 0, 2, false).is_none());
        assert!(ReadingImage::new(good.into(), MAX_IMAGE_SIDE + 1, 1, false).is_none());
        assert!(ReadingImage::new(vec![0u8; (MAX_IMAGE_SIDE as usize) * 4].into(), MAX_IMAGE_SIDE, 1, false).is_some());
    }

    #[test]
    fn the_mean_colour_ignores_what_the_picture_leaves_clear() {
        // A paper with white fibre on a fully transparent field is white paper: counting the clear
        // corners as black would ask the dialog for light ink on a page that reads bright.
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xff, 0xff, 255]);
        }
        for _ in 0..4 {
            bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0]);
        }
        let picture = ReadingImage::new(bytes.into(), 4, 2, false).expect("a test picture");
        assert_eq!(picture.mean_colour(), [0xff, 0xff, 0xff]);
        let all_clear = ReadingImage::new(vec![0u8; 16].into(), 2, 2, false).expect("a test picture");
        assert_eq!(all_clear.mean_colour(), [0xff, 0xff, 0xff], "an empty picture cannot be a dark page");
    }

    #[test]
    fn a_paper_replaces_the_page_and_leaves_the_document_alone() {
        let page = [0xff, 0xff, 0xff];
        let paper = [0x10, 0x20, 0x30];
        let mut pixels = Pixels::from(vec![pack(page, 255), pack([0, 0, 0], 255), pack(page, 0), pack(page, 255)]);
        underlay(&flat(paper, 2, false), page, [2, 2], [2, 2], [0, 0], 1.0, &mut pixels);
        let words = pixels.into_words();
        assert_eq!(unpack(words[0]), (paper, 255), "the page's own colour becomes the paper");
        assert_eq!(unpack(words[1]), ([0, 0, 0], 255), "ink the document painted stays ink");
        assert_eq!(unpack(words[2]), (paper, 255), "nothing painted at all shows the paper");
        assert_eq!(unpack(words[3]), (paper, 255));
    }

    #[test]
    fn a_soft_edge_blends_into_the_paper_instead_of_losing_its_shape() {
        // Antialiased ink is the page colour at its edges. Hard-replacing anything but the exact
        // colour would leave every glyph wearing the paper's colour as a halo; hard-keeping it would
        // leave a grey outline where the paper shows.
        let page = [0xff, 0xff, 0xff];
        let paper = [0x40, 0x80, 0x40];
        let shades = [[0xfc, 0xfc, 0xfc], [0xe8, 0xe8, 0xe8], [0x80, 0x80, 0x80]];
        let mut pixels = Pixels::from(shades.iter().map(|s| pack(*s, 255)).collect::<Vec<_>>());
        underlay(&flat(paper, 1, false), page, [3, 1], [3, 1], [0, 0], 1.0, &mut pixels);
        let words = pixels.into_words();
        let nearer = unpack(words[0]);
        assert!(nearer.0.iter().zip(&paper).all(|(got, want)| (i32::from(*got) - i32::from(*want)).abs() <= 1), "{nearer:?} should be paper");
        let edge = unpack(words[1]);
        assert!(edge.0.iter().zip(&paper).all(|(got, want)| *got > *want), "{edge:?} should let the paper through");
        assert!(edge.0.iter().all(|got| *got < 0xe8), "{edge:?} should still hold most of its own ink");
        assert_eq!(unpack(words[2]), (shades[2], 255), "grey body ink is the document, not the page");
    }

    #[test]
    fn a_translucent_paper_keeps_the_picture_s_own_alpha() {
        // The raster is premultiplied, and so is the result: a paper that is half transparent over a
        // cleared pixel must stay half transparent, or a watermark picture turns the page opaque.
        let page = [0xff, 0xff, 0xff];
        let bytes: Vec<u8> = (0..4).flat_map(|_| [0x80, 0x80, 0x80, 128]).collect();
        let picture = ReadingImage::new(bytes.into(), 2, 2, false).expect("a test picture");
        let mut pixels = Pixels::from(vec![0u32; 4]);
        underlay(&picture, page, [2, 2], [2, 2], [0, 0], 1.0, &mut pixels);
        for word in pixels.into_words() {
            let (rgb, a) = unpack(word);
            assert_eq!(a, 128, "the paper's own alpha survives");
            assert!(rgb.iter().all(|c| *c <= a), "{rgb:?} over alpha {a} is not premultiplied");
            assert!(rgb.iter().all(|c| (i32::from(*c) - 0x80 * 128 / 255).abs() <= 1), "{rgb:?} should be the paper premultiplied");
        }
    }

    #[test]
    fn a_tiled_paper_repeats_at_one_picture_pixel_per_pdf_point() {
        let page = [0xff, 0xff, 0xff];
        let bytes: Vec<u8> = [[10u8, 10, 10], [20, 20, 20], [30, 30, 30]].iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
        let picture = ReadingImage::new(bytes.into(), 3, 1, true).expect("a test picture");
        let strip = |scale: f32, cols: u32| {
            let mut pixels = Pixels::from(vec![pack(page, 255); cols as usize]);
            underlay(&picture, page, [cols, 1], [cols, 1], [0, 0], scale, &mut pixels);
            pixels.into_words().into_iter().map(|w| unpack(w).0[0]).collect::<Vec<_>>()
        };
        assert_eq!(strip(1.0, 6), vec![10, 20, 30, 10, 20, 30], "one picture pixel per point, wrapping");
        let zoomed = strip(3.0, 18);
        assert_eq!(&zoomed[..9], &zoomed[9..], "at 3x the paper repeats every 3 points, not every 3 pixels");
        assert!(zoomed.windows(3).any(|w| w == [20, 20, 20]), "a picture pixel covers three device pixels at 3x");
    }

    #[test]
    fn one_picture_spans_a_page_whose_tiles_are_rendered_apart() {
        // The canvas renders a big page as tiles. A stretched picture that restarted in each tile
        // would show as a grid of copies; the mapping is by page position, so the pieces must join.
        let page = [0xff, 0xff, 0xff];
        let bytes: Vec<u8> = (0..8)
            .flat_map(|i| {
                let c = [20u8, 40, 60].map(|base| base + i as u8 * 8);
                [c[0], c[1], c[2], 255]
            })
            .collect();
        let picture = ReadingImage::new(bytes.into(), 4, 2, false).expect("a test picture");
        let row = |cols: u32, origin: [u32; 2]| {
            let mut pixels = Pixels::from(vec![pack(page, 255); (cols * 2) as usize]);
            underlay(&picture, page, [cols, 2], [4, 2], origin, 1.0, &mut pixels);
            pixels.into_words()
        };
        let whole = row(4, [0, 0]);
        let halves = [row(2, [0, 0]), row(2, [2, 0])];
        for (col, want) in whole.iter().enumerate() {
            let (x, y) = (col as u32 % 4, col as u32 / 4);
            let got = halves[(x / 2) as usize][(x % 2 + y * 2) as usize];
            assert_eq!(got, *want, "tile pixel at {x},{y} differs from the same page rendered whole");
        }
        assert_ne!(whole[0], whole[3], "a stretched picture has to vary across the page for this to mean anything");
    }
}
