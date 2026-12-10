//! Preferences: the draft the window edits and the model that applies each change to the app.

use std::sync::{Arc, Mutex};

use craft::behavior::DockSide;
use craft::theme::color::{Rgba, Srgba};
use craft::theme::selection::MotionChoice;
use craft::theme::variant::Tone;
use craft::theme_store::SelectionChange;
use craft::theme_store::ui::AppearancePage;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, SaveKey, Show as _, ShowContainer as _};
use craft::ui::dialog::DialogHost;
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::preferences::{
    GroupSpec, PageSpec, PrefValue, PreferencesDraft, PreferencesLayout, PreferencesMode, PreferencesModel, PreferencesState, PreferencesWindow,
    RowKind, RowSpec,
};
use craft::ui::pickers::ComboBox;
use craft::ui::runtime::env::Label;
use craft::ui::style::TypeRole;
use craft::ui::text::TextField;
use craft::window::policy::TitleBarPref;
use egui::Ui;

use crate::PdfCraftApp;
use crate::canvas::{Fit, PageDisplay, ViewDefaults};
use crate::colour_picker::PickerHost;
use crate::i18n::{self, Lang};
use crate::reading_background::CanvasBackground;
use crate::scroll_speed::ScrollSpeed;
use crate::state::Mode;
use crate::ui_fonts::{HanScale, HanStyle};
use crate::ui_scale;
use crate::units::Unit;

/// What the open Preferences window keeps between passes; `PdfCraftApp::preferences` holds it while
/// the window is open.
pub struct PreferencesSession {
    state: PreferencesState,
    draft: PrefsDraft,
    selection: SelectionChange,
    /// The dialogs opened from inside the window (the colour picker), run in its own viewport.
    host: DialogHost,
    /// The colours the picker answered, waiting for `Prefs::nested` to write them into the draft.
    answers: Answers,
}

/// Colour answers by row key, filled by the picker's `then` and drained in the same window's pass.
type Answers = Arc<Mutex<Vec<(String, Srgba)>>>;

impl PreferencesSession {
    fn new(app: &PdfCraftApp) -> Self {
        Self {
            state: PreferencesState::default(),
            draft: PrefsDraft::from_app(app),
            selection: SelectionChange::default(),
            host: DialogHost::new(),
            answers: Answers::default(),
        }
    }
}

/// Every setting the window edits, copied from the app when the window opens and applied as it changes.
#[derive(Clone, PartialEq)]
struct PrefsDraft {
    language: String,
    ui_scale: Option<f32>,
    tools_right: bool,
    rail_right: bool,
    animation: MotionChoice,
    reopen_last_session: bool,
    restore_last_view: bool,
    reload_changed_files: bool,
    update_check_at_start: bool,
    show_secured_notice: bool,
    recent_limit: usize,
    system_title_bar: bool,
    show_page_edge_shadows: bool,
    reading_colors: pdfcraft_render::ReadingColors,
    // The picker stays editable even when the custom palette currently equals a preset.
    custom_reading_colors: bool,
    default_mode: Mode,
    view_defaults: ViewDefaults,
    full_screen_fill: bool,
    full_screen_escape_exits: bool,
    highlight_fields: bool,
    always_default_view: bool,
    text_links: bool,
    units: Unit,
    scroll_speed: ScrollSpeed,
    invert_middle_drag: bool,
    author: String,
    hide_empty_highlight_hover: bool,
    flatten_fill_sign_on_save: bool,
    ask_to_lock_signatures: bool,
    date_format: String,
    date_language: Option<String>,
    javascript: bool,
    // Local build ▸ Preferences ▸ Interface fonts (`crate::ui_fonts`). The family rows hold the text being
    // typed, empty for PdfCraft's own face, so a half-typed name still reads back in its box.
    interface_font: String,
    document_font: String,
    han_style: HanStyle,
    han_scale: HanScale,
    han_grid_fit: bool,
    // Local build ▸ Preferences ▸ Background behind pages (`crate::reading_background`): the mode's id, as
    // [`CanvasBackground::name`] spells it, plus the one value that mode needs. The picture's path is only
    // shown here; it is chosen through the file dialog.
    background_mode: String,
    background_colour: [u8; 3],
    background_tile: bool,
    background_picture: String,
    // The size box's text, kept apart from `ui_scale` because a height is spelled two ways (pixels and
    // percent) and a half-typed or refused one still has to read back in its box. `size_typed` tells a
    // box the person cleared (which means the system default) from one nobody has touched yet.
    size_text: String,
    size_typed: bool,
    size_error: String,
}

impl PrefsDraft {
    fn from_app(app: &PdfCraftApp) -> Self {
        Self {
            language: app.language.clone(),
            ui_scale: app.ui_scale,
            tools_right: crate::side_panels::tools_on_right(app),
            rail_right: app.rail_side != DockSide::Start,
            animation: app.animation_effects,
            reopen_last_session: app.reopen_last_session,
            restore_last_view: app.restore_last_view,
            reload_changed_files: app.reload_changed_files,
            update_check_at_start: app.update_check_at_start,
            show_secured_notice: app.show_secured_notice,
            recent_limit: app.recent_limit,
            system_title_bar: app.title_bar_choice == TitleBarPref::System,
            show_page_edge_shadows: app.show_page_edge_shadows,
            reading_colors: app.reading_colors,
            custom_reading_colors: app.reading_colors.mode_name() == "custom",
            default_mode: app.default_mode,
            view_defaults: app.view_defaults,
            full_screen_fill: app.full_screen_fill,
            full_screen_escape_exits: app.full_screen_escape_exits,
            highlight_fields: app.highlight_fields,
            always_default_view: app.always_default_view,
            text_links: app.text_links,
            units: app.units,
            scroll_speed: app.scroll_speed,
            invert_middle_drag: app.invert_middle_drag,
            author: app.comment_prefs.author.clone(),
            hide_empty_highlight_hover: app.comment_prefs.hide_empty_highlight_hover,
            flatten_fill_sign_on_save: app.flatten_fill_sign_on_save,
            ask_to_lock_signatures: app.ask_to_lock_signatures,
            date_format: app.session.date_format().to_string(),
            date_language: app.session.date_language().map(str::to_string),
            javascript: app.session.javascript(),
            interface_font: app.ui_fonts.interface.clone().unwrap_or_default(),
            document_font: app.ui_fonts.document.clone().unwrap_or_default(),
            han_style: app.ui_fonts.han,
            han_scale: app.ui_fonts.scale,
            han_grid_fit: app.ui_fonts.grid_fit,
            background_mode: app.canvas_background.name().to_string(),
            background_colour: match &app.canvas_background {
                CanvasBackground::Color(rgb) => *rgb,
                _ => crate::reading_background::DIM,
            },
            background_tile: app.canvas_background.tiles(),
            background_picture: app.canvas_background.path_text().unwrap_or_default(),
            // The box's text is the drawn height, which needs the egui context; `size_typed` says so and
            // `custom_row` fills it from the screen on the first pass that draws the row.
            size_text: String::new(),
            size_typed: false,
            size_error: String::new(),
        }
    }

    /// The draft a fresh install starts with: the values `PdfCraftApp::with_host` starts the app with, and the
    /// engine session's own for the date format, date language and JavaScript.
    // PLAN: the app's starting values are literals in `PdfCraftApp::with_host`, not a shared item; this list repeats them.
    fn defaults() -> Self {
        let engine = pdfcraft_engine::Session::new();
        let prefs = crate::comments::CommentPrefs::default();
        Self {
            language: i18n::AUTO.to_string(),
            ui_scale: None,
            tools_right: false,
            rail_right: true,
            animation: MotionChoice::System,
            reopen_last_session: false,
            restore_last_view: true,
            reload_changed_files: true,
            update_check_at_start: false,
            show_secured_notice: true,
            recent_limit: crate::RECENT_FILES_DEFAULT,
            system_title_bar: false,
            show_page_edge_shadows: true,
            reading_colors: Default::default(),
            custom_reading_colors: false,
            default_mode: Mode::AllTools,
            view_defaults: ViewDefaults::default(),
            full_screen_fill: true,
            full_screen_escape_exits: true,
            highlight_fields: true,
            always_default_view: false,
            text_links: true,
            units: Unit::default(),
            scroll_speed: ScrollSpeed::default(),
            invert_middle_drag: false,
            author: prefs.author,
            hide_empty_highlight_hover: prefs.hide_empty_highlight_hover,
            flatten_fill_sign_on_save: false,
            ask_to_lock_signatures: true,
            date_format: engine.date_format().to_string(),
            date_language: engine.date_language().map(str::to_string),
            javascript: engine.javascript(),
            interface_font: String::new(),
            document_font: String::new(),
            han_style: HanStyle::default(),
            han_scale: HanScale::default(),
            han_grid_fit: false,
            background_mode: CanvasBackground::Follow.name().to_string(),
            background_colour: crate::reading_background::DIM,
            background_tile: false,
            background_picture: String::new(),
            size_text: String::new(),
            size_typed: false,
            size_error: String::new(),
        }
    }
}

impl PdfCraftApp {
    /// Opens Preferences, or leaves the open window as it is.
    pub fn open_preferences(&mut self) {
        if self.preferences.is_none() {
            self.preferences = Some(PreferencesSession::new(self));
        }
    }

    /// Opens Preferences, or leaves the open window as it is, showing the page `page` (the id its `PageSpec` has).
    pub(crate) fn open_preferences_at(&mut self, page: &str) {
        self.open_preferences();
        if let Some(session) = self.preferences.as_mut() {
            session.state.selected = page.to_string();
        }
    }

    /// Reflect an external format update without replacing the draft's language.
    pub(crate) fn sync_open_date_format(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_format = self.session.date_format().to_owned();
        }
    }

    /// Reflect an external language update without replacing a partially typed pattern.
    pub(crate) fn sync_open_date_language(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_language = self.session.date_language().map(str::to_owned);
        }
    }

    /// Reflect a font or height chosen away from the open card — the control channel, or the settings file
    /// the next run reads — so its boxes spell the faces the interface is drawn with. The card applies what
    /// is typed in it, so a draft that differs from the app's own value is a stale one, not an edit waiting
    /// to be kept. A size the box can't be drawn at is its own business: only a real outside change of the
    /// size replaces the text being typed.
    pub(crate) fn sync_open_font_choices(&mut self) {
        let Some(prefs) = self.preferences.as_mut() else {
            return;
        };
        let d = &mut prefs.draft;
        d.interface_font = self.ui_fonts.interface.clone().unwrap_or_default();
        d.document_font = self.ui_fonts.document.clone().unwrap_or_default();
        d.han_style = self.ui_fonts.han;
        d.han_scale = self.ui_fonts.scale;
        d.han_grid_fit = self.ui_fonts.grid_fit;
        if d.ui_scale != self.ui_scale {
            d.ui_scale = self.ui_scale;
            d.size_typed = false;
            d.size_error.clear();
        }
    }

    /// Shows the Preferences window for this pass while it is open, and closes it when answered.
    pub(crate) fn show_preferences(&mut self, ui: &mut Ui) {
        let Some(mut session) = self.preferences.take() else {
            return;
        };
        let PreferencesSession { state, draft, selection, host, answers } = &mut session;
        let ctx = ui.ctx().clone();
        let output = {
            let mut prefs = Prefs::new(self, draft, selection, host, answers, &ctx);
            PreferencesWindow::new(Bind::bound(state))
                .mode(PreferencesMode::Live)
                .layout(PreferencesLayout::Cards)
                // Production applies each row as it changes, and Escape closes the window with the typing kept.
                .escape_keeps_typing()
                .remember(SaveKey::new("pdfcraft.preferences"))
                .show(ui, &mut prefs)
        };
        if let Some(request) = output.pick_color {
            let answers = Arc::clone(answers);
            let key = request.key.clone();
            self.open_colour_picker(PickerHost::Window(host), request, move |_, _, colour| {
                if let Ok(mut queue) = answers.lock() {
                    queue.push((key, colour));
                }
            });
        }
        if output.closed.is_none() {
            self.preferences = Some(session);
        }
    }
}

/// Strings the pages borrow, built once per pass from the app and the draft.
struct Texts {
    auto_scale: String,
    scale_ids: Vec<(String, String)>,
    date_samples: Vec<String>,
    date_follow: String,
    today: Result<String, String>,
    unwritable: String,
    date_help: String,
    date_custom_id: &'static str,
    /// The installed families the interface can draw with, for the two font boxes. Once per pass: the
    /// machine's font list is read here, not on every row.
    families: Vec<String>,
    /// The whole-pixel heights the size box offers.
    size_ids: Vec<String>,
}

impl Texts {
    fn new(app: &PdfCraftApp, draft: &PrefsDraft, ctx: &egui::Context) -> Self {
        use pdfcraft_engine::dates::DATE_FORMATS;
        let native_pixels = ctx.native_pixels_per_point().unwrap_or(1.0);
        let system_text_scale = craft::ui::runtime::env::system_text_scale(ctx).unwrap_or(1.0);
        let auto_percent = ui_scale::percent(ui_scale::drawn(None, system_text_scale, native_pixels));
        let sample = |f: &str| format!("{}   {f}", app.date_text(Some(f)).unwrap_or_default());
        let interface = i18n::current().picker_name(|text| picker_text_is_drawable(ctx, text));
        // Only names the chrome can draw: the machine's list spells some families in scripts the interface
        // has no face for, and those would show as boxes in every row they appear in.
        let families: Vec<String> =
            crate::ui_fonts::UiFonts::installed_families().into_iter().filter(|name| crate::ui_fonts::is_drawable(ctx, name)).collect();
        let bad = app.date_text(None).map(|today| pdfcraft_engine::dates::unwritable(&today)).unwrap_or_default();
        let unwritable = if bad.is_empty() {
            String::new()
        } else {
            i18n::fmt(
                tl!(
                    "{chars} can't be written into the PDF yet: Fill & Sign text is Western European only. Pick a numeric format such as dd.mm.yyyy."
                ),
                &[("chars", &bad)],
            )
        };
        Self {
            auto_scale: i18n::fmt(tl!("Auto ({percent}%)"), &[("percent", &auto_percent.to_string())]),
            scale_ids: ui_scale::PRESETS.iter().map(|p| (p.to_string(), format!("{p}%"))).collect(),
            date_samples: DATE_FORMATS.iter().map(|f| sample(f)).collect(),
            date_follow: i18n::fmt(tl!("Same as interface ({language})"), &[("language", interface)]),
            today: app.date_text(Some(&draft.date_format)),
            unwritable,
            date_help: i18n::fmt(
                tl!(
                    "yyyy or yy year · m or mm month · mmm or mmmm month name · d or dd day · ddd or dddd weekday. H, h, M, s and t are time letters and can't be used on their own: put {escape} before a letter to show it as is."
                ),
                &[("escape", "\\")],
            ),
            date_custom_id: "custom",
            families,
            size_ids: ui_scale::PX_PRESETS.iter().map(|p| p.to_string()).collect(),
        }
    }
}

/// The id a choice row reports for the "no value" option of the date language and the interface size.
const AUTO_ID: &str = "auto";
/// The date language option that follows the interface language.
const FOLLOW_ID: &str = "";

/// The app's side of the window: maps rows to the draft and the draft to the app.
struct Prefs<'a> {
    app: &'a mut PdfCraftApp,
    draft: &'a mut PrefsDraft,
    selection: &'a mut SelectionChange,
    host: &'a mut DialogHost,
    answers: &'a Answers,
    ctx: &'a egui::Context,
    texts: Texts,
}

impl<'a> Prefs<'a> {
    fn new(
        app: &'a mut PdfCraftApp,
        draft: &'a mut PrefsDraft,
        selection: &'a mut SelectionChange,
        host: &'a mut DialogHost,
        answers: &'a Answers,
        ctx: &'a egui::Context,
    ) -> Self {
        let texts = Texts::new(app, draft, ctx);
        Self { app, draft, selection, host, answers, ctx, texts }
    }
}

type Table<'a, T> = Vec<(T, &'static str, &'a str)>;

/// A choice row over `table` (value, id, label) with `current` chosen.
fn choice_row<'a, T: Copy + PartialEq>(key: &'a str, label: &'a str, current: T, table: &Table<'a, T>) -> RowSpec<'a> {
    let value = table.iter().find(|(v, ..)| *v == current).map_or("", |(_, id, _)| *id);
    RowSpec::new(key, label, RowKind::choice(value, table.iter().map(|(_, id, l)| Entry::new(*id, l.to_string())).collect()))
}

/// The value a choice row's `id` stands for.
fn lookup<T: Copy>(table: &Table<'_, T>, id: &str) -> Option<T> {
    table.iter().find(|(_, i, _)| *i == id).map(|(v, ..)| *v)
}

fn side_table<'a>() -> Table<'a, bool> {
    vec![(false, "left", tl!("Left")), (true, "right", tl!("Right"))]
}

fn animation_table<'a>() -> Table<'a, MotionChoice> {
    vec![
        (MotionChoice::System, "system", tl_ctx!("animation effects", "Use system setting")),
        (MotionChoice::Full, "on", tl_ctx!("animation effects", "On")),
        (MotionChoice::Off, "off", tl_ctx!("animation effects", "Off")),
    ]
}

fn mode_table<'a>() -> Table<'a, Mode> {
    vec![
        (Mode::AllTools, "all", tl!("All tools")),
        (Mode::Read, "read", tl!("Read")),
        (Mode::Edit, "edit", tl!("Edit")),
        (Mode::Convert, "convert", tl!("Convert")),
        (Mode::Sign, "sign", tl!("E-Sign")),
    ]
}

fn layout_table<'a>() -> Table<'a, PageDisplay> {
    vec![(PageDisplay::Single, "single", tl!("Single page")), (PageDisplay::TwoUp, "two-up", tl!("Two-page view"))]
}

fn fit_table<'a>() -> Table<'a, Fit> {
    vec![(Fit::Width, "width", tl!("Fit to width")), (Fit::Page, "page", tl!("Zoom to page level")), (Fit::None, "custom", tl!("Custom"))]
}

fn unit_table<'a>() -> Table<'a, Unit> {
    vec![
        (Unit::Inches, "in", Unit::Inches.label()),
        (Unit::Millimetres, "mm", Unit::Millimetres.label()),
        (Unit::Centimetres, "cm", Unit::Centimetres.label()),
        (Unit::Points, "pt", Unit::Points.label()),
    ]
}

fn speed_table<'a>() -> Table<'a, ScrollSpeed> {
    vec![
        (ScrollSpeed::Slow, "slow", tl_ctx!("scroll speed", ScrollSpeed::Slow.label())),
        (ScrollSpeed::Normal, "normal", tl_ctx!("scroll speed", ScrollSpeed::Normal.label())),
        (ScrollSpeed::Fast, "fast", tl_ctx!("scroll speed", ScrollSpeed::Fast.label())),
    ]
}

/// The Han styles the interface can lead Chinese and Japanese text with, by the id the control
/// channel spells (`crate::ui_fonts::HanStyle::code`).
fn han_style_table<'a>() -> Table<'a, HanStyle> {
    vec![
        (HanStyle::Follow, "follow", tl!("Follow the language")),
        (HanStyle::Gothic, "gothic", tl!("Sans (黑体)")),
        (HanStyle::Serif, "serif", tl!("Serif (宋体)")),
        (HanStyle::Kai, "kai", tl!("Kai (楷体)")),
    ]
}

/// The Han size steps, by the id the control channel spells. The labels are the percentages, which
/// need no translation.
fn han_scale_table<'a>() -> Table<'a, HanScale> {
    vec![
        (HanScale::None, "none", tl!("Same as the text")),
        (HanScale::Slight, "slight", "+3%"),
        (HanScale::Normal, "normal", "+6%"),
        (HanScale::Large, "large", "+9%"),
    ]
}

/// The background behind and around the pages, by the id [`CanvasBackground::name`] gives each mode.
fn background_table() -> Vec<(&'static str, &'static str)> {
    vec![("follow", tl!("Follow the theme")), ("color", tl!("A solid colour")), ("image", tl!("A picture from your files"))]
}

/// The reading-colour presets by the id `ReadingColors::mode_name` gives them.
fn reading_presets() -> [(&'static str, &'static str, pdfcraft_render::ReadingColors); 7] {
    [
        ("off", tl!("Off"), pdfcraft_render::ReadingColors::default()),
        ("black-on-white", tl!("Black on white"), pdfcraft_render::ReadingColors::BLACK_ON_WHITE),
        ("white-on-black", tl!("White on black"), pdfcraft_render::ReadingColors::WHITE_ON_BLACK),
        ("yellow-on-black", tl!("Yellow on black"), pdfcraft_render::ReadingColors::YELLOW_ON_BLACK),
        ("green-on-black", tl!("Green on black"), pdfcraft_render::ReadingColors::GREEN_ON_BLACK),
        // The two soft presets this build adds to the upstream list (`pdfcraft_render::ReadingColors::EYE_COMFORT`
        // and `PARCHMENT`): paper tones rather than the inverted schemes.
        ("eye-comfort", tl!("Eye comfort"), pdfcraft_render::ReadingColors::EYE_COMFORT),
        ("parchment", tl!("Parchment"), pdfcraft_render::ReadingColors::PARCHMENT),
    ]
}

fn rgb(c: [u8; 3]) -> Rgba {
    Rgba([c[0], c[1], c[2], 255])
}

/// Whether the interface can draw a language picker's native name in both the body and semibold faces.
fn picker_text_is_drawable(ctx: &egui::Context, text: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (ctx, text);
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.fonts_mut(|fonts| {
            fonts.has_glyphs(&egui::FontId::proportional(13.0), text)
                && fonts.has_glyphs(&egui::FontId::new(13.0, egui::FontFamily::Name("semibold".into())), text)
        })
    }
}

/// The name a date-language option shows: the language's own name when the fonts can draw it, else English.
fn date_language_picker_name(ctx: &egui::Context, l: &pdfcraft_engine::dates::DateLanguage) -> &'static str {
    if picker_text_is_drawable(ctx, l.name) { l.name } else { i18n::english_name_for_code(l.code) }
}

impl PreferencesModel for Prefs<'_> {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        vec![
            self.general_page(),
            self.appearance_page(),
            self.fonts_page(),
            self.documents_page(),
            self.comment_page(),
            self.fill_sign_page(),
            self.javascript_page(),
        ]
    }

    fn set(&mut self, key: &str, value: PrefValue) {
        let d = &mut *self.draft;
        match (key, value) {
            ("general.language", PrefValue::Choice(id)) => {
                d.language = id;
                // Previews the language; `cancel` installs the saved one again.
                i18n::set_current(Lang::from_pref(&d.language));
            }
            ("general.scale", PrefValue::Choice(id)) => {
                d.ui_scale = id.parse::<u16>().ok().map(|p| f32::from(p) / 100.0);
                // The pixel box on the fonts page spells this same choice, so it stops showing whatever
                // was typed over it.
                d.size_typed = false;
                d.size_error.clear();
            }
            ("general.tools_side", PrefValue::Choice(id)) => d.tools_right = lookup(&side_table(), &id).unwrap_or(d.tools_right),
            ("general.rail_side", PrefValue::Choice(id)) => d.rail_right = lookup(&side_table(), &id).unwrap_or(d.rail_right),
            ("general.animation", PrefValue::Choice(id)) => d.animation = lookup(&animation_table(), &id).unwrap_or(d.animation),
            ("general.reopen", PrefValue::Bool(v)) => d.reopen_last_session = v,
            ("general.restore_view", PrefValue::Bool(v)) => d.restore_last_view = v,
            ("general.reload", PrefValue::Bool(v)) => d.reload_changed_files = v,
            ("general.updates", PrefValue::Bool(v)) => d.update_check_at_start = v,
            ("general.secured_notice", PrefValue::Bool(v)) => d.show_secured_notice = v,
            ("general.recent", PrefValue::Int(v)) => d.recent_limit = usize::try_from(v).unwrap_or(0).min(crate::RECENT_FILES_MAX),
            ("general.title_bar", PrefValue::Bool(v)) => d.system_title_bar = v,
            ("appearance.edge_shadows", PrefValue::Bool(v)) => d.show_page_edge_shadows = v,
            ("appearance.highlight_fields", PrefValue::Bool(v)) => d.highlight_fields = v,
            ("appearance.reading.mode", PrefValue::Choice(id)) => {
                if id == "custom" {
                    d.custom_reading_colors = true;
                    if d.reading_colors.params.is_none() {
                        d.reading_colors = pdfcraft_render::ReadingColors::BLACK_ON_WHITE;
                    }
                } else if let Some((.., colors)) = reading_presets().into_iter().find(|(name, ..)| *name == id) {
                    d.custom_reading_colors = false;
                    d.reading_colors = colors;
                }
            }
            ("appearance.reading.text", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.text = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.background", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.background = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.only_black", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.only_black = v;
                }
            }
            ("appearance.reading.line_art", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.line_art = v;
                }
            }
            ("view.mode", PrefValue::Choice(id)) => d.default_mode = lookup(&mode_table(), &id).unwrap_or(d.default_mode),
            ("view.layout", PrefValue::Choice(id)) => d.view_defaults.display = lookup(&layout_table(), &id).unwrap_or(d.view_defaults.display),
            ("view.continuous", PrefValue::Bool(v)) => d.view_defaults.continuous = v,
            ("view.gaps", PrefValue::Bool(v)) => d.view_defaults.page_gaps = v,
            ("view.full_screen_fill", PrefValue::Bool(v)) => d.full_screen_fill = v,
            ("view.full_screen_escape", PrefValue::Bool(v)) => d.full_screen_escape_exits = v,
            ("view.fit", PrefValue::Choice(id)) => d.view_defaults.fit = lookup(&fit_table(), &id).unwrap_or(d.view_defaults.fit),
            ("view.zoom", PrefValue::Int(v)) => {
                d.view_defaults.fit = Fit::None;
                d.view_defaults.zoom = v.clamp(8, 6400) as f64 / 100.0;
            }
            ("view.always", PrefValue::Bool(v)) => d.always_default_view = v,
            ("view.text_links", PrefValue::Bool(v)) => d.text_links = v,
            ("view.units", PrefValue::Choice(id)) => d.units = lookup(&unit_table(), &id).unwrap_or(d.units),
            ("view.scroll_speed", PrefValue::Choice(id)) => d.scroll_speed = lookup(&speed_table(), &id).unwrap_or(d.scroll_speed),
            ("view.invert_middle", PrefValue::Bool(v)) => d.invert_middle_drag = v,
            ("comment.author", PrefValue::Text(v)) => d.author = v.chars().take(crate::MAX_AUTHOR_CHARS).collect(),
            ("comment.hide_hover", PrefValue::Bool(v)) => d.hide_empty_highlight_hover = v,
            ("fill.flatten", PrefValue::Bool(v)) => d.flatten_fill_sign_on_save = v,
            ("fill.ask_lock", PrefValue::Bool(v)) => d.ask_to_lock_signatures = v,
            ("fill.date_preset", PrefValue::Choice(id)) => {
                if id != self.texts.date_custom_id {
                    d.date_format = id;
                }
            }
            ("fill.date_language", PrefValue::Choice(id)) => d.date_language = (id != FOLLOW_ID).then_some(id),
            ("javascript.enable", PrefValue::Bool(v)) => d.javascript = v,
            // Local build ▸ Interface fonts and Background behind pages. The two text boxes (family and
            // picture) are custom rows and write the draft themselves.
            ("fonts.han_style", PrefValue::Choice(id)) => d.han_style = lookup(&han_style_table(), &id).unwrap_or(d.han_style),
            ("fonts.han_scale", PrefValue::Choice(id)) => d.han_scale = lookup(&han_scale_table(), &id).unwrap_or(d.han_scale),
            ("fonts.grid_fit", PrefValue::Bool(v)) => d.han_grid_fit = v,
            ("appearance.background", PrefValue::Choice(id)) => {
                // A colour chosen from the theme or a picture starts at the dim reading colour, as the
                // full-screen menu's own dim item does.
                if id == "color" && d.background_mode != "color" {
                    d.background_colour = crate::reading_background::DIM;
                }
                d.background_mode = id;
            }
            ("appearance.background.color", PrefValue::Color(c)) => d.background_colour = [c.0[0], c.0[1], c.0[2]],
            ("appearance.background.tile", PrefValue::Bool(v)) => d.background_tile = v,
            _ => {}
        }
    }

    fn custom_row(&mut self, ui: &mut Ui, key: &str) -> bool {
        if key == "fill.date_pattern" {
            let before = self.draft.date_format.clone();
            let mut text = self.draft.date_format.clone();
            TextField::new(tl!("Pattern"), Bind::bound(&mut text)).limit(pdfcraft_engine::dates::MAX_DATE_FORMAT_CHARS).show(ui);
            self.draft.date_format = text;
            match &self.texts.today {
                Ok(today) => {
                    let line = i18n::fmt(tl!("Today: {date}"), &[("date", today)]);
                    Notice::new(Tone::Info, Label::from(line)).layout(NoticeLayout::Inline).show(ui);
                }
                Err(e) => {
                    Notice::new(Tone::Bad, Label::from(e.clone())).layout(NoticeLayout::Inline).show(ui);
                }
            }
            if !self.texts.unwritable.is_empty() {
                Notice::new(Tone::Warn, Label::from(self.texts.unwritable.clone())).layout(NoticeLayout::Inline).show(ui);
            }
            return self.draft.date_format != before;
        }
        match key {
            "fonts.interface" => self.interface_font_row(ui),
            "fonts.document" => self.document_font_row(ui),
            "appearance.background.picture" => self.background_picture_row(ui),
            "general.default_app" => self.default_app_row(ui),
            _ => false,
        }
    }

    fn custom_page(&mut self, ui: &mut Ui, page: &str) -> bool {
        if page != "appearance" {
            return false;
        }
        let before = self.selection.clone();
        // PdfCraft keeps its own appearance and no favourite themes (L-224).
        let suite = self.app.suite_view();
        let system_dark = craft::ui::runtime::env::system_appearance(self.ctx).appearance.mode == Some(craft::theme::Mode::Dark);
        AppearancePage::new(&suite, Bind::bound(&mut *self.selection))
            .can_favorite(false)
            .size(false)
            .text_size(false)
            .contrast(false)
            .system_dark(system_dark)
            .show(ui);
        *self.selection != before
    }

    fn reset_page(&mut self, page: &str) {
        let fresh = PrefsDraft::defaults();
        let d = &mut *self.draft;
        match page {
            "general" => {
                d.language = fresh.language;
                i18n::set_current(Lang::from_pref(&d.language));
                d.ui_scale = fresh.ui_scale;
                d.tools_right = fresh.tools_right;
                d.rail_right = fresh.rail_right;
                d.animation = fresh.animation;
                d.reopen_last_session = fresh.reopen_last_session;
                d.restore_last_view = fresh.restore_last_view;
                d.reload_changed_files = fresh.reload_changed_files;
                d.update_check_at_start = fresh.update_check_at_start;
                d.show_secured_notice = fresh.show_secured_notice;
                d.recent_limit = fresh.recent_limit;
                d.system_title_bar = fresh.system_title_bar;
            }
            "appearance" => {
                *self.selection = SelectionChange::default();
                d.show_page_edge_shadows = fresh.show_page_edge_shadows;
                d.reading_colors = fresh.reading_colors;
                d.custom_reading_colors = fresh.custom_reading_colors;
                d.highlight_fields = fresh.highlight_fields;
                d.background_mode = fresh.background_mode;
                d.background_colour = fresh.background_colour;
                d.background_tile = fresh.background_tile;
                d.background_picture = fresh.background_picture;
            }
            // The interface size is the General page's setting, so resetting fonts leaves `ui_scale`
            // alone and only stops the pixel box showing text typed over it.
            "fonts" => {
                d.interface_font = fresh.interface_font;
                d.document_font = fresh.document_font;
                d.han_style = fresh.han_style;
                d.han_scale = fresh.han_scale;
                d.han_grid_fit = fresh.han_grid_fit;
                d.size_text = fresh.size_text;
                d.size_typed = fresh.size_typed;
                d.size_error = fresh.size_error;
            }
            "documents" => {
                d.default_mode = fresh.default_mode;
                d.view_defaults = fresh.view_defaults;
                d.full_screen_fill = fresh.full_screen_fill;
                d.full_screen_escape_exits = fresh.full_screen_escape_exits;
                d.always_default_view = fresh.always_default_view;
                d.text_links = fresh.text_links;
                d.units = fresh.units;
                d.scroll_speed = fresh.scroll_speed;
                d.invert_middle_drag = fresh.invert_middle_drag;
            }
            "comment" => {
                d.author = fresh.author;
                d.hide_empty_highlight_hover = fresh.hide_empty_highlight_hover;
            }
            "fill" => {
                d.flatten_fill_sign_on_save = fresh.flatten_fill_sign_on_save;
                d.ask_to_lock_signatures = fresh.ask_to_lock_signatures;
                d.date_format = fresh.date_format;
                d.date_language = fresh.date_language;
            }
            "javascript" => d.javascript = fresh.javascript,
            _ => {}
        }
    }

    fn nested(&mut self, ui: &mut Ui) {
        self.host.run(ui);
        let answered = self.answers.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default();
        for (key, colour) in answered {
            self.set_color(&key, colour);
        }
        // A background picture is chosen by the file dialog, which writes the app. With the row open, the
        // draft has to spell the same path, or Apply would put the old choice back.
        if self.draft.background_mode == "image"
            && let Some(path) = self.app.canvas_background.path_text()
            && path != self.draft.background_picture
        {
            self.draft.background_picture = path;
            self.draft.background_tile = self.app.canvas_background.tiles();
        }
    }

    fn nested_open(&self) -> bool {
        !self.host.is_empty()
    }
}

impl PreferencesDraft for Prefs<'_> {
    fn differs(&self) -> bool {
        let mut saved = PrefsDraft::from_app(self.app);
        // Opening the custom colour controls is a UI choice, even if no colour has changed.
        saved.custom_reading_colors = self.draft.custom_reading_colors;
        // The size box's text is one spelling of `ui_scale`, not a setting of its own: what is being typed
        // (or refused) never counts as a change.
        saved.size_text = self.draft.size_text.clone();
        saved.size_typed = self.draft.size_typed;
        saved.size_error = self.draft.size_error.clone();
        *self.draft != saved || *self.selection != SelectionChange::default()
    }

    fn can_ok(&self) -> bool {
        self.texts.today.is_ok() && self.draft.size_error.is_empty()
    }

    fn apply(&mut self) -> Result<(), String> {
        let d = self.draft.clone();
        self.app.date_text(Some(&d.date_format))?;
        let old_defaults = self.app.view_defaults;
        let old_always = self.app.always_default_view;

        // The date settings can still be refused by the session; they go first so a failure leaves the app unchanged.
        self.app.session.set_date_format(&d.date_format).map_err(|_| tl!("The date pattern can't be used.").to_string())?;
        self.app.session.set_date_language(d.date_language.as_deref()).map_err(|_| tl!("The date language can't be used.").to_string())?;

        self.app.language = d.language;
        i18n::set_current(Lang::from_pref(&self.app.language));
        self.app.ui_scale = d.ui_scale;
        crate::side_panels::set_tools_on_right(self.app, d.tools_right)?;
        crate::side_panels::set_rail_side(self.app, if d.rail_right { DockSide::End } else { DockSide::Start })?;
        self.app.animation_effects = d.animation;
        self.app.reopen_last_session = d.reopen_last_session;
        self.app.restore_last_view = d.restore_last_view;
        self.app.reload_changed_files = d.reload_changed_files;
        self.app.update_check_at_start = d.update_check_at_start;
        self.app.show_secured_notice = d.show_secured_notice;
        self.app.recent_limit = d.recent_limit;
        self.app.recent.truncate(d.recent_limit);
        let title_bar = if d.system_title_bar { TitleBarPref::System } else { TitleBarPref::Integrated };
        if title_bar != self.app.title_bar_choice {
            self.app.title_bar_choice = title_bar;
            self.app.set_title_bar_choice(self.ctx, title_bar);
            self.app.applied_title_bar = Some(title_bar);
        }
        self.app.show_page_edge_shadows = d.show_page_edge_shadows;
        self.app.set_reading_colors(d.reading_colors);
        // Local build ▸ Interface fonts: the faces go onto the app, and `app::logic` reinstalls the stack
        // when they differ from the one it installed last, so writing the choices is the whole apply.
        self.app.ui_fonts.set_interface(Some(&d.interface_font));
        self.app.ui_fonts.set_document(Some(&d.document_font));
        self.app.ui_fonts.han = d.han_style;
        self.app.ui_fonts.scale = d.han_scale;
        self.app.ui_fonts.grid_fit = d.han_grid_fit;
        // Local build ▸ Background behind pages. A picture row with no picture chosen is not a background:
        // the row says so rather than showing the theme as if the picture had been applied (AGENTS.md §15).
        let background = match d.background_mode.as_str() {
            "color" => CanvasBackground::Color(d.background_colour),
            "image" if !d.background_picture.trim().is_empty() => {
                CanvasBackground::Image { path: std::path::PathBuf::from(d.background_picture.trim()), tile: d.background_tile }
            }
            "image" => {
                self.app.notify_tr("Choose a picture first; until then the area behind the pages follows the theme.");
                CanvasBackground::Follow
            }
            _ => CanvasBackground::Follow,
        };
        self.app.set_canvas_background(background);
        self.app.default_mode = d.default_mode;
        self.app.view_defaults = d.view_defaults;
        self.app.full_screen_fill = d.full_screen_fill;
        self.app.full_screen_escape_exits = d.full_screen_escape_exits;
        self.app.highlight_fields = d.highlight_fields;
        self.app.always_default_view = d.always_default_view;
        self.app.text_links = d.text_links;
        self.app.units = d.units;
        self.app.scroll_speed = d.scroll_speed;
        self.app.invert_middle_drag = d.invert_middle_drag;
        self.app.comment_prefs.author = d.author;
        self.app.comment_prefs.hide_empty_highlight_hover = d.hide_empty_highlight_hover;
        self.app.flatten_fill_sign_on_save = d.flatten_fill_sign_on_save;
        self.app.ask_to_lock_signatures = d.ask_to_lock_signatures;

        self.app.session.set_javascript(d.javascript);
        self.app.apply_selection(std::mem::take(&mut *self.selection));

        let defaults = self.app.view_defaults;
        let changes = ViewPrefChanges {
            always_reset: old_always != self.app.always_default_view,
            layout: old_defaults.display != defaults.display,
            continuous: old_defaults.continuous != defaults.continuous,
            gaps: old_defaults.page_gaps != defaults.page_gaps,
            fit: old_defaults.fit != defaults.fit,
            zoom: old_defaults.zoom != defaults.zoom,
        };
        if self.app.always_default_view && changes.any() {
            for view in &mut self.app.views {
                apply_view_pref_changes(view, &defaults, changes);
            }
        } else if let Some(view) = self.app.active.and_then(|i| self.app.views.get_mut(i)) {
            apply_view_pref_changes(view, &defaults, ViewPrefChanges { always_reset: false, ..changes });
        }
        Ok(())
    }

    fn cancel(&mut self) {
        i18n::set_current(Lang::from_pref(&self.app.language));
        *self.selection = SelectionChange::default();
    }
}

impl Prefs<'_> {
    fn general_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let t = &self.texts;
        let mut languages = vec![Entry::new(i18n::AUTO, tl!("Auto"))];
        let drawable = |text: &str| picker_text_is_drawable(self.ctx, text);
        languages.extend(Lang::for_picker_by(|l| l.picker_name(drawable)).into_iter().map(|l| Entry::new(l.code(), l.picker_name(drawable))));
        let language = if Lang::from_code(&d.language).is_some() { d.language.as_str() } else { i18n::AUTO };
        let mut scales = vec![Entry::new(AUTO_ID, t.auto_scale.clone())];
        scales.extend(t.scale_ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())));
        let scale = d.ui_scale.map_or(AUTO_ID, |f| {
            t.scale_ids.iter().find(|(id, _)| id.parse::<u32>().is_ok_and(|p| p == ui_scale::percent(f))).map_or(AUTO_ID, |(id, _)| id.as_str())
        });
        let mut rows = vec![
            RowSpec::new("general.language", tl!("Interface language"), RowKind::choice(language, languages)),
            RowSpec::new("general.scale", tl!("Interface size"), RowKind::choice(scale, scales))
                .help(tl!("Auto follows the system's text size. Pages always render at the display's full resolution.")),
            choice_row("general.tools_side", tl!("Tools panel side"), d.tools_right, &side_table()),
            choice_row("general.rail_side", tl!("Navigation rail side"), d.rail_right, &side_table()),
            choice_row("general.animation", tl!("Animation effects"), d.animation, &animation_table()),
        ];
        #[cfg(not(target_arch = "wasm32"))]
        {
            rows.push(RowSpec::new(
                "general.reopen",
                tl!("Reopen the files that were open when PdfCraft last closed"),
                RowKind::Bool(d.reopen_last_session),
            ));
            rows.push(RowSpec::new(
                "general.restore_view",
                tl!("Restore the last view (page, zoom and page display) when a document is opened again"),
                RowKind::Bool(d.restore_last_view),
            ));
            rows.push(RowSpec::new("general.reload", tl!("Reload documents when their files change on disk"), RowKind::Bool(d.reload_changed_files)));
            rows.push(RowSpec::new("general.updates", tl!("Check for updates when PdfCraft starts"), RowKind::Bool(d.update_check_at_start)));
        }
        rows.push(RowSpec::new("general.secured_notice", tl!("Show a notice when a document is secured"), RowKind::Bool(d.show_secured_notice)));
        // Local build ▸ Preferences ▸ General: which program opens a `.pdf` belongs to the operating
        // system, so PdfCraft only hands the person to the page that decides it. Where there is no such
        // page to name, the row isn't drawn.
        if crate::platform::default_app::supported() {
            rows.push(
                RowSpec::new("general.default_app", tl!("Default PDF app"), RowKind::CustomRows)
                    .help(tl!("The system keeps this choice, so PdfCraft never changes it by itself.")),
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        rows.push(
            RowSpec::new("general.recent", tl!("Recent files to keep"), RowKind::int(d.recent_limit as i64, 0..=crate::RECENT_FILES_MAX as i64))
                .help(tl!("Lowering this forgets the oldest files. At 0 there is no list.")),
        );
        rows.push(
            RowSpec::new("general.title_bar", tl!("Use system title bar"), RowKind::Bool(d.system_title_bar))
                .help(tl!(
                    "Show a basic title bar for the window buttons instead of the tab strip. GNOME doesn't draw title bars for apps, so this one doesn't follow its theme."
                ))
                .visible(self.app.system_title_bar_available(self.ctx)),
        );
        PageSpec::new("general", tl!("General & Interface"), rows)
    }

    fn appearance_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let mode = if d.custom_reading_colors { "custom" } else { d.reading_colors.mode_name() };
        let presets = reading_presets();
        let mut modes: Vec<_> = presets.iter().map(|(id, label, _)| Entry::new(*id, *label)).collect();
        modes.push(Entry::new("custom", tl!("Custom")));
        let custom = mode == "custom";
        let (text, background, only_black, line_art) =
            d.reading_colors.params.map_or(([0, 0, 0], [255, 255, 255], false, true), |p| (p.text, p.background, p.only_black, p.line_art));
        let reading = vec![
            RowSpec::new("appearance.reading.mode", tl!("Reading colours"), RowKind::choice(mode, modes)),
            RowSpec::new("appearance.reading.text", tl!("Text"), RowKind::Color(rgb(text))).enabled(custom),
            RowSpec::new("appearance.reading.background", tl!("Page background"), RowKind::Color(rgb(background))).enabled(custom),
            RowSpec::new("appearance.reading.only_black", tl!("Only change the colour of black text or line art"), RowKind::Bool(only_black))
                .enabled(custom),
            RowSpec::new("appearance.reading.line_art", tl!("Change the colour of line art as well as text"), RowKind::Bool(line_art))
                .enabled(custom),
        ];
        let display = vec![
            RowSpec::new("appearance.edge_shadows", tl!("Show Page Edge Shadows"), RowKind::Bool(d.show_page_edge_shadows)),
            RowSpec::new("appearance.highlight_fields", tl!("Highlight fields"), RowKind::Bool(d.highlight_fields)),
        ];
        // Local build ▸ Preferences ▸ Background behind pages (`crate::reading_background`).
        let background_entries: Vec<Entry<&'static str>> = background_table().into_iter().map(|(id, label)| Entry::new(id, label)).collect();
        let is_colour = d.background_mode == "color";
        let is_image = d.background_mode == "image";
        let background = vec![
            RowSpec::new("appearance.background", tl!("Background behind pages"), RowKind::choice(d.background_mode.as_str(), background_entries))
                .help(tl!("What you see only: neither the colour nor the picture becomes part of the PDF.")),
            RowSpec::new("appearance.background.color", tl!("Background colour"), RowKind::Color(rgb(d.background_colour))).visible(is_colour),
            RowSpec::new("appearance.background.picture", tl!("Picture"), RowKind::CustomRows).visible(is_image),
            RowSpec::new("appearance.background.tile", tl!("Repeat the picture instead of stretching it"), RowKind::Bool(d.background_tile))
                .visible(is_image),
        ];
        PageSpec::custom("appearance", tl_ctx!("theme", "Appearance"))
            .group(GroupSpec::new(None, display))
            .group(GroupSpec::new(Some(tl!("Reading colours")), reading))
            .group(GroupSpec::new(Some(tl!("Background behind pages")), background))
            .footnote(tl!("Colours are remapped while rendering; the document itself never changes."))
    }

    /// Local build ▸ Preferences ▸ Interface fonts: the face the interface is drawn with, the size asked
    /// for in screen pixels, the Han faces, and the face a PDF without its own font falls back to.
    fn fonts_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let rows = vec![
            RowSpec::new("fonts.interface", tl!("Interface font"), RowKind::CustomRows)
                .keywords(tl!("Font size"))
                .help(tl!("The family is applied the moment it is chosen; PdfCraft's own face is used when the box is empty.")),
            choice_row("fonts.han_style", tl!("Han faces"), d.han_style, &han_style_table())
                .pills(true)
                .help(tl!("Which Han faces lead Chinese and Japanese text when the interface font doesn't have them.")),
            choice_row("fonts.han_scale", tl!("Han size"), d.han_scale, &han_scale_table())
                .pills(true)
                .help(tl!("Han glyphs drawn larger than the size the interface says, which fills their squares better.")),
            RowSpec::new("fonts.grid_fit", tl!("Fit Han strokes to the pixel grid"), RowKind::Bool(d.han_grid_fit))
                .help(tl!("Crisper Chinese at 100–150% zoom, at the cost of slightly squarer shapes.")),
            RowSpec::new("fonts.document", tl!("Font for PDFs without their own"), RowKind::CustomRows)
                .help(tl!("A PDF that names a Chinese font without embedding it is drawn on screen with this installed font. Saved files, printing and OCR never use a font from this machine.")),
        ];
        PageSpec::new("fonts", tl!("Interface fonts"), rows)
    }

    /// The family box and the height box on one line: two spellings of the one choice about how large the
    /// interface is drawn. A name this machine doesn't have is kept, with the row saying so, because the
    /// person may install it tomorrow; a height the interface can't be drawn at changes nothing.
    fn interface_font_row(&mut self, ui: &mut Ui) -> bool {
        let shown = if self.draft.size_typed { self.draft.size_text.clone() } else { self.shown_size_px() };
        let families: Vec<Entry<String>> = self.texts.families.iter().map(|name| Entry::new(name.clone(), name.clone())).collect();
        // The offered heights are the whole pixels a person asks for, spelled as the box spells them, so
        // choosing one and typing it come to the same text. `Auto` is the way back to the system's size.
        let mut sizes: Vec<Entry<String>> = self.texts.size_ids.iter().map(|id| Entry::new(format!("{id} px"), format!("{id} px"))).collect();
        sizes.push(Entry::new("auto".to_string(), tl!("Follow the system").to_string()));
        let mut family = self.draft.interface_font.clone();
        let mut size = shown.clone();
        Row::new().show(ui, |ui, _| {
            ComboBox::new(tl!("Interface font"), Bind::bound(&mut family), &families).placeholder(tl!("Built-in")).show(ui);
            ComboBox::new(tl!("Font size"), Bind::bound(&mut size), &sizes).placeholder(tl!("Auto")).show(ui);
        });
        match ui_scale::parse_px(&size) {
            Ok(factor) => {
                self.draft.ui_scale = factor;
                self.draft.size_error.clear();
            }
            Err(_) => {
                let range = format!("{}–{} px", ui_scale::format_px(ui_scale::PX_MIN), ui_scale::format_px(ui_scale::PX_MAX));
                self.draft.size_error = i18n::fmt(
                    tl!("{size} is not a size in pixels. Type a number from {range}, or clear the box to follow the system."),
                    &[("size", &size), ("range", &range)],
                );
            }
        }
        if size != shown {
            self.draft.size_typed = true;
            self.draft.size_text = size;
        }
        if !family.is_empty() && !crate::ui_fonts::UiFonts::is_installed(&family) {
            Text::new(tl!("That name is not one of this machine's installed families; PdfCraft keeps it in case you install it later."))
                .role(TypeRole::Caption)
                .shade(Shade::Muted)
                .show(ui);
        }
        if !self.draft.size_error.is_empty() {
            Text::new(self.draft.size_error.clone()).role(TypeRole::Caption).tone(Tone::Bad).show(ui);
        }
        let changed = family != self.draft.interface_font;
        self.draft.interface_font = family;
        changed
    }

    /// The family a PDF that names a Chinese font without embedding it is drawn with.
    fn document_font_row(&mut self, ui: &mut Ui) -> bool {
        let families: Vec<Entry<String>> = self.texts.families.iter().map(|name| Entry::new(name.clone(), name.clone())).collect();
        let mut family = self.draft.document_font.clone();
        ComboBox::new(tl!("Font for PDFs without their own"), Bind::bound(&mut family), &families).placeholder(tl!("Choose automatically")).show(ui);
        if !family.is_empty() && !crate::ui_fonts::UiFonts::is_installed(&family) {
            Text::new(tl!("That name is not one of this machine's installed families; PdfCraft keeps it in case you install it later."))
                .role(TypeRole::Caption)
                .shade(Shade::Muted)
                .show(ui);
        }
        let changed = family != self.draft.document_font;
        self.draft.document_font = family;
        changed
    }

    /// The body height the size box spells: what the interface is drawn at on this screen right now,
    /// including the system's own text scaling when the size follows it.
    fn shown_size_px(&self) -> String {
        let system = craft::ui::runtime::env::system_text_scale(self.ctx).unwrap_or(1.0);
        let native = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        format!("{} px", ui_scale::format_px(ui_scale::body_px(self.draft.ui_scale, system, native)))
    }

    /// The picture behind the pages: its path, and the button that chooses another one. The pick lands
    /// on the app, and `nested` pulls it back into the draft.
    fn background_picture_row(&mut self, ui: &mut Ui) -> bool {
        let mut path = self.draft.background_picture.clone();
        Row::new().show(ui, |ui, _| {
            TextField::new(tl!("Picture"), Bind::bound(&mut path)).show(ui);
            if Button::new(tl!("Picture…")).show(ui).clicked() {
                self.app.pick_canvas_background_dialog();
            }
        });
        let changed = path != self.draft.background_picture;
        self.draft.background_picture = path;
        changed
    }

    /// Handing the person to the operating system's page for the default app. Nothing here changes the
    /// setting itself, so no draft value moves. The question and its button share a line, so the button
    /// reads as the answer to the question beside it and never covers it.
    fn default_app_row(&mut self, ui: &mut Ui) -> bool {
        Row::new().show(ui, |ui, _| {
            Text::new(tl!("Make PdfCraft your default PDF app?")).role(TypeRole::Body).show(ui);
            if Button::new(tl!("Open default app settings")).show(ui).clicked() {
                self.app.open_default_app_settings();
                self.app.notify_tr("Your system's default-app page opened; PdfCraft doesn't set the default itself.");
            }
        });
        false
    }

    fn documents_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let v = &d.view_defaults;
        let rows = vec![
            choice_row("view.mode", tl!("Default workspace mode"), d.default_mode, &mode_table())
                .help(tl!("Used when opening PDFs. An explicit launch or control mode takes precedence for the session.")),
            choice_row("view.layout", tl!("Default page display"), v.display, &layout_table()),
            RowSpec::new("view.continuous", tl!("Continuous scrolling"), RowKind::Bool(v.continuous)),
            RowSpec::new("view.gaps", tl!("Show gaps between pages"), RowKind::Bool(v.page_gaps))
                .help(tl!("Hide gaps to join page edges. Margins inside the PDF remain unchanged.")),
            RowSpec::new("view.full_screen_fill", tl!("Full screen fills the screen with one page at a time"), RowKind::Bool(d.full_screen_fill))
                .help(tl!("Turn off to keep the page display, such as continuous scrolling, in full screen.")),
            RowSpec::new("view.full_screen_escape", tl!("Esc leaves full screen"), RowKind::Bool(d.full_screen_escape_exits))
                .help(tl!("Turn off so that only Ctrl+L (⌘L on macOS) leaves full screen, as for a kiosk display.")),
            choice_row("view.fit", tl!("Default zoom"), v.fit, &fit_table())
                .help(tl!("Used when a PDF doesn't ask for a layout or zoom. Continuous scrolling never snaps between pages.")),
            RowSpec::new("view.zoom", tl!("Custom zoom (%)"), RowKind::int((v.zoom * 100.0).round() as i64, 8..=6400)),
            RowSpec::new("view.always", tl!("Always use my default zoom and page layout"), RowKind::Bool(d.always_default_view)),
            RowSpec::new("view.text_links", tl!("Open web and email addresses written in the page text"), RowKind::Bool(d.text_links))
                .help(tl!("Only web (http, https) and email addresses open, and PdfCraft asks first, as for other links.")),
            choice_row("view.units", tl!("Units"), d.units, &unit_table()).help(tl!("For page sizes and margins.")),
            choice_row("view.scroll_speed", tl!("Scroll speed (mouse wheel and arrow keys)"), d.scroll_speed, &speed_table()),
            RowSpec::new("view.invert_middle", tl!("Invert middle-button drag"), RowKind::Bool(d.invert_middle_drag))
                .help(tl!("Panning or auto-scrolling with the middle (wheel) button moves the page the other way.")),
        ];
        PageSpec::new("documents", tl!("Documents and view"), rows)
    }

    fn comment_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let rows = vec![
            RowSpec::new("comment.author", tl!("Name on new comments"), RowKind::Text(d.author.as_str())),
            RowSpec::new(
                "comment.hide_hover",
                tl!("Hide hover previews for highlights without comment text"),
                RowKind::Bool(d.hide_empty_highlight_hover),
            ),
        ];
        PageSpec::new("comment", tl!("Comment"), rows)
    }

    fn fill_sign_page(&self) -> PageSpec<'_> {
        use pdfcraft_engine::dates::{DATE_FORMATS, DATE_LANGUAGES};
        let d = &*self.draft;
        let t = &self.texts;
        let preset = DATE_FORMATS.iter().position(|f| *f == d.date_format).and_then(|i| DATE_FORMATS.get(i).copied()).unwrap_or(t.date_custom_id);
        let mut presets: Vec<_> = DATE_FORMATS.iter().zip(&t.date_samples).map(|(f, sample)| Entry::new(*f, sample.clone())).collect();
        presets.push(Entry::new(t.date_custom_id, tl!("Custom")));
        let mut languages = vec![Entry::new(FOLLOW_ID, t.date_follow.clone())];
        languages.extend(DATE_LANGUAGES.iter().map(|l| Entry::new(l.code, date_language_picker_name(self.ctx, l))));
        let language = d.date_language.as_deref().filter(|c| DATE_LANGUAGES.iter().any(|l| l.code == *c)).unwrap_or(FOLLOW_ID);
        let rows = vec![
            RowSpec::new("fill.flatten", tl!("Flatten Fill & Sign when saving"), RowKind::Bool(d.flatten_fill_sign_on_save))
                .help(tl!("Text, marks and signatures become part of the page. Other comments stay editable.")),
            RowSpec::new(
                "fill.ask_lock",
                tl!("Otherwise, ask on the first save after a signature is placed"),
                RowKind::Bool(d.ask_to_lock_signatures),
            )
            .enabled(!d.flatten_fill_sign_on_save),
            RowSpec::new("fill.date_preset", tl!("Fill & Sign dates"), RowKind::choice(preset, presets)).keywords(tl!("Date format")),
            RowSpec::new("fill.date_pattern", tl!("Pattern"), RowKind::CustomRows).keywords(tl!("Date format")).help(t.date_help.as_str()),
            RowSpec::new("fill.date_language", tl!("Language"), RowKind::choice(language, languages)).keywords(tl!("Date format")),
        ];
        PageSpec::new("fill", tl!("Fill & Sign"), rows)
    }

    fn javascript_page(&self) -> PageSpec<'_> {
        let rows = vec![
            RowSpec::new("javascript.enable", tl!("Enable Acrobat JavaScript"), RowKind::Bool(self.draft.javascript)).help(tl!(
                "Scripts run in a sandbox without file or network access. A script that asks to open a web page needs your permission first. With JavaScript off, Acrobat's standard format, validate and calculate functions still work."
            )),
        ];
        PageSpec::new("javascript", "JavaScript", rows)
    }
}

#[derive(Clone, Copy, Default)]
struct ViewPrefChanges {
    always_reset: bool,
    layout: bool,
    continuous: bool,
    gaps: bool,
    fit: bool,
    zoom: bool,
}

impl ViewPrefChanges {
    /// Whether any default or the "always" switch changed.
    fn any(self) -> bool {
        self.always_reset || self.layout || self.continuous || self.gaps || self.fit || self.zoom
    }
}

fn apply_view_pref_changes(view: &mut crate::DocView, defaults: &ViewDefaults, changes: ViewPrefChanges) {
    if changes.always_reset || changes.gaps {
        view.view.page_gaps = defaults.page_gaps;
    }
    if let Some(saved) = view.saved_display_mut() {
        if changes.always_reset || changes.layout {
            saved.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            saved.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            saved.fit = defaults.fit;
            if defaults.fit == Fit::None {
                saved.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            saved.fit = Fit::None;
            saved.zoom = defaults.zoom;
        }
    } else {
        // The page view's next pass takes the display, fit and zoom from its state and keeps the current page in view.
        let shown = &mut view.view;
        if changes.always_reset || changes.layout {
            shown.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            shown.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            shown.fit = defaults.fit;
            if defaults.fit == Fit::None {
                shown.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            shown.fit = Fit::None;
            shown.zoom = defaults.zoom;
        }
    }
}
