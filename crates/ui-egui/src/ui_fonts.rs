//! Preferences ▸ Appearance ▸ Interface fonts: the faces the user chooses for the chrome, and the
//! face a Chinese font a PDF names but does not embed is drawn with.
//!
//! Three things the bundled faces cannot decide for a machine (plan §根因): which family the
//! interface is written in when the user has one they prefer, how large Han glyphs look next to
//! Latin ones in the same line, and how sharply they are rasterized. All three are `FontTweak`s
//! and family order, so they change nothing about layout, spacing or the sizes in the style sheet,
//! and they only ever read a font already installed on this machine — never embedded, shipped,
//! committed, saved into a PDF, or shown in a published screenshot (`PDFCRAFT_SYSTEM_FONTS=0`).
//!
//! The seam is craft's font stack: [`UiFonts::install`] builds the stack [`crate::fonts::ui_fonts`]
//! describes for the interface language, edits it with [`UiFonts::apply`], and installs the result.
//! The edits are the three the stack builder cannot itself take: the chosen family at the head of
//! the interface families, the chosen Han face ahead of the build's Han faces in every chain, and
//! the size compensation and grid fitting on the data of every Han face in the stack.

use craft::ui::fonts::{FontRef, SEMIBOLD, Stack};
use craft_i18n::Han;
use egui::epaint::text::{FallbackAlign, HintingTarget, SmoothHinting};
use egui::{FontData, FontFamily, FontId};

use crate::i18n::Lang;

/// The register name of the interface family the user chose.
pub const USER_INTERFACE: &str = "user-interface";
/// The register name of the Han family the user chose.
pub const USER_HAN: &str = "user-han";

/// The family of the medium-weight interface face, as `crate::fonts` registers it.
const MEDIUM: &str = "medium";

/// Faces of the installed list looked at when choosing a Han family: enough to find the right face
/// of a collection, few enough that the choice stays instant.
const MAX_CANDIDATES: usize = 4;

/// The Han style Preferences ▸ Interface fonts offers for Chinese and Japanese text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HanStyle {
    /// The order the build and the interface language already give: no installed face is sought.
    #[default]
    Follow,
    /// Sans Han faces (黑体, ゴシック, Hei, Gothic, PingFang, YaHei).
    Gothic,
    /// Serif Han faces (宋体, 明朝, Mincho, Sun, Ming).
    Serif,
    /// Handwritten Han faces (楷体, 楷書, Kai, WenKai).
    Kai,
}

impl HanStyle {
    /// The settings and control-channel name of the style.
    pub fn code(self) -> &'static str {
        match self {
            Self::Follow => "follow",
            Self::Gothic => "gothic",
            Self::Serif => "serif",
            Self::Kai => "kai",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "follow" => Some(Self::Follow),
            "gothic" => Some(Self::Gothic),
            "serif" => Some(Self::Serif),
            "kai" => Some(Self::Kai),
            _ => None,
        }
    }

    /// The style's four picker entries, in the order the box lists them.
    pub fn all() -> [Self; 4] {
        [Self::Follow, Self::Gothic, Self::Serif, Self::Kai]
    }

    /// Folded family-name parts that say a face is of this style. CJK families only: a bare
    /// "serif" or "sans" would also match Latin faces, which draw no Han glyph.
    fn hints(self) -> &'static [&'static str] {
        match self {
            Self::Follow => &[],
            Self::Gothic => &["yahei", "hei", "gothic", "pingfang", "sanscjk", "hanssans", "jhenghei", "meiryo", "malgun", "dotum"],
            Self::Serif => &["song", "sun", "ming", "mincho", "serifcjk", "hanserif", "batang", "sung"],
            Self::Kai => &["kai", "wenkai", "kaishu", "biaokai", "dfkai"],
        }
    }

    /// Folded parts that say a face is *not* of this style even though [`HanStyle::hints`] matched:
    /// 仿宋 (FangSong) answers to "song" but is its own style, and 黑体 answers to "hei", never
    /// asked for by 宋体.
    fn rejects(self) -> &'static [&'static str] {
        match self {
            Self::Serif => &["fangsong", "gothic", "hei"],
            Self::Gothic => &["mincho", "song", "sun", "kai"],
            Self::Kai => &["fangsong"],
            Self::Follow => &[],
        }
    }

    /// A character the face must have, so a name that only looks right cannot draw tofu. Each is
    /// the region's own, as in `pdfcraft_render::system_font`'s probes.
    fn probe(han: Option<Han>) -> char {
        match han {
            Some(Han::Simplified) => '\u{6B22}',                  // 欢
            Some(Han::Traditional | Han::HongKong) => '\u{8AAA}', // 說
            // Japanese, Korean and other Han regions share the ideograph set.
            _ => '\u{7269}', // 物
        }
    }
}

/// How much larger Han glyphs are drawn than their size says, to match the Latin ones beside them.
/// A visual scale only: line heights, spacing and layout are untouched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HanScale {
    /// Draw at the size the style sheet says.
    #[default]
    None,
    /// 3 % larger.
    Slight,
    /// 6 % larger.
    Normal,
    /// 9 % larger.
    Large,
}

impl HanScale {
    pub fn code(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Slight => "slight",
            Self::Normal => "normal",
            Self::Large => "large",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "none" => Some(Self::None),
            "slight" => Some(Self::Slight),
            "normal" => Some(Self::Normal),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    /// The four picker entries, in the order the box lists them.
    pub fn all() -> [Self; 4] {
        [Self::None, Self::Slight, Self::Normal, Self::Large]
    }

    /// The `FontTweak::scale` the choice asks for.
    pub fn factor(self) -> f32 {
        match self {
            Self::None => 1.0,
            Self::Slight => 1.03,
            Self::Normal => 1.06,
            Self::Large => 1.09,
        }
    }
}

/// The interface fonts as the user set them. Every choice defaults to what PdfCraft did before the
/// box existed, so a fresh install looks exactly as it used to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiFonts {
    /// An installed family to write the interface in, or `None` for the bundled Inter.
    pub interface: Option<String>,
    /// The Han style for Chinese and Japanese text.
    pub han: HanStyle,
    /// How much larger to draw Han glyphs.
    pub scale: HanScale,
    /// Whether Han stems are snapped to whole pixels: crisper, slightly less faithful shapes.
    pub grid_fit: bool,
    /// An installed family to draw a PDF's non-embedded Chinese fonts with, or `None` to follow
    /// the automatic candidates. On screen only, like every installed face.
    pub document: Option<String>,
}

/// The longest family name kept: settings are untrusted input, and a font name is short.
const MAX_NAME_CHARS: usize = 100;

/// `name` as it may be stored and matched: trimmed, of a sane length, and with nothing that would
/// break the settings file. `None` for the empty name, which means "no choice".
fn clean(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return None;
    }
    Some(name.to_owned())
}

/// A family name folded for matching: lower case without spaces, hyphens, underscores or dots.
fn fold(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '.')).flat_map(char::to_lowercase).collect()
}

/// `name` as the pickers match it: the same fold the font lists are sorted and compared with, so
/// "song ti" finds "Songti SC" and "MS Mincho" finds "MS-Mincho".
pub fn fold_match(name: &str) -> String {
    fold(name)
}

/// Whether the interface can draw every character of `name` with the faces it has now. A machine's
/// own font list is not ours to choose: it spells some families in scripts the interface has no
/// face for, and egui would draw boxes for them, so the pickers leave those out and the user finds
/// the same family under a name that is readable.
pub fn is_drawable(ctx: &egui::Context, name: &str) -> bool {
    let font = FontId::proportional(12.0);
    ctx.fonts_mut(|fonts| fonts.has_glyphs(&font, name))
}

/// `family` as craft's stack refers to it: the stack's families are exactly egui's three kinds,
/// so each maps onto the matching [`FontRef`] constructor.
fn font_ref(family: &FontFamily) -> FontRef {
    match family {
        FontFamily::Proportional => FontRef::proportional(),
        FontFamily::Monospace => FontRef::monospace(),
        FontFamily::Name(name) => FontRef::named(name),
    }
}

/// Whether a stack entry names one of the build's Han faces: a name of `han_names`, or a weighted
/// copy of one (craft registers a face set to another weight as `"name @{weight}"`).
fn is_han_name(name: &str, han_names: &[String]) -> bool {
    let base = name.split_once(" @").map_or(name, |(base, _)| base);
    han_names.iter().any(|han| han == base)
}

impl UiFonts {
    /// The name the user asks the interface to be written in, cleaned.
    pub fn set_interface(&mut self, name: Option<&str>) {
        self.interface = name.and_then(clean);
    }

    /// The name the user asks a PDF's non-embedded Chinese fonts to draw with, cleaned.
    pub fn set_document(&mut self, name: Option<&str>) {
        self.document = name.and_then(clean);
    }

    /// The installed families to offer in the pickers. Empty in a browser build, with installed
    /// faces switched off, or on a machine with no readable font directory. Sorted for the box,
    /// and each family once however its faces are spelled.
    ///
    /// A face that carries its name in another script is offered under both: Windows reports
    /// `simsun.ttc` as `SimSun` and `宋体`, and the word a person types is the one they see in their
    /// own font menu. Names that differ only by case, a space or a hyphen stay one row.
    pub fn installed_families() -> Vec<String> {
        if !Self::available() {
            return Vec::new();
        }
        let mut names: Vec<String> = Vec::new();
        for font in pdfcraft_render::installed_fonts::list() {
            names.extend(font.names.into_iter().filter(|name| !name.is_ascii()).chain([font.family]));
        }
        names.sort_by_key(|a| a.to_lowercase());
        let mut seen: Vec<String> = Vec::with_capacity(names.len());
        names.retain(|name| {
            let key = fold(name);
            if key.is_empty() || seen.contains(&key) {
                return false;
            }
            seen.push(key);
            true
        });
        names
    }

    /// Whether this machine has the family `name` under any spelling of it. Only a question for
    /// the notice beside a picker: `None` from the faces themselves means the choice does nothing.
    pub fn is_installed(name: &str) -> bool {
        if !Self::available() {
            return false;
        }
        pdfcraft_render::installed_fonts::find(name).is_some()
    }

    /// Whether this build may read the machine's fonts at all.
    pub fn available() -> bool {
        pdfcraft_render::installed_fonts::installed_fonts_allowed()
    }

    /// Build craft's stack for `lang`, put the choices onto it with [`Self::apply`], and install
    /// it. The on-demand system-face loader the app installed with its first stack notices this
    /// reinstall and re-registers its faces, so installing the edited stack alone keeps it working.
    pub fn install(&self, ctx: &egui::Context, lang: Lang) {
        let mut stack = crate::fonts::ui_fonts(lang).stack();
        self.apply(&mut stack, lang);
        stack.install(ctx);
    }

    /// Put the choices onto a built stack, before it is installed: the chosen interface family at
    /// the head of the proportional families, the chosen Han face ahead of the build's Han faces,
    /// and the size compensation and grid fitting on every Han face's data. Applying the same
    /// choices twice changes an already-edited stack by nothing: every edit sets, none multiplies.
    pub fn apply(&self, stack: &mut Stack, lang: Lang) {
        let han = craft_i18n::han(lang.code());
        // The build's own Han faces, by register name. `ui_cjk_fonts` is the same set whichever
        // region is preferred (only its order changes), so one list names every face to lead and
        // every face to tweak, in the weighted copies ("name @{weight}") as in the plain ones.
        let han_names: Vec<String> = pdfcraft_fonts::ui_cjk_fonts(false).iter().map(|f| f.name()).collect();
        // A snapshot of what craft built: `insert` and `replace` edit in place, and the chains and
        // face data to locate come from the stack's own current state.
        let defs = stack.flat_definitions();
        // The chosen Han face ahead of the build's own CJK faces in every chain, so shared
        // characters come from the style asked for rather than falling through to a Japanese face
        // first; a chain with no Han face yet gets the chosen one last, as before.
        if let Some(data) = self.han_face(han) {
            let data = self.tweak(data);
            for (family, chain) in &defs.families {
                if chain.iter().any(|n| n == USER_HAN) {
                    continue;
                }
                let at = chain.iter().position(|n| is_han_name(n, &han_names)).unwrap_or(usize::MAX);
                stack.insert(&font_ref(family), at, USER_HAN, data.clone());
            }
        }
        // Whether the face the person chose for the interface writes Han characters itself.
        if let Some((data, writes_han)) = self.interface_face(han) {
            // A chosen interface family that draws Han itself writes both scripts of a mixed line
            // from one face, so growing it grows the Latin beside it: that is a larger interface,
            // which the interface size already does. It gets the grid fitting and the baseline
            // placement, at scale 1.0.
            let data = if writes_han { self.tweak_scaled(data, 1.0) } else { data };
            // Code stays in JetBrains Mono: a proportional family would break its columns.
            for family in [FontRef::proportional(), FontRef::named(MEDIUM), FontRef::named(SEMIBOLD)] {
                stack.insert(&family, 0, USER_INTERFACE, data.clone());
            }
        }
        // The size compensation and grid fitting on the build's Han faces. `replace` sets whole
        // `FontData`, so this is the same edit whichever data the face had before.
        for (name, data) in &defs.font_data {
            if is_han_name(name, &han_names) {
                stack.replace(name, self.tweak((**data).clone()));
            }
        }
    }

    /// The tweaks a Han face carries: the size compensation, the grid fitting, and the baseline
    /// placement that keeps one line on one baseline (#1676).
    fn tweak(&self, data: FontData) -> FontData {
        self.tweak_scaled(data, self.scale.factor())
    }

    /// `tweak` with the size compensation spelled out, for the one case that cannot be
    /// compensated: a face writing the Latin and the Han of a line together grows both at once.
    fn tweak_scaled(&self, mut data: FontData, scale: f32) -> FontData {
        data.tweak.scale = scale;
        data.tweak.fallback_align = FallbackAlign::Baseline;
        if self.grid_fit {
            data.tweak.hinting = Some(true);
            data.tweak.hinting_target =
                HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, preserve_linear_metrics: false, ..Default::default() });
        } else {
            data.tweak.hinting = None;
            data.tweak.hinting_target = HintingTarget::default();
        }
        data
    }

    /// The bytes the user's interface family answers to, if this machine has it, and whether that
    /// face writes Han characters too. A family such as SimSun writes the whole interface, Latin
    /// included, which changes what the Han tweaks can usefully do.
    fn interface_face(&self, han: Option<Han>) -> Option<(FontData, bool)> {
        let name = self.interface.as_deref()?;
        if !Self::available() {
            return None;
        }
        let chosen = pdfcraft_render::installed_fonts::find(name)?;
        let (bytes, index) = chosen.read()?;
        if !parses(&bytes, index) {
            log::warn!("interface font {name:?} is not a font egui can read: {}", chosen.path.display());
            return None;
        }
        let writes_han = maps(&bytes, index, HanStyle::probe(han));
        log::info!("interface font: {} (face {index}){}", chosen.path.display(), if writes_han { ", writing Han as well" } else { "" });
        Some((crate::fonts::on_interface_baseline(FontData::from_blob(bytes, index)), writes_han))
    }

    /// The installed face of the chosen Han style that actually draws the interface language's Han
    /// characters. `None` for `Follow`, when installed faces are switched off, and when the machine
    /// has none — the build's own faces then stay in charge.
    fn han_face(&self, han: Option<Han>) -> Option<FontData> {
        if self.han == HanStyle::Follow || !Self::available() {
            return None;
        }
        let probe = HanStyle::probe(han);
        let hints = self.han.hints();
        let rejects = self.han.rejects();
        let mut tried = 0;
        for face in pdfcraft_render::installed_fonts::list() {
            let name = fold(&face.family);
            if !hints.iter().any(|h| name.contains(h)) || rejects.iter().any(|r| name.contains(r)) {
                continue;
            }
            tried += 1;
            if tried > MAX_CANDIDATES {
                break;
            }
            let Some((bytes, index)) = face.read() else { continue };
            if maps(&bytes, index, probe) {
                log::info!("Han interface font: {} (face {index})", face.path.display());
                return Some(crate::fonts::on_interface_baseline(FontData::from_blob(bytes, index)));
            }
        }
        log::info!("no installed {:?} face with the interface's Han glyphs is available here", self.han);
        None
    }

    /// The settings value.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            // `family`, not `interface`: the settings must not contain the word "interface", which
            // is how a test proves the transient "hide the interface" state is never saved.
            "family": self.interface,
            "han": self.han.code(),
            "scale": self.scale.code(),
            "grid_fit": self.grid_fit,
            "document": self.document,
        })
    }

    /// Settings read back: unknown, malformed or hostile values fall back to the default, and a
    /// family that is no longer installed is still kept, so uninstalling a font does not quietly
    /// rewrite what the user chose.
    pub fn from_json(value: &serde_json::Value) -> Self {
        let mut out = Self::default();
        // `family` is the key this build writes; `interface` is what settings from the earlier
        // local builds used, still read so upgrading keeps the chosen family.
        if let Some(name) = value.get("family").or_else(|| value.get("interface")).and_then(|v| v.as_str()) {
            out.set_interface(Some(name));
        }
        out.han = value.get("han").and_then(|v| v.as_str()).and_then(HanStyle::parse).unwrap_or_default();
        out.scale = value.get("scale").and_then(|v| v.as_str()).and_then(HanScale::parse).unwrap_or_default();
        out.grid_fit = value.get("grid_fit").and_then(serde_json::Value::as_bool).unwrap_or(false);
        if let Some(name) = value.get("document").and_then(|v| v.as_str()) {
            out.set_document(Some(name));
        }
        out
    }

    /// Tell the renderer which installed family stands in for a PDF's non-embedded Chinese fonts,
    /// and forget the faces it had chosen. On screen only: exports, printing and OCR never use an
    /// installed face, whatever is set here.
    pub fn apply_document_fallback(&self) {
        pdfcraft_render::set_fallback_override(self.document.clone());
    }
}

/// Whether the file's face at `index` parses at all, so a name pointing at something odd is
/// reported rather than installed as the interface's first face.
fn parses(bytes: &[u8], index: u32) -> bool {
    skrifa::FontRef::from_index(bytes, index).is_ok()
}

/// Whether the face at `index` parses and has `probe`.
fn maps(bytes: &[u8], index: u32, probe: char) -> bool {
    use skrifa::MetadataProvider as _;
    skrifa::FontRef::from_index(bytes, index).is_ok_and(|font| font.charmap().map(probe).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh install asks for nothing: the choices are the defaults and they round-trip.
    #[test]
    fn defaults_are_the_old_behaviour() {
        let ui = UiFonts::default();
        assert_eq!(ui.interface, None);
        assert_eq!(ui.han, HanStyle::Follow);
        assert_eq!(ui.scale, HanScale::None);
        assert!(!ui.grid_fit);
        assert_eq!(ui.document, None);
        assert_eq!(ui.scale.factor(), 1.0);
        let json = ui.to_json();
        assert_eq!(json["han"].as_str(), Some("follow"));
        assert_eq!(json["family"], serde_json::Value::Null);
        // What the app writes must never carry the word "interface": its absence is how the
        // settings prove the hidden-interface state is transient.
        assert!(!json.to_string().contains("interface"), "{json}");
        assert_eq!(UiFonts::from_json(&json), ui, "the default survives a round trip");
    }

    /// Codes round-trip, and a nonsense one is refused rather than guessed at.
    #[test]
    fn codes_round_trip() {
        for style in HanStyle::all() {
            assert_eq!(HanStyle::parse(style.code()), Some(style));
        }
        for scale in HanScale::all() {
            assert_eq!(HanScale::parse(scale.code()), Some(scale));
            assert!(scale.factor() >= 1.0 && scale.factor() <= 1.1);
        }
        assert_eq!(HanStyle::parse("bold"), None);
        assert_eq!(HanScale::parse("12"), None);
    }

    /// A stored name is trimmed and capped, control characters are refused, and the empty name
    /// means "no choice". Settings are untrusted input.
    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean("  SimSun "), Some("SimSun".to_owned()));
        assert_eq!(clean("   "), None);
        assert_eq!(clean("宋\u{0}体"), None);
        assert_eq!(clean(&"a".repeat(MAX_NAME_CHARS + 1)), None);
        let mut ui = UiFonts::default();
        ui.set_document(Some(""));
        assert_eq!(ui.document, None, "an empty name does not mean a font");
        ui.set_interface(Some("MS Mincho"));
        assert_eq!(ui.interface.as_deref(), Some("MS Mincho"));
    }

    /// Matching folds the way families are written in Windows' own font list.
    #[test]
    fn folding_ignores_the_separators_names_use() {
        assert_eq!(fold("Noto Sans CJK SC"), fold("notosanscjksc"));
        assert_eq!(fold("PingFang-SC"), "pingfangsc");
    }

    /// Every style's tables are folded, lowercase names, and the styles do not overlap: 仿宋 is not
    /// 宋体, and 黑体 is not a serif.
    #[test]
    fn style_tables_are_folded_and_disjoint() {
        for style in [HanStyle::Gothic, HanStyle::Serif, HanStyle::Kai] {
            for hint in style.hints() {
                assert_eq!(*hint, fold(hint), "{style:?}: {hint} is not folded");
            }
            for reject in style.rejects() {
                assert_eq!(*reject, fold(reject), "{style:?}: {reject} is not folded");
            }
            assert!(!style.hints().is_empty());
        }
        assert!(HanStyle::Follow.hints().is_empty());
        assert!(fold("FangSong").contains("song"), "仿宋 answers to Serif's hint...");
        assert!(HanStyle::Serif.rejects().contains(&"fangsong"), "...and is rejected by it");
        assert!(fold("SimHei").contains("hei"));
        assert!(!HanStyle::Serif.hints().iter().any(|h| fold("SimHei").contains(h)), "黑体 is not 宋体");
    }

    /// Malformed settings keep the defaults instead of being trusted.
    #[test]
    fn malformed_settings_fall_back() {
        let junk = serde_json::json!({ "family": 42, "han": "comic", "scale": ["1"], "grid_fit": "yes", "document": "\u{1}" });
        assert_eq!(UiFonts::from_json(&junk), UiFonts::default());
        let mixed = serde_json::json!({ "family": "KaiTi", "scale": "large", "grid_fit": true });
        let read = UiFonts::from_json(&mixed);
        assert_eq!(read.interface.as_deref(), Some("KaiTi"));
        assert_eq!(read.scale, HanScale::Large);
        assert!(read.grid_fit);
        assert_eq!(read.han, HanStyle::Follow, "an absent key keeps its default");
    }

    /// Settings from the local builds that spelled the family `interface` still choose it.
    #[test]
    fn the_old_settings_key_is_still_read() {
        let read = UiFonts::from_json(&serde_json::json!({ "interface": "SimSun" }));
        assert_eq!(read.interface.as_deref(), Some("SimSun"));
        assert_eq!(read.to_json()["family"].as_str(), Some("SimSun"), "and is rewritten as `family`");
    }

    /// The tweaks each choice asks for, and the neutral ones the default gives back.
    #[test]
    fn tweaks_are_what_the_choices_ask_for() {
        let face = || FontData::from_static(b"not a font");
        let ui = UiFonts { scale: HanScale::Normal, grid_fit: true, ..Default::default() };
        let on = ui.tweak(face()).tweak;
        assert_eq!(on.scale, 1.06);
        assert_eq!(on.hinting, Some(true));
        assert_eq!(on.fallback_align, FallbackAlign::Baseline, "one line, one baseline (#1676)");
        assert_eq!(
            on.hinting_target,
            HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, preserve_linear_metrics: false, ..Default::default() })
        );
        let off = UiFonts::default().tweak(face()).tweak;
        assert_eq!(off.scale, 1.0, "the default draws at the size the style sheet says");
        assert_eq!(off.hinting, None, "the default follows the global hinting setting");
        assert_eq!(off.hinting_target, HintingTarget::default());
        assert_eq!(off.fallback_align, FallbackAlign::Baseline);
        for scale in HanScale::all() {
            assert_eq!(UiFonts { scale, ..Default::default() }.tweak(face()).tweak.scale, scale.factor());
        }
    }

    /// `apply` resizes the faces the build embeds for Han and leaves the app's Latin faces alone.
    #[test]
    fn apply_resizes_han_faces_only() {
        let han_names: Vec<String> = pdfcraft_fonts::ui_cjk_fonts(false).iter().map(|f| f.name()).collect();
        let ui = UiFonts { scale: HanScale::Large, grid_fit: true, ..Default::default() };
        let mut stack = crate::fonts::ui_fonts(Lang::EN).stack();
        ui.apply(&mut stack, Lang::EN);
        let defs = stack.flat_definitions();
        let han: Vec<&String> = defs.font_data.keys().filter(|name| is_han_name(name, &han_names)).collect();
        if han.is_empty() {
            eprintln!("built without craft-fonts (CRAFT_FONTS_DIR unset): no Han faces in the stack");
        }
        for name in &han {
            assert_eq!(defs.font_data[*name].tweak.scale, 1.09, "{name}: the size compensation is missing");
            assert_eq!(defs.font_data[*name].tweak.hinting, Some(true), "{name}: grid fitting is off");
        }
        assert_eq!(defs.font_data["Inter"].tweak.scale, 1.0, "Latin faces are not resized");
        assert_eq!(defs.font_data["Inter"].tweak.hinting, None);
        assert_eq!(defs.font_data["JetBrainsMono"].tweak.scale, 1.0);
        // Applied again with the same choices, the faces keep the size they already have.
        ui.apply(&mut stack, Lang::EN);
        let defs = stack.flat_definitions();
        for name in &han {
            assert_eq!(defs.font_data[*name].tweak.scale, 1.09, "{name}: applied twice grew the glyphs again");
        }
        UiFonts::default().apply(&mut stack, Lang::EN);
        let defs = stack.flat_definitions();
        for name in &han {
            assert_eq!(defs.font_data[*name].tweak.scale, 1.0, "{name}: the compensation is stuck");
            assert_eq!(defs.font_data[*name].tweak.hinting, None, "{name}: grid fitting is stuck");
        }
    }

    /// A family the person chose for the interface that writes Han itself is where the Chinese of a
    /// mixed line comes from, so it is grid-fitted but not grown: growing it would grow the Latin
    /// beside it, which is what the interface size already does.
    #[test]
    fn a_han_writing_interface_face_is_fitted_but_not_resized() {
        if !UiFonts::available() {
            return;
        }
        let wanted = ["simsun", "microsoftyahei"];
        let Some(chosen) =
            pdfcraft_render::installed_fonts::list().into_iter().find(|f| wanted.iter().any(|w| f.names.iter().any(|n| fold(n).starts_with(w))))
        else {
            eprintln!("skipping: this machine has no family here that writes Han");
            return;
        };
        let (bytes, index) = chosen.read().expect("the family this machine listed can be read");
        assert!(maps(&bytes, index, HanStyle::probe(Some(Han::Simplified))), "{} writes no Simplified Han", chosen.family);

        let ui = UiFonts { interface: Some(chosen.family.clone()), scale: HanScale::Large, grid_fit: true, ..Default::default() };
        let mut stack = crate::fonts::ui_fonts(Lang::from_code("zh").unwrap_or(Lang::EN)).stack();
        ui.apply(&mut stack, Lang::from_code("zh").unwrap_or(Lang::EN));
        let defs = stack.flat_definitions();
        let data = &defs.font_data[USER_INTERFACE];
        assert_eq!(data.tweak.scale, 1.0, "{} draws the Latin too, so the Han compensation would inflate the whole interface", chosen.family);
        assert_eq!(data.tweak.hinting, Some(true), "{} still gets the grid fitting", chosen.family);
        assert_eq!(data.tweak.fallback_align, FallbackAlign::Baseline, "{} keeps one line on one baseline", chosen.family);
        // The chosen family leads the interface's own families, code aside.
        assert_eq!(stack.chain(&FontRef::proportional()).first().map(String::as_str), Some(USER_INTERFACE));
    }

    /// The chosen Han face lands ahead of the build's own Han faces, not at the end of the chain:
    /// shared characters must come from the style the reader asked for.
    #[test]
    fn the_chosen_han_face_leads_the_build_ones() {
        if !UiFonts::available() || pdfcraft_fonts::ui_chinese_fonts().is_empty() {
            eprintln!("skipping: no installed faces, or the build embeds no Han faces");
            return;
        }
        let style = HanStyle::all().into_iter().find(|style| *style != HanStyle::Follow);
        let Some(style) = style else {
            return;
        };
        let ui = UiFonts { han: style, scale: HanScale::Normal, ..Default::default() };
        let mut stack = crate::fonts::ui_fonts(Lang::EN).stack();
        ui.apply(&mut stack, Lang::EN);
        let Some(position) = stack.chain(&FontRef::proportional()).iter().position(|n| n == USER_HAN) else {
            eprintln!("skipping: this machine has no {style:?} face with Han glyphs");
            return;
        };
        let han_names: Vec<String> = pdfcraft_fonts::ui_cjk_fonts(false).iter().map(|f| f.name()).collect();
        let first_built_in = stack.chain(&FontRef::proportional()).iter().position(|n| is_han_name(n, &han_names));
        assert!(first_built_in.is_none_or(|at| position < at), "the reader's face must come before the build's");
        let defs = stack.flat_definitions();
        assert_eq!(defs.font_data[USER_HAN].tweak.scale, HanScale::Normal.factor(), "the reader's face gets the size compensation");
    }

    /// A family that is not installed changes nothing: no phantom face leads the stacks.
    #[test]
    fn a_family_that_is_not_installed_is_not_installed() {
        let mut stack = crate::fonts::ui_fonts(Lang::EN).stack();
        let ui = UiFonts {
            interface: Some("PdfCraftNoSuchFamily9182".to_owned()),
            han: HanStyle::Serif,
            scale: HanScale::Large,
            grid_fit: true,
            document: None,
        };
        ui.apply(&mut stack, Lang::EN);
        assert!(!stack.chain(&FontRef::proportional()).contains(&USER_INTERFACE.to_owned()));
        assert!(!stack.flat_definitions().font_data.contains_key(USER_INTERFACE), "the interface's first face is still Inter");
        assert_eq!(stack.chain(&FontRef::proportional()).first().map(String::as_str), Some("Inter"));
    }

    /// Each region is probed with its own character, so a face for the wrong region is refused.
    #[test]
    fn each_region_is_probed_with_its_own_character() {
        assert_eq!(HanStyle::probe(Some(Han::Simplified)), '欢');
        assert_eq!(HanStyle::probe(Some(Han::Traditional)), '說');
        assert_eq!(HanStyle::probe(Some(Han::HongKong)), '說');
        assert_eq!(HanStyle::probe(None), '物');
    }

    /// The interface language decides the probe through its Han region.
    #[test]
    fn languages_map_to_their_han_region() {
        assert_eq!(craft_i18n::han("zh"), Some(Han::Simplified));
        assert_eq!(craft_i18n::han("zh-TW"), Some(Han::Traditional));
        assert_eq!(craft_i18n::han("en"), None);
    }

    /// `maps` and `parses` answer for the face they are given: Inter has Latin and no Han probe.
    #[test]
    fn maps_answers_for_the_face_it_is_given() {
        let inter: &[u8] = pdfcraft_fonts::INTER_REGULAR;
        assert!(maps(inter, 0, 'A'));
        assert!(!maps(inter, 0, '欢'));
        assert!(!maps(b"junk", 0, 'A'));
        assert!(parses(inter, 0));
        assert!(!parses(b"junk", 0));
    }

    /// The picker list is a machine fact: it never repeats a family, it says nothing when reading
    /// the machine's fonts is switched off, and every row it offers is a name the card accepts
    /// rather than warns about.
    #[test]
    fn the_family_list_is_sorted_unique_and_optional() {
        let list = UiFonts::installed_families();
        if !UiFonts::available() {
            assert!(list.is_empty(), "with installed faces switched off the pickers offer nothing");
            return;
        }
        let mut sorted = list.clone();
        sorted.sort_by_key(|a| a.to_lowercase());
        assert_eq!(list, sorted);
        assert_eq!(list.iter().collect::<std::collections::HashSet<_>>().len(), list.len(), "no family twice");
        for name in &list {
            assert!(!name.trim().is_empty(), "an empty name is never a family");
            assert!(UiFonts::is_installed(name), "picked {name:?} would be refused as not installed");
        }
        // A Chinese family is offered in the words its own name table carries, so a person who
        // knows it as 宋体 finds it, and the same face as the Latin-spelled SimSun.
        #[cfg(windows)]
        {
            let real = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts").join("simsun.ttc")).is_some_and(|p| p.is_file());
            if real {
                for asked in ["宋体", "SimSun"] {
                    assert!(list.iter().any(|n| n == asked), "{asked} is installed here but not offered: {} rows", list.len());
                }
            }
        }
    }
}
