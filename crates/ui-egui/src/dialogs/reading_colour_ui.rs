//! Custom eye comfort colour: the dialog behind Preferences ▸ Reading colours and the full-screen
//! page menu's "Custom eye comfort colour…".
//!
//! Picks the colour a page is cleared to, shows what the choice does to a page, and keeps colours
//! the reader liked in a personal bar that survives a restart. A picture goes under the page in place
//! of the solid colour: the renderer keys it out of the raster, so what the dialog previews is what
//! the pages show (see `pdfcraft_render::underlay`). The free colour itself comes from the
//! host's colour picker (the one the comment colours use): the dialog asks for a pick each pass and
//! the app opens the picker, whose answer comes back into the dialog.
//!
//! Everything here reaches only the reading-colours setting, which the renderer applies while
//! drawing: nothing is written into a PDF. The ink follows the page by default so a pleasant colour
//! can't quietly become an unreadable one, and the ratio is said in words rather than left to a
//! swatch's look (app-agents.md rules 15 and 21).

use craft::theme::{Srgba, Variant};
use craft::ui::buttons::Button;
use craft::ui::choice::{Checkbox, Swatch, SwatchShape};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;
use craft::ui::text::TextField;
use egui::{Color32, ColorImage, CornerRadius, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, vec2};

use crate::PdfCraftApp;
use crate::colour_picker::PickerHost;

/// How many colours the reader's own bar holds: past this the oldest go, so the bar stays within a
/// couple of rows in the dialog.
pub const SWATCH_LIMIT: usize = 12;

/// Page colours worth reading on: papers light enough that dark ink stays soft, and pages dark
/// enough for a dim room. Chosen here, and tested to keep readable ink available on each.
pub const RECOMMENDED: [(&str, [u8; 3]); 9] = [
    ("Soft green", [0xc7, 0xed, 0xcc]),
    ("Warm white", [0xfb, 0xf3, 0xdf]),
    ("Parchment", [0xf4, 0xe8, 0xcf]),
    ("Pale blue", [0xd7, 0xe3, 0xef]),
    ("Cool grey", [0xde, 0xe2, 0xe5]),
    ("Fog", [0xc9, 0xd4, 0xc9]),
    ("Sepia", [0xe6, 0xd8, 0xc0]),
    ("Slate", [0x2b, 0x33, 0x3a]),
    ("Charcoal", [0x1e, 0x1f, 0x22]),
];

/// What the dialog is editing between frames: the hex field as typed, and whether the ink follows
/// the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// The `#rrggbb` being typed. Applied when it parses, so a half-typed value can't flash a page
    /// the reader didn't ask for.
    pub hex: String,
    /// When `true` (the way it opens), the ink is chosen so the page stays readable.
    pub auto_text: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Self { hex: hex_color(page_of(pdfcraft_render::ReadingColors::EYE_COMFORT)), auto_text: true }
    }
}

/// The page colour a setting clears to, as `#rrggbb`.
fn page_of(colors: pdfcraft_render::ReadingColors) -> [u8; 3] {
    colors.params.map_or(soft_page(), |p| p.background)
}

/// The eye-comfort page, for a dialog opened while reading colours are off.
fn soft_page() -> [u8; 3] {
    pdfcraft_render::ReadingColors::EYE_COMFORT.params.map_or([0xff, 0xff, 0xff], |p| p.background)
}

/// Lowercase `#rrggbb`, or `None` for anything that isn't one.
pub fn reading_rgb(hex: &str) -> Option<[u8; 3]> {
    pdfcraft_render::parse_rgb_hex("colour", hex).ok()
}

/// sRGB bytes as `#rrggbb`.
pub fn hex_color(rgb: [u8; 3]) -> String {
    pdfcraft_render::rgb_hex(rgb)
}

fn color32(rgb: [u8; 3]) -> Color32 {
    let [r, g, b] = rgb;
    Color32::from_rgb(r, g, b)
}

/// sRGB bytes as the picker's colour.
fn srgb8(rgb: [u8; 3]) -> Srgba {
    let [r, g, b] = rgb;
    Srgba::rgb(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0)
}

/// A colour the picker answered as sRGB bytes.
fn rgb8(color: Srgba) -> [u8; 3] {
    [color.r, color.g, color.b].map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// The pick keys: which colour of the reading page the host's picker is answering for.
const PAGE_PICK: &str = "reading.page";
const INK_PICK: &str = "reading.ink";

/// What the reader did in the dialog that the app must apply. The dialog cannot see the app
/// (it lives on the host), so `reading_colour_pass` drains these each pass, as `PinTools` does.
#[derive(Clone)]
enum Act {
    /// Put `rgb` on the page; whether the ink follows is the draft's own rule at apply time.
    Page { rgb: [u8; 3] },
    /// Put `rgb` as the ink on the page shown when it was picked.
    Ink { page: [u8; 3], rgb: [u8; 3] },
    /// Add the page colour in use to the reader's bar.
    Save,
    /// Take the page colour in use out of the bar.
    Remove,
    /// Turn reading colours off.
    Off,
    /// Take the picture off, back to the solid colour.
    PaperOff,
    /// Repeat the picture across the page (`true`) or stretch one copy over it (`false`).
    PaperTile(bool),
}

/// The custom eye comfort colour dialog on the app's dialog host. It shows the draft it holds and
/// the app's colours mirrored into it by [`PdfCraftApp::reading_colour_pass`]; what the reader
/// changes is queued as [`Act`]s, which that pass applies and answers back through.
pub(crate) struct ReadingColourDialog {
    id: DialogId,
    draft: Draft,
    /// The reader's bar, mirrored from the app each pass.
    swatches: Vec<[u8; 3]>,
    /// The page colour in use (the eye-comfort page while reading colours are off).
    page: [u8; 3],
    /// The ink colour in use.
    ink: [u8; 3],
    /// Whether reading colours are on.
    on: bool,
    /// What the reader did since the last pass, for the pass to apply.
    pending: Vec<Act>,
    /// Colours the host's picker answered since the last show, by pick key.
    answered: Vec<(String, [u8; 3])>,
    /// The colour the reader asked to pick freely, taken once by the pass to open the picker.
    pick: Option<&'static str>,
    /// The picture under the page, by path (mirrored from the app, which is what really has it).
    paper: Option<String>,
    /// Whether that picture repeats rather than stretches.
    paper_tile: bool,
    /// Its average colour: the page colour the ink has to read on while a picture is the page.
    paper_colour: Option<[u8; 3]>,
    /// The picture as a texture for the sample page, and the paper that texture was made for.
    paper_texture: Option<TextureHandle>,
    paper_key: Option<String>,
    /// Set when the reader asked for a file; taken by the pass to open the picker.
    pick_file: bool,
}

impl StackDialog for ReadingColourDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some("reading-colour")
    }

    fn show(&mut self, ui: &mut Ui, _stack: &DialogStack) -> Option<DialogResult<()>> {
        self.apply_picks();
        let Self { draft, swatches, page, ink, on, pending, pick, paper, paper_tile, paper_colour, paper_texture, pick_file, .. } = self;
        let background = reading_rgb(&draft.hex).unwrap_or(*page);
        let ink_now = if *on { *ink } else { pdfcraft_render::readable_text_on(background) };
        // With a picture as the page, the page's colour is a range; its middle is what the ink is
        // judged against, and what the sample is filled with until the picture is drawn over it.
        let paper_mean = paper_colour.unwrap_or(background);
        let shown = Dialog::new(tl!("Custom eye comfort colour"))
            .buttons([
                FooterButton::new(tl!("Done"), DialogRole::Accept),
                FooterButton::new(tl!("Turn off reading colours"), DialogRole::Other).stays_open(true).enabled(*on),
            ])
            .show(ui, |ui, _| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        Text::new(tl!("Sample page")).role(TypeRole::Heading).show(ui);
                        page_preview(ui, paper_mean, ink_now, paper_texture.as_ref());
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        Text::new(tl!("Page background")).role(TypeRole::Heading).show(ui);
                        // The same picker the comment colours use, named by the heading above it (rule 21).
                        if Swatch::new(tl!("Page background"), srgb8(background)).show(ui).clicked {
                            *pick = Some(PAGE_PICK);
                        }
                        ui.add_space(6.0);
                        let field = TextField::new(tl!("Hex"), Bind::bound(&mut draft.hex)).show(ui);
                        if field.submitted
                            && let Some(rgb) = reading_rgb(&draft.hex)
                        {
                            // Enter commits what was typed; an incomplete value simply isn't applied.
                            pending.push(Act::Page { rgb });
                        }
                        // The framework checkbox: its box is a square, and it reports its commit.
                        let auto =
                            Checkbox::new(Bind::bound(&mut draft.auto_text)).label(tl!("Choose the text colour so it stays readable")).show(ui);
                        if auto.events.landed().is_some() && draft.auto_text {
                            pending.push(Act::Page { rgb: background });
                        }
                        if !draft.auto_text && Swatch::new(tl!("Text colour"), srgb8(ink_now)).show(ui).clicked {
                            *pick = Some(INK_PICK);
                        }
                        contrast_line(ui, ink_now, paper_mean);
                    });
                });

                ui.add_space(10.0);
                Text::new(tl!("Picture under the page")).role(TypeRole::Heading).show(ui);
                match paper.clone() {
                    Some(path) => Text::new(path).shade(Shade::Muted).show(ui),
                    None => Text::new(tl!("None: the page is one solid colour.")).shade(Shade::Muted).show(ui),
                };
                ui.horizontal(|ui| {
                    if Button::new(tl!("Choose a picture…")).show(ui).clicked() {
                        *pick_file = true;
                    }
                    // The same choice the control channel's `reading-bg-tile` makes, and it commits
                    // the way the ink checkbox does, so the accessible name carries the state.
                    let tile = Checkbox::new(Bind::bound(paper_tile))
                        .label(tl!("Repeat the picture instead of stretching it"))
                        .enabled(paper.is_some())
                        .show(ui);
                    if tile.events.landed().is_some() {
                        pending.push(Act::PaperTile(*paper_tile));
                    }
                    if Button::new(tl!("Take the picture off")).enabled(paper.is_some()).show(ui).clicked() {
                        pending.push(Act::PaperOff);
                    }
                });
                if paper.is_some() {
                    Text::new(tl!("The text is checked against the picture's average colour.")).shade(Shade::Muted).show(ui);
                }

                ui.add_space(10.0);
                Text::new(tl!("Recommended page colours")).role(TypeRole::Heading).show(ui);
                let picks: Vec<(String, [u8; 3])> = RECOMMENDED
                    .iter()
                    .map(|(name, rgb)| (crate::i18n::fmt(tl!("{name}: {hex}"), &[("name", tl!(name)), ("hex", &hex_color(*rgb))]), *rgb))
                    .collect();
                if let Some(rgb) = swatch_row(ui, &picks, background) {
                    draft.hex = hex_color(rgb);
                    pending.push(Act::Page { rgb });
                }

                ui.add_space(8.0);
                Text::new(tl!("My page colours")).role(TypeRole::Heading).show(ui);
                let saved: Vec<(String, [u8; 3])> = swatches.iter().map(|rgb| (hex_color(*rgb), *rgb)).collect();
                if saved.is_empty() {
                    Text::new(tl!("Nothing saved yet. Pick a colour, then save it here.")).shade(Shade::Muted).show(ui);
                } else if let Some(rgb) = swatch_row(ui, &saved, background) {
                    draft.hex = hex_color(rgb);
                    pending.push(Act::Page { rgb });
                }
                let can_save = *on && !swatches.contains(page);
                let can_remove = *on && swatches.contains(page);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if Button::new(tl!("Save this colour")).variant(Variant::PRIMARY).enabled(can_save).show(ui).clicked() {
                        pending.push(Act::Save);
                    }
                    if Button::new(tl!("Remove this colour")).enabled(can_remove).show(ui).clicked() {
                        pending.push(Act::Remove);
                    }
                    let count = swatches.len().to_string();
                    let max = SWATCH_LIMIT.to_string();
                    Text::new(crate::i18n::fmt(tl!("{n} of {max} saved"), &[("n", &count), ("max", &max)])).shade(Shade::Muted).show(ui);
                });
                ui.add_space(4.0);
                Text::new(tl!("What you see only: the colour is not written into the PDF.")).shade(Shade::Muted).show(ui);
            });
        let output = shown.output;
        // The footer's stays-open button: the off switch, which leaves the dialog up (rule 15: the
        // draft returns to the plain page so the hex field can't re-apply an old colour).
        if output.picked == Some(1) {
            self.pending.push(Act::Off);
            self.draft.hex = hex_color(soft_page());
            self.draft.auto_text = true;
        }
        output.result(|| ())
    }
}

impl ReadingColourDialog {
    /// Turns the picker's answers into the same moves a swatch click would make.
    fn apply_picks(&mut self) {
        let answered = std::mem::take(&mut self.answered);
        let background = reading_rgb(&self.draft.hex).unwrap_or(self.page);
        for (key, rgb) in answered {
            if key == INK_PICK {
                self.pending.push(Act::Ink { page: background, rgb });
            } else {
                self.draft.hex = hex_color(rgb);
                self.pending.push(Act::Page { rgb });
            }
        }
    }
}

impl PdfCraftApp {
    /// Opens the dialog, seeded from the colour in use. Opening it changes nothing.
    pub fn open_reading_colour_dialog(&mut self) {
        let draft = Draft { hex: self.reading_colors.background_hex().unwrap_or_else(|| hex_color(soft_page())), auto_text: true };
        let page = reading_rgb(&draft.hex).unwrap_or_else(soft_page);
        let ink = self.reading_colors.params.map(|p| p.text).unwrap_or_else(|| pdfcraft_render::readable_text_on(page));
        self.reading_colour_draft = Some(draft.clone());
        let dialog = ReadingColourDialog {
            id: dialog_id("reading-colour"),
            draft,
            swatches: self.reading_swatches.clone(),
            page,
            ink,
            on: self.reading_colors.params.is_some(),
            pending: Vec::new(),
            answered: Vec::new(),
            pick: None,
            paper: self.reading_paper_label(),
            paper_tile: self.reading_paper_tile,
            paper_colour: self.reading_paper_image.as_ref().map(|img| img.mean_colour()),
            paper_texture: None,
            paper_key: None,
            pick_file: false,
        };
        crate::dialogs::host::open(self, dialog);
    }

    /// One pass over the open dialog: asks the host's picker for a colour, applies what the reader
    /// did, mirrors the app's answer back into the dialog, and keeps the app's draft in step. When
    /// the dialog has closed, its answer is taken and the draft goes with it.
    pub(crate) fn reading_colour_pass(&mut self, ctx: &egui::Context) {
        // Closed (by Done, Escape, or the app): drop the draft and stop.
        if self.dialogs.take::<ReadingColourDialog>().is_some() || self.dialogs.get::<ReadingColourDialog>().is_none() {
            self.reading_colour_draft = None;
            return;
        }
        // A free colour request: open the host's picker, whose answer lands in the dialog.
        let request = self.dialogs.get_mut::<ReadingColourDialog>().and_then(|d| d.pick.take()).map(|key| {
            let at = if key == INK_PICK {
                self.reading_colors
                    .params
                    .map(|p| p.text)
                    .or_else(|| self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)))
                    .unwrap_or_else(soft_page)
            } else {
                self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)).unwrap_or_else(soft_page)
            };
            let title = if key == INK_PICK { tl!("Text colour") } else { tl!("Page background") };
            ColorRequest::new(key, Some(srgb8(at))).title(title)
        });
        if let Some(request) = request {
            let key = request.key.clone();
            self.open_colour_picker(PickerHost::App, request, move |app, _ctx, color| {
                if let Some(dialog) = app.dialogs.get_mut::<ReadingColourDialog>() {
                    dialog.answered.push((key.clone(), rgb8(color)));
                }
            });
        }
        // A picture request: the host's file picker, whose answer becomes the page's paper. A build
        // without one says so, as the canvas background's picker does.
        let wants_file = self.dialogs.get_mut::<ReadingColourDialog>().is_some_and(|d| std::mem::take(&mut d.pick_file));
        if wants_file {
            self.pick_reading_paper_dialog();
        }
        // Apply what the reader did this pass.
        let acts = self.dialogs.get_mut::<ReadingColourDialog>().map(|d| std::mem::take(&mut d.pending)).unwrap_or_default();
        let auto_text = self.dialogs.get::<ReadingColourDialog>().is_some_and(|d| d.draft.auto_text);
        for act in acts {
            match act {
                Act::Page { rgb } => self.set_reading_page_colour(rgb, !auto_text),
                Act::Ink { page, rgb } => self.set_reading_colours(page, rgb),
                Act::Save => {
                    self.save_reading_swatch();
                }
                Act::Remove => {
                    self.remove_reading_swatch();
                }
                Act::Off => self.set_reading_colors(pdfcraft_render::ReadingColors::default()),
                Act::PaperOff => {
                    self.set_reading_paper(None, self.reading_paper_tile).ok();
                }
                Act::PaperTile(tile) => self.set_reading_paper_tile(tile),
            }
        }
        // Mirror the app's answer back, so the next frame shows what actually took effect. Read off
        // `self` before the dialog borrow: `reading_paper_label` is a method, and a method borrows the
        // whole app, not the one field the dialog needs.
        let page = self.reading_colors.background_hex().and_then(|h| reading_rgb(&h));
        let page_rgb = page.unwrap_or_else(soft_page);
        let ink = self.reading_colors.params.map(|p| p.text).unwrap_or_else(|| pdfcraft_render::readable_text_on(page_rgb));
        let paper = self.reading_paper_label();
        let paper_tile = self.reading_paper_tile;
        // The paper's name only while its picture is loaded, and the texture cache keyed on that name:
        // a stored path from an unmounted drive is not a paper the reader is wearing (rule 15).
        let paper_key = paper.as_ref().map(|label| format!("{label}:{paper_tile}"));
        if let Some(dialog) = self.dialogs.get_mut::<ReadingColourDialog>() {
            dialog.on = page.is_some();
            dialog.page = page_rgb;
            dialog.ink = ink;
            dialog.swatches = self.reading_swatches.clone();
            dialog.paper = paper;
            dialog.paper_tile = paper_tile;
            dialog.paper_colour = self.reading_paper_image.as_ref().map(|img| img.mean_colour());
            // The sample page wears the picture itself, so the reader judges the ink against the paper
            // they chose rather than against a flat average of it. Re-made only when the paper changes.
            if dialog.paper_key != paper_key {
                dialog.paper_key = paper_key;
                dialog.paper_texture = self.reading_paper_image.as_ref().map(|img| paper_texture(ctx, img));
            }
            self.reading_colour_draft = Some(dialog.draft.clone());
        }
    }

    /// The file picker for the page's own paper: the same picture formats the area behind the pages
    /// offers, and the same rule — the setting keeps the path, and the picture is read when the choice
    /// is made, so a file that can't be read is refused here rather than silently at the next start.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pick_reading_paper_dialog(&mut self) {
        let tile = self.reading_paper_tile;
        let request = craft::host::PickRequest::open("image")
            .title(tl!("Choose a picture for the page"))
            .filter(tl!("Images"), &["png", "jpg", "jpeg", "tif", "tiff", "gif", "bmp", "jp2", "j2k", "jpx"]);
        self.pick_first(request, None, move |app: &mut Self, _ctx, path| {
            if let Err(e) = app.set_reading_paper(Some(path), tile) {
                app.notify_fmt("That picture didn't work: {e}", &[("e", &e)]);
            }
        });
    }

    /// A paper picture needs a file picker; on the web that arrives with them.
    #[cfg(target_arch = "wasm32")]
    pub fn pick_reading_paper_dialog(&mut self) {
        self.notify_tr("Choosing a picture for the page arrives on the web with file pickers for images");
    }

    /// The page background colour, with the ink either derived for readability or kept as it is.
    pub fn set_reading_page_colour(&mut self, rgb: [u8; 3], keep_ink: bool) {
        let previous = self.reading_colors.params;
        let text = match (keep_ink, previous) {
            (true, Some(p)) => p.text,
            _ => pdfcraft_render::readable_text_on(rgb),
        };
        self.set_reading_colours(rgb, text);
    }

    /// Both reading colours at once. The two flags carry over from whatever preset the setting held,
    /// so a custom colour remaps the same paints the built-in ones do.
    pub fn set_reading_colours(&mut self, background: [u8; 3], text: [u8; 3]) {
        let (only_black, line_art) = self.reading_colors.params.map_or((false, true), |p| (p.only_black, p.line_art));
        self.set_reading_colors(pdfcraft_render::ReadingColors {
            params: Some(pdfcraft_render::ReadingParams { text, background, only_black, line_art }),
        });
    }

    /// The ink alone, on the page in use (the eye-comfort page while reading colours are off).
    pub fn set_reading_ink_colour(&mut self, rgb: [u8; 3]) {
        let page = self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)).unwrap_or_else(soft_page);
        self.set_reading_colours(page, rgb);
    }

    /// Puts the page colour in use into the reader's bar (newest first, [`SWATCH_LIMIT`] at most).
    /// `false` when reading colours are off or the bar already holds that colour.
    pub fn save_reading_swatch(&mut self) -> bool {
        let Some(rgb) = self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)) else { return false };
        if self.reading_swatches.contains(&rgb) {
            return false;
        }
        self.reading_swatches.insert(0, rgb);
        self.reading_swatches.truncate(SWATCH_LIMIT);
        true
    }

    /// Takes the page colour in use out of the bar. `false` when it isn't there.
    pub fn remove_reading_swatch(&mut self) -> bool {
        let Some(rgb) = self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)) else { return false };
        let before = self.reading_swatches.len();
        self.reading_swatches.retain(|s| *s != rgb);
        self.reading_swatches.len() != before
    }

    /// Whether the page colour in use is already in the bar: the dialog's add/remove switch.
    pub fn reading_swatch_is_saved(&self) -> bool {
        self.reading_colors.background_hex().and_then(|h| reading_rgb(&h)).is_some_and(|rgb| self.reading_swatches.contains(&rgb))
    }

    /// Sets the bar from the control channel or the settings file: `#rrggbb` values, comma separated,
    /// repeats dropped, the cap applied. Errors name the value that didn't parse.
    pub fn set_reading_swatches(&mut self, list: &str) -> Result<(), String> {
        let mut out: Vec<[u8; 3]> = Vec::new();
        for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let rgb = reading_rgb(part).ok_or_else(|| format!("invalid colour {part:?}; expected #rrggbb, e.g. #c7edcc"))?;
            if !out.contains(&rgb) {
                out.push(rgb);
            }
        }
        out.truncate(SWATCH_LIMIT);
        self.reading_swatches = out;
        Ok(())
    }
}

/// The colour swatches in one wrapped row; each is a button whose accessible name is the colour and
/// whose selected state says whether it is the one in use, so the ring alone is never the signal
/// (rule 21). Returns the colour clicked this frame.
fn swatch_row(ui: &mut egui::Ui, colours: &[(String, [u8; 3])], current: [u8; 3]) -> Option<[u8; 3]> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (name, rgb) in colours {
            if Swatch::new(name.clone(), srgb8(*rgb)).shape(SwatchShape::Round).cell().selected(*rgb == current).show(ui).clicked {
                picked = Some(*rgb);
            }
        }
    });
    picked
}

/// The reader's paper as a texture, for the sample page to wear.
fn paper_texture(ctx: &egui::Context, image: &pdfcraft_render::ReadingImage) -> TextureHandle {
    let color = ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], &image.rgba);
    ctx.load_texture("reading-paper", color, TextureOptions::LINEAR)
}

/// A small mock page: the colour as paper, a heading and body lines in the ink, so the choice can
/// be judged as reading material rather than as a square of paint. With a picture under the page, the
/// picture is the paper and the colour behind it is only its average.
fn page_preview(ui: &mut egui::Ui, background: [u8; 3], ink: [u8; 3], paper: Option<&TextureHandle>) {
    let page_fill = color32(background);
    let texture = paper.cloned();
    let text = color32(ink);
    egui::Frame::new()
        .fill(page_fill)
        .stroke(Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color))
        .inner_margin(14.0)
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width(180.0);
            ui.set_height(150.0);
            if let Some(texture) = texture {
                // Painted before the text, so the ink lands on top of it as it does on a page.
                let rect = ui.max_rect();
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
            }
            ui.label(RichText::new(tl!("Chapter 1")).size(15.0).color(text).strong());
            ui.add_space(6.0);
            // Body copy is drawn as bars: the point is the ink against the paper, not any words a
            // translation would have to carry.
            for width in [1.0f32, 0.95, 1.0, 0.8, 0.98, 0.6] {
                let (rect, _) = ui.allocate_at_least(vec2(150.0 * width, 8.0), Sense::hover());
                ui.painter().rect_filled(rect, CornerRadius::same(3), text.linear_multiply(0.75));
            }
        });
}

/// The contrast between ink and page, in words as well as a number.
fn contrast_line(ui: &mut egui::Ui, ink: [u8; 3], background: [u8; 3]) {
    let ratio = pdfcraft_render::contrast_ratio(ink, background);
    let enough = ratio >= pdfcraft_render::MIN_TEXT_CONTRAST;
    let ratio = format!("{ratio:.1}");
    let template = if enough { tl!("{ratio}:1 contrast, easy to read") } else { tl!("{ratio}:1 contrast, hard to read") };
    let line = crate::i18n::fmt(template, &[("ratio", &ratio)]);
    ui.add_space(4.0);
    let line = Text::new(line);
    if enough {
        line.show(ui);
    } else {
        line.tone(craft::theme::variant::Tone::Bad).show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recommended_page_keeps_readable_ink() {
        // The bar's point is that a reader can pick any of these and still read a page.
        for (name, rgb) in RECOMMENDED {
            let ink = pdfcraft_render::readable_text_on(rgb);
            let ratio = pdfcraft_render::contrast_ratio(ink, rgb);
            assert!(ratio >= pdfcraft_render::MIN_TEXT_CONTRAST, "{name} reads at {ratio:.1}");
        }
    }

    #[test]
    fn the_bar_holds_a_colour_once_and_lets_oldest_go() {
        // Distinct page colours, so the bar is filled past its own limit.
        let colour = |i: usize| [(40 + i * 19).min(255) as u8, (90 + i * 7).min(255) as u8, 200usize.saturating_sub(i * 13) as u8];
        let mut app = PdfCraftApp::for_unit_tests();
        app.reading_colors = pdfcraft_render::ReadingColors::with_background(colour(0));
        assert!(app.save_reading_swatch());
        assert!(!app.save_reading_swatch(), "the same colour isn't listed twice");
        assert!(app.reading_swatch_is_saved());
        for i in 1..SWATCH_LIMIT + 6 {
            app.set_reading_page_colour(colour(i), false);
            assert!(app.save_reading_swatch(), "{i} is a new colour");
        }
        assert_eq!(app.reading_swatches.len(), SWATCH_LIMIT, "the bar stops growing");
        assert_eq!(app.reading_swatches.first(), Some(&colour(SWATCH_LIMIT + 5)), "the newest is where the reader looks");
        assert!(!app.reading_swatches.contains(&colour(0)), "the first colour made room for the newest");
        app.set_reading_page_colour(colour(SWATCH_LIMIT + 5), false);
        assert!(app.remove_reading_swatch());
        assert_eq!(app.reading_swatches.len(), SWATCH_LIMIT - 1);
        assert!(!app.remove_reading_swatch(), "removing a colour that isn't there changes nothing");
    }

    #[test]
    fn an_off_setting_has_no_colour_to_save() {
        let mut app = PdfCraftApp::for_unit_tests();
        assert_eq!(app.reading_colors, pdfcraft_render::ReadingColors::default());
        assert!(!app.save_reading_swatch(), "nothing is on screen to save");
        assert!(!app.reading_swatch_is_saved());
    }

    #[test]
    fn the_dialog_opens_seeded_and_closing_drops_its_draft() {
        // As in the crate's other dialog tests: the framework runtime is installed before the host is used.
        let mut h = egui_kittest::Harness::builder().build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            let mut app = PdfCraftApp::for_unit_tests();
            app.reading_colors = pdfcraft_render::ReadingColors::with_background([0xd7, 0xe3, 0xef]);
            app.open_reading_colour_dialog();
            app
        });
        let ctx = h.ctx.clone();
        assert!(h.state().dialogs.get::<ReadingColourDialog>().is_some(), "the dialog is on the host");
        assert_eq!(h.state().reading_colour_draft.as_ref().map(|d| d.hex.as_str()), Some("#d7e3ef"), "it opens at the colour in use");
        assert_eq!(h.state().reading_colors.background_hex().as_deref(), Some("#d7e3ef"), "opening it is not an edit");
        // While it is open the pass mirrors the draft the dialog holds.
        h.state_mut().reading_colour_pass(&ctx);
        assert_eq!(h.state().reading_colour_draft.as_ref().map(|d| d.hex.as_str()), Some("#d7e3ef"));
        // Closing takes the dialog's answer and the draft goes with it.
        h.state_mut().dialogs.cancel::<ReadingColourDialog>(&ctx);
        h.state_mut().reading_colour_pass(&ctx);
        assert!(h.state().reading_colour_draft.is_none(), "the draft lives only while the dialog does");
        assert_eq!(h.state().reading_colors.background_hex().as_deref(), Some("#d7e3ef"), "closing keeps the colour, as Done always did");
    }
}
