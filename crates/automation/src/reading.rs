//! Reading colours: Acrobat's Replace Document Colors as a tool (#897, app-agents.md rule 14).
//!
//! A per-document view setting: solid text and line-art paints remap for readability and the
//! page clears to the setting's background when rendering. The file itself never changes.
//!
//! The page can also wear a picture instead of one solid colour. The same file rules apply as
//! everywhere else here: a path resolves inside the automation roots, so a headless caller reads
//! the picture the reader reads (rule 14).

use std::sync::Arc;

use pdfcraft_engine::DocId;
use pdfcraft_render::{ReadingColors, ReadingImage};
use serde_json::{Value, json};

use crate::{Args, Automation, Result, ToolError};

/// The values that take the page's picture off.
const PICTURE_OFF: [&str; 3] = ["none", "off", "clear"];

impl Automation {
    /// Set the document's reading colours. Colours are only meaningful with `mode: "custom"`;
    /// `parse` enforces the rest and its errors are actionable.
    pub(crate) fn view_reading_colors(&mut self, a: &Args) -> Result<Value> {
        let id = self.doc(a)?.id;
        let Some(mode) = a.opt_str("mode")? else {
            return Err(ToolError::InvalidArgs(format!("mode is required (one of: {})", pdfcraft_render::MODE_NAMES.join(", "))));
        };
        let colors = ReadingColors::parse(mode, a.opt_str("text")?, a.opt_str("background")?, a.opt_bool("only_black")?, a.opt_bool("line_art")?)
            .map_err(ToolError::InvalidArgs)?;
        if self.session.set_reading_colors(id, colors) {
            // Cached renderers baked the old setting into their config; page_render must re-read it.
            self.renderers.remove(&id);
        }
        let picture = self.set_reading_picture(a, id)?;
        Ok(json!({
            "mode": colors.mode_name(),
            "text": colors.text_hex(),
            "background": colors.background_hex(),
            "only_black": colors.params.is_some_and(|p| p.only_black),
            "line_art": colors.params.is_some_and(|p| p.line_art),
            "image": picture.as_ref().map(picture_summary),
        }))
    }

    /// The page's paper, as `image` and `image_tile` ask for it. Absent arguments leave the picture
    /// in use alone, and the result reports what the document ends up wearing, so a caller that only
    /// asked about colours still sees the picture it didn't touch.
    fn set_reading_picture(&mut self, a: &Args, id: DocId) -> Result<Option<Arc<ReadingImage>>> {
        let current = self.session.reading_image(id);
        let tile = a.opt_bool("image_tile")?;
        let image = match a.opt_str("image")? {
            None => match (current.clone(), tile) {
                (Some(image), Some(tile)) => Some(Arc::new(image.tiled(tile))),
                (image, _) => image,
            },
            Some(wanted) if PICTURE_OFF.contains(&wanted.trim().to_ascii_lowercase().as_str()) => None,
            Some(wanted) => {
                let path = self.resolve(wanted, false)?;
                let bytes = crate::read_input(&path)?;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| wanted.to_owned());
                let tile = tile.unwrap_or_else(|| current.as_ref().is_some_and(|img| img.tile));
                Some(pdfcraft_engine::reading_image::image_from_bytes(&bytes, tile, &name).map_err(ToolError::InvalidArgs)?)
            }
        };
        if self.session.set_reading_image(id, image.clone()) {
            self.renderers.remove(&id);
        }
        Ok(image)
    }
}

/// What the page paper is, in the tool's own terms: its size, how it lies, and the colour the ink is
/// judged against, so a caller can choose a readable text colour over a picture without decoding one.
fn picture_summary(image: &Arc<ReadingImage>) -> Value {
    let [r, g, b] = image.mean_colour();
    json!({
        "width": image.width,
        "height": image.height,
        "tile": image.tile,
        "colour": format!("#{r:02x}{g:02x}{b:02x}"),
    })
}
