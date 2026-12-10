//! The page's own paper: a picture laid under a page while reading (the custom eye comfort colour
//! dialog's background picture, and the reading-colours tool's `image` argument).
//!
//! Display only, like the reading colours themselves: the bytes never enter the document, and a print
//! preview renders without them (`pdfcraft_render` leaves the picture off there, and so does a
//! transparent raster, which is a layer over a page rather than a page). The decode lives in this
//! layer because both the interface and the automation tools need the same one: a picture chosen in a
//! file dialog and a picture named in a tool call must land on the page identically, or a headless
//! check would be testing a different feature than the reader uses (app-agents.md rule 14).

use std::sync::Arc;

use pdfcraft_render::ReadingImage;

/// The longest path the settings keep for a picture. A longer one isn't stored rather than truncated:
/// half a path would only fail to read at the next start, and say nothing useful about why.
pub const MAX_PATH_CHARS: usize = 4_096;

/// The page paper from a picture file's bytes. `name` is what the reader chose (a path, or the name a
/// tool was given) so the error says which file didn't work. A picture bigger than the render crate's
/// cap is halved, so one large photo can't cost every page render.
pub fn image_from_bytes(bytes: &[u8], tile: bool, name: &str) -> Result<Arc<ReadingImage>, String> {
    let img = craft_image_codecs::decode(bytes).map_err(|e| format!("{name} isn't a picture PdfCraft can read ({e})"))?;
    let rgba = img.convert(craft_image_codecs::ChannelLayout::Rgba, craft_image_codecs::SampleType::U8).into_data();
    let (w, h, rgba) = pdfcraft_render::halve_rgba(img.width() as usize, img.height() as usize, rgba, pdfcraft_render::MAX_IMAGE_SIDE as usize);
    let image = ReadingImage::new(rgba.into(), w as u32, h as u32, tile).ok_or_else(|| format!("{name} has no pixels to lay under a page"))?;
    Ok(Arc::new(image))
}

/// Reads the file, then [`image_from_bytes`]. On the web there is no path to read from: the caller has
/// the bytes a picker handed back.
#[cfg(not(target_arch = "wasm32"))]
pub fn image_from_file(path: &std::path::Path, tile: bool) -> Result<Arc<ReadingImage>, String> {
    let name = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {name} ({e})"))?;
    image_from_bytes(&bytes, tile, &name)
}

/// On the web a stored path has no file behind it, so a picture cannot be restored from one; the
/// setting still keeps it, in case the same file is chosen again this session.
#[cfg(target_arch = "wasm32")]
pub fn image_from_file(_path: &std::path::Path, _tile: bool) -> Result<Arc<ReadingImage>, String> {
    Err("this build has no file system to read a picture from".into())
}

/// Whether a path is worth keeping in the settings: not empty, and short enough to read back whole.
#[must_use]
pub fn path_is_storable(path: &std::path::Path) -> bool {
    path.as_os_str().to_str().is_some_and(|p| !p.is_empty() && p.chars().count() <= MAX_PATH_CHARS)
}
