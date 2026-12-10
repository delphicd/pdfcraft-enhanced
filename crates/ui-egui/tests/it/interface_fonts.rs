//! Preferences ▸ Interface fonts. The choices are applied the moment they are made (`app::logic`
//! reinstalls the faces), every one of them is reachable headlessly, and they survive a restart.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;
use pdfcraft_ui_egui::ui_fonts::{HanScale, HanStyle, UiFonts};

/// Brings the row named `label` into the card's view. Several nodes answer to a row's name (its label and
/// the control drawn over it), so the last one is the one to scroll to; a row the card scrolled out of
/// sight has no node to act on.
fn show_row(h: &mut Harness<'static, PdfCraftApp>, label: &str) {
    h.get_all_by(|n| !n.is_hidden() && n.label().as_deref() == Some(label))
        .last()
        .unwrap_or_else(|| panic!("the {label:?} row is on the card"))
        .scroll_to_me();
    h.run_steps(3);
}

/// Picks one of a choice row, whether the framework laid its short list out as segments or left it a
/// drop-down. A row drawn as the type-and-pick box needs its own field clicked (its label answers to
/// several nodes), and its list rows carry the option's text as their label or their value.
fn choose(h: &mut Harness<'static, PdfCraftApp>, row: &str, option: &str) {
    if h.query_by_role_and_label(Role::RadioGroup, row).is_some() {
        h.get_by_role_and_label(Role::RadioGroup, row).scroll_to_me();
        h.run_steps(3);
        h.get_by_role_and_label(Role::RadioGroup, row).get_by_label(option).click();
    } else if h.query_by_role_and_label(Role::ComboBox, row).is_some() {
        show_row(h, row);
        h.get_by_role_and_label(Role::ComboBox, row).click();
        h.run_steps(4);
        h.get_all_by(|n| !n.is_hidden() && (n.label().as_deref() == Some(option) || n.value().as_deref() == Some(option)))
            .last()
            .unwrap_or_else(|| panic!("the {option:?} option is open"))
            .click();
    } else {
        show_row(h, row);
        h.get_all_by_label(row).last().unwrap_or_else(|| panic!("the {row:?} row is on the card")).click();
        h.run_steps(2);
        h.get_all_by_label(option).last().unwrap_or_else(|| panic!("the {option:?} option is open")).click();
    }
    h.run_steps(4);
}

/// Types `text` into the type-and-pick field named `label`, replacing what is there, and leaves the
/// field without a key that the dialog would answer: the framework's combo box writes its text
/// through as it is typed, while Enter picks the highlighted option and closes the card.
fn type_into(h: &mut Harness<'static, PdfCraftApp>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::ComboBox, label).scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::ComboBox, label).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::ComboBox, label).type_text(text);
    h.run_steps(4);
    // The box writes its text through as it is typed, so nothing commits it: Enter would pick the
    // highlighted option and Escape would answer the dialog, and either takes the card away.
    h.get_by_role_and_label(Role::ComboBox, label).scroll_to_me();
    h.run_steps(2);
}

/// Whether the card states `text` somewhere: the note under a row is its own node, and a row the
/// card scrolled out of sight keeps its node, so the reading is the card's words, not only what is
/// painted this frame.
fn says(h: &Harness<'static, PdfCraftApp>, text: &str) -> bool {
    h.query_all_by(|n| n.label().is_some_and(|l| l.contains(text)) || n.value().is_some_and(|v| v.contains(text))).next().is_some()
}

/// The Preferences dialog shows one page at a time: click `page` in the dialog's own list, which is
/// the first node the dialog names so (the window's title and the open page's heading answer to it too).
fn preferences_page(h: &mut Harness<'static, PdfCraftApp>, page: &str) {
    h.get_by_role(Role::Dialog).query_all_by_label(page).next().expect("the page's entry").click();
    h.run_steps(3);
}

fn harness_at(width: f32) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().allow_missing_glyphs().with_size(egui::vec2(width, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.set_option(&egui::Context::default(), "dialog", "preferences").unwrap();
            app
        }
    });
    h.run_steps(6);
    preferences_page(&mut h, "Interface fonts");
    h
}

fn harness() -> Harness<'static, PdfCraftApp> {
    harness_at(1200.0)
}

/// The control channel reaches every choice, nonsense is refused, "auto" is the way back, and the
/// whole set comes out of the settings file unchanged.
#[test]
fn every_font_choice_is_reachable_headlessly_and_survives_a_restart() {
    let ctx = egui::Context::default();
    let mut app = crate::control::new_app();
    app.set_option(&ctx, "han-style", "serif").unwrap();
    app.set_option(&ctx, "han-scale", "large").unwrap();
    app.set_option(&ctx, "han-grid-fit", "true").unwrap();
    app.set_option(&ctx, "interface-font", "Noto Sans CJK SC").unwrap();
    app.set_option(&ctx, "document-font", "SimSun").unwrap();
    assert_eq!(app.ui_fonts.han, HanStyle::Serif);
    assert_eq!(app.ui_fonts.scale, HanScale::Large);
    assert!(app.ui_fonts.grid_fit);
    assert_eq!(app.ui_fonts.interface.as_deref(), Some("Noto Sans CJK SC"));
    assert_eq!(app.ui_fonts.document.as_deref(), Some("SimSun"));

    for (key, value) in [("han-style", "comic"), ("han-scale", "12"), ("han-grid-fit", "maybe")] {
        assert!(app.set_option(&ctx, key, value).is_err(), "{key}={value} is not a choice");
    }
    app.set_option(&ctx, "han-style", "serif").unwrap();

    let mut back = crate::control::new_app();
    back.apply_settings(&app.settings_snapshot());
    assert_eq!(back.ui_fonts, app.ui_fonts, "the font settings survive a restart");

    // "auto" is how each picker gets back to the build's own faces.
    back.set_option(&ctx, "interface-font", "auto").unwrap();
    back.set_option(&ctx, "document-font", "auto").unwrap();
    assert_eq!(back.ui_fonts.interface, None);
    assert_eq!(back.ui_fonts.document, None);
    // A settings file is as untrusted as the channel: a half-written list keeps the build's faces.
    let mut junk = crate::control::new_app();
    junk.apply_settings(&pdfcraft_ui_egui::settings::import_json(r#"{"ui_fonts": {"interface": 42, "han": "comic"}}"#).0);
    assert_eq!(junk.ui_fonts, UiFonts::default(), "a malformed font list falls back whole");
}

/// The card shows its controls, and clicking a pill changes the setting the next frames are drawn
/// with.
#[test]
fn the_card_applies_a_style_a_size_and_the_grid_fit_as_they_are_clicked() {
    let mut h = harness();
    assert!(h.query_all_by_label("Interface fonts").next().is_some(), "the Interface fonts card is in the dialog");

    choose(&mut h, "Han faces", "Serif (宋体)");
    assert_eq!(h.state().ui_fonts.han, HanStyle::Serif);

    choose(&mut h, "Han size", "+9%");
    assert_eq!(h.state().ui_fonts.scale, HanScale::Large);

    h.get_by_role_and_label(Role::CheckBox, "Fit Han strokes to the pixel grid").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Fit Han strokes to the pixel grid").click();
    h.run_steps(4);
    assert!(h.state().ui_fonts.grid_fit, "the grid-fit pill toggles");

    let mut back = crate::control::new_app();
    back.apply_settings(&h.state().settings_snapshot());
    assert_eq!(back.ui_fonts, h.state().ui_fonts, "what was clicked is what is kept");
}

/// The name box is a type-and-pick field: the card takes the text as it is typed, and a name this machine
/// does not have is kept (the user may install it later) with the card saying so.
#[test]
fn a_typed_font_name_is_taken_and_an_unknown_one_is_reported() {
    let mut h = harness();
    // A machine's own font list is not ours to choose: without installed faces there is nothing to
    // type over. The card only offers names the interface can draw, so the test names one too.
    let name = UiFonts::installed_families().into_iter().find(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic() || c == ' '));
    let Some(name) = name.filter(|name| pdfcraft_ui_egui::ui_fonts::is_drawable(&h.ctx, name)) else {
        eprintln!("skipping: this machine offers no installed family the interface can spell (web build, or installed faces switched off)");
        return;
    };
    show_row(&mut h, "Interface font");

    type_into(&mut h, "Interface font", &name);
    assert_eq!(h.state().ui_fonts.interface.as_deref(), Some(name.as_str()), "the typed name reaches the interface: {name}");

    // Type over what is there, the way a person replacing a name does.
    type_into(&mut h, "Interface font", "PdfCraft No Such Family");
    assert_eq!(h.state().ui_fonts.interface.as_deref(), Some("PdfCraft No Such Family"));
    assert!(says(&h, "not one of this machine's installed families"), "and the card says it is not installed here");
}

/// A name chosen away from the card — the control channel, or the settings file of the next run —
/// is what the box spells when it is next drawn; a name still being typed is left alone.
#[test]
fn the_font_box_shows_a_name_set_away_from_it() {
    let mut h = harness();
    show_row(&mut h, "Interface font");

    type_into(&mut h, "Interface font", "Inter");
    assert_eq!(h.state().ui_fonts.interface.as_deref(), Some("Inter"));
    assert_eq!(h.get_by_role_and_label(Role::ComboBox, "Interface font").value().as_deref(), Some("Inter"), "the box spells what it just took");

    // The same choice made from outside the dialog, the way the control channel and a restored
    // settings file make it.
    h.set_option("interface-font", "Noto Sans CJK SC").unwrap();
    h.run_steps(4);
    assert_eq!(h.state().ui_fonts.interface.as_deref(), Some("Noto Sans CJK SC"));
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "Interface font").value().as_deref(),
        Some("Noto Sans CJK SC"),
        "an out-of-band name reaches the box instead of leaving the last one on screen"
    );

    // The height box beside it follows the same rule: it spells the size drawn now.
    use pdfcraft_ui_egui::ui_scale;
    h.set_option("ui-scale", "150%").unwrap();
    h.run_steps(4);
    let system = craft::ui::runtime::env::system_text_scale(&h.ctx).unwrap_or(1.0);
    let native = h.ctx.native_pixels_per_point().unwrap_or(1.0);
    let want = format!("{} px", ui_scale::format_px(ui_scale::body_px(h.state().ui_scale, system, native)));
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "Font size").value().as_deref(),
        Some(want.as_str()),
        "and so does a size set away from the card"
    );
}

/// The height box beside the interface font is the same choice the percent box in General makes,
/// spelled in pixels: a typed height is drawn at that many screen pixels, a height the interface
/// cannot be drawn at changes nothing and the card says what works, and `auto` follows the system.
#[test]
fn the_pixel_box_sets_the_interface_height() {
    use pdfcraft_ui_egui::ui_scale;
    let mut h = harness();
    show_row(&mut h, "Font size");
    assert!(h.query_all_by_label("Font size").next().is_some(), "the height box sits beside the font name box");

    // 100 % is one screen pixel per point, and the box is showing that base height.
    h.set_option("ui-scale", "100%").unwrap();
    h.run_steps(4);
    assert!((h.ctx.pixels_per_point() - 1.0).abs() < 0.01, "100 % draws one screen pixel per point");

    // The size typed, then the very preset the box offers: the field's text filters its list, so the
    // row appears once the number is in the box.
    type_into(&mut h, "Font size", "15");
    let want = ui_scale::px_to_factor(15.0).unwrap();
    assert_eq!(h.state().ui_scale, Some(want), "a bare number in a box labelled px means 15 pixels");
    assert!((h.ctx.pixels_per_point() - want).abs() < 0.01, "and the interface is drawn at that height");

    choose(&mut h, "Font size", "15 px");
    assert_eq!(h.state().ui_scale, Some(want), "the drop-down and the keyboard make the same choice");

    // A height outside the range is refused with the previous size kept.
    type_into(&mut h, "Font size", "900");
    assert_eq!(h.state().ui_scale, Some(want), "900 px is not a height the interface can be drawn at");
    assert!(says(&h, "is not a size in pixels"), "and the card says what works");

    // `auto`, or nothing at all, is the way back to following the system's text size.
    type_into(&mut h, "Font size", "auto");
    assert_eq!(h.state().ui_scale, None, "auto follows the system");

    // One number, two boxes: the percent box sets the same size, and the box shows it converted.
    h.set_option("ui-scale", "150%").unwrap();
    h.run_steps(3);
    assert_eq!(h.state().ui_scale, Some(1.5));
    let system = craft::ui::runtime::env::system_text_scale(&h.ctx).unwrap_or(1.0);
    let shown = ui_scale::format_px(ui_scale::body_px(h.state().ui_scale, system, 1.0));
    assert_eq!(shown, "19.5", "150 % is a body line of {shown} px");

    let mut back = crate::control::new_app();
    back.apply_settings(&h.state().settings_snapshot());
    assert_eq!(back.ui_scale, Some(1.5), "the height survives a restart");
    let ctx = egui::Context::default();
    assert!(back.set_option(&ctx, "ui-scale", "15px").is_ok());
    assert_eq!(back.ui_scale, Some(want), "the control channel takes pixels as well as percentages");
    assert!(back.set_option(&ctx, "ui-scale", "900px").is_err(), "and refuses a height it cannot draw");
}

/// Crowding: the two boxes share the row without touching, and at the narrowest window the row
/// still ends inside it instead of running off the right edge (#1676's first complaint).
#[test]
fn the_font_and_size_boxes_share_the_row_without_crowding() {
    let mut h = harness_at(680.0);
    show_row(&mut h, "Interface font");
    let font = h.get_by_role_and_label(Role::ComboBox, "Interface font").rect();
    let size = h.get_by_role_and_label(Role::ComboBox, "Font size").rect();
    assert!(font.max.x < size.min.x, "the height box sits to the right of the name box: {font:?} then {size:?}");
    assert!((font.center().y - size.center().y).abs() < 8.0, "and both are on the same row: {font:?} {size:?}");
    let dialog = h.get_by_role_and_label(Role::Button, "OK").rect();
    assert!(size.max.x <= dialog.max.x + 1.0, "in a narrow window the row ends inside it: {size:?} against OK at {:?}", dialog.max.x);
}
