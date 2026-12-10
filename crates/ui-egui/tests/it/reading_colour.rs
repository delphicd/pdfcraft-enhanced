//! The custom eye comfort colour: the dialog the full-screen menu opens, the colour bar the reader
//! saves into, and the control-channel path that reaches both without a GUI.

use crate::control::{ControlClient, Reply};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_render::ReadingColors;
use pdfcraft_ui_egui::PdfCraftApp;
use serde_json::{Value, json};

/// The dialog's accessible title, as the host names it.
const DIALOG: &str = "Custom eye comfort colour";

fn pdf(pages: usize) -> Vec<u8> {
    crate::support::fixtures::pdf_pages(pages)
}

fn harness_control(pages: usize) -> (Harness<'static, PdfCraftApp>, ControlClient) {
    let slot = std::sync::Arc::<std::sync::Mutex<Option<ControlClient>>>::default();
    let s = slot.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let (tx, rx) = std::sync::mpsc::channel();
        *s.lock().unwrap() = Some(tx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.attach_control(craft::automation::ControlChannel::new(rx), None);
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(pages)).unwrap();
            app
        }
    });
    h.run_steps(4);
    (h, slot.lock().unwrap().take().unwrap())
}

fn ok(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, method: &str, params: Value) -> Value {
    crate::control::ok(h, c, method, params)
}

fn call(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, method: &str, params: Value) -> Reply {
    crate::control::call(h, c, method, params)
}

fn rgb(hex: &str) -> [u8; 3] {
    pdfcraft_render::parse_rgb_hex("colour", hex).unwrap()
}

fn dialog_shown(h: &Harness<'static, PdfCraftApp>) -> bool {
    h.query_by_role_and_label(Role::Dialog, DIALOG).is_some()
}

/// The mark a menu row shows, read from the row's own accessibility state: which choice is in use is
/// something a screen reader can answer, not only something the menu paints.
fn mark(h: &Harness<'static, PdfCraftApp>, label: &str) -> egui::accesskit::Toggled {
    h.get_by_label(label).accesskit_node().toggled().expect("a marked menu row reports its state")
}

#[test]
fn opening_the_dialog_changes_nothing_and_a_recommended_page_colour_applies() {
    let (mut h, c) = harness_control(1);
    ok(&mut h, &c, "ui.command", json!({"id": "view.custom_reading_color"}));
    h.run_steps(3);
    assert!(dialog_shown(&h), "the command opens the dialog");
    assert_eq!(h.state().reading_colors, ReadingColors::default(), "opening it is not an edit");

    // The picker and the bars are all reachable by name.
    for label in [
        "Page background",
        "Hex",
        "Choose the text colour so it stays readable",
        "Recommended page colours",
        "My page colours",
        "Save this colour",
        "Done",
    ] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is missing from the dialog");
    }
    // Nothing is saved yet, so there is nothing to take out.
    assert!(h.get_by_label("Remove this colour").accesskit_node().is_disabled());

    h.get_by_label("Pale blue: #d7e3ef").click();
    h.run_steps(3);
    let colors = h.state().reading_colors;
    assert_eq!(colors.mode_name(), "custom", "a colour the reader picked is not a preset");
    assert_eq!(colors.background_hex().as_deref(), Some("#d7e3ef"));
    let params = colors.params.expect("the page colour is set");
    assert!(pdfcraft_render::contrast_ratio(params.text, params.background) >= 4.5, "the ink on a recommended page still reads");
    // A live preview: the document follows the same setting the dialog drives.
    let id = h.state().views[0].id;
    assert_eq!(h.state().session.reading_colors(id), Some(colors));

    h.get_by_label("Done").click();
    h.run_steps(3);
    assert!(!dialog_shown(&h), "Done leaves the dialog but keeps the colour");
    assert_eq!(h.state().reading_colors, colors);
}

#[test]
fn the_reader_saves_a_colour_into_the_bar_and_it_survives_a_restart() {
    let (mut h, c) = harness_control(1);
    ok(&mut h, &c, "ui.set", json!({"key": "reading-color", "value": "#d7e3ef"}));
    assert!(h.state().reading_swatches.is_empty(), "the bar starts empty");
    // Saving is offered only for a colour that isn't in the bar yet.
    assert!(h.state_mut().save_reading_swatch(), "a page colour in use can be saved");
    assert_eq!(h.state().reading_swatches, vec![rgb("#d7e3ef")]);
    assert!(!h.state_mut().save_reading_swatch(), "saving the same colour twice adds nothing");

    // Through the dialog too: the button is disabled once the colour is in the bar.
    ok(&mut h, &c, "ui.set", json!({"key": "dialog", "value": "reading-colour"}));
    h.run_steps(3);
    assert!(h.query_by_label("My page colours").is_some());
    assert!(h.query_by_label("#d7e3ef").is_some(), "the saved colour shows in the bar");
    assert!(!h.get_by_label("Remove this colour").accesskit_node().is_disabled(), "the colour in use can come back out");
    h.get_by_label("Remove this colour").click();
    h.run_steps(2);
    assert!(h.state().reading_swatches.is_empty(), "remove takes it out");
    h.get_by_label("Save this colour").click();
    h.run_steps(2);
    assert_eq!(h.state().reading_swatches, vec![rgb("#d7e3ef")], "and saving puts it back");

    // The bar is a setting: written with the rest, read back, and untrusted entries refused.
    let mut restored = crate::control::new_app();
    restored.apply_settings(&h.state().settings_snapshot());
    assert_eq!(restored.reading_swatches, vec![rgb("#d7e3ef")], "the bar survives a restart");
    let restore = |app: &mut PdfCraftApp, json: &str| app.apply_settings(&pdfcraft_ui_egui::settings::import_json(json).0);
    let mut other = crate::control::new_app();
    // An imported setting is the list itself, as every JSON setting of the card is written.
    restore(&mut other, r##"{"reading_swatches": ["#zzzzzz", 42, "#c7edcc", "#c7edcc"]}"##);
    assert_eq!(other.reading_swatches, vec![rgb("#c7edcc")], "only real colours, once each");
    let mut junk = crate::control::new_app();
    restore(&mut junk, r#"{"reading_swatches": "not a list"}"#);
    assert!(junk.reading_swatches.is_empty());
}

#[test]
fn the_bar_fits_and_keeps_what_the_reader_saved_first() {
    let mut app = crate::control::new_app();
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    // More colours than the bar holds: it takes what it can, from the front, and says nothing false.
    let many: Vec<String> = (0..30).map(|i| format!("#{:02x}{:02x}40", i, i)).collect();
    app.set_reading_swatches(&many.join(",")).unwrap();
    assert!(!app.reading_swatches.is_empty() && app.reading_swatches.len() < many.len(), "the bar has a limit");
    assert_eq!(app.reading_swatches[0], rgb(&many[0]), "the newest choice is kept");
    assert!(app.reading_swatches.windows(2).all(|w| w[0] != w[1]), "no colour is listed twice");
    // A value that isn't a colour is refused whole, with the bar left as it was.
    let before = app.reading_swatches.clone();
    assert!(app.set_reading_swatches("#c7edcc, green").is_err());
    assert_eq!(app.reading_swatches, before, "a bad list leaves the bar alone");
}

#[test]
fn the_control_channel_sets_reads_and_refuses_reading_colours() {
    let (mut h, c) = harness_control(1);
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_colors"], "off");

    ok(&mut h, &c, "ui.set", json!({"key": "reading-color", "value": "#d7e3ef"}));
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["reading_colors"], "custom");
    assert_eq!(state["reading_color"], "#d7e3ef");
    let ink = state["reading_color_text"].as_str().expect("an ink colour");
    assert!(pdfcraft_render::contrast_ratio(rgb(ink), rgb("#d7e3ef")) >= 4.5, "{ink} on #d7e3ef is hard to read");
    assert_eq!(state["dialog"], Value::Null, "setting a colour doesn't open a window");

    // The ink can be chosen on its own, and the page it sits on is kept.
    ok(&mut h, &c, "ui.set", json!({"key": "reading-color-text", "value": "#123456"}));
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["reading_color"], "#d7e3ef");
    assert_eq!(state["reading_color_text"], "#123456");

    ok(&mut h, &c, "ui.set", json!({"key": "reading-swatches", "value": "#d7e3ef,#c7edcc"}));
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["reading_swatches"], json!(["#d7e3ef", "#c7edcc"]));

    for bad in ["", "#12", "#gggggg", "green"] {
        assert!(call(&mut h, &c, "ui.set", json!({"key": "reading-color", "value": bad})).is_err(), "{bad:?}");
        assert_eq!(h.state().reading_colors.background_hex().as_deref(), Some("#d7e3ef"), "{bad:?} left the colour alone");
    }
    assert!(call(&mut h, &c, "ui.set", json!({"key": "reading-swatches", "value": "#c7edcc,not-a-colour"})).is_err());
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_swatches"], json!(["#d7e3ef", "#c7edcc"]));

    // Off again through the same channel, and none of it is an edit to the file.
    ok(&mut h, &c, "ui.set", json!({"key": "reading-color", "value": "off"}));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_colors"], "off");
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["dirty"], false);
}

/// A document shown full screen, with the page menu opened by Shift+right-click.
fn presenting_harness() -> Harness<'static, PdfCraftApp> {
    presenting_harness_in("en")
}

/// The same, in the interface language `code`.
fn presenting_harness_in(code: &str) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", code).unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(3)).expect("opens");
            // Full screen is the app's screen mode here: every frame the app hands the mode to each
            // view, so a view put into presentation on its own is left again at once.
            app.set_full_screen(true);
            app.views[0].go_to_page(2);
            app
        }
    });
    h.run_steps(4);
    assert!(h.state().views[0].presenting());
    h.input_mut().focused = true;
    h.run_steps(1);
    h
}

/// Shift+right-click the page the reader is on, and wait for the menu to be laid out. The bare
/// right-click stays full screen's turn-back, so the menu needs the modifier (`canvas.rs`); the
/// modifier is held before the press, as a platform reports it, since the canvas reads the press'
/// modifiers from the input state.
fn open_page_menu(h: &mut Harness<'static, PdfCraftApp>) {
    h.input_mut().focused = true;
    // The page can be enlarged past the window while full screen frames an area, so the click goes
    // where the reader sees it: the middle of the part of the page the window shows.
    let page = h.state().views[0].page_screen_rect(h.state().views[0].current()).expect("page on screen");
    let at = page.intersect(h.ctx.input(|i| i.viewport_rect())).center();
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::SHIFT });
    }
    h.run_steps(1);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
}

#[test]
fn the_full_screen_menu_offers_the_custom_colour_and_opens_the_dialog() {
    let mut h = presenting_harness();
    open_page_menu(&mut h);
    assert_eq!(mark(&h, "Custom eye comfort colour…"), egui::accesskit::Toggled::False, "no custom colour is in use yet");
    h.get_by_label("Custom eye comfort colour…").click();
    h.run_steps(3);
    assert!(dialog_shown(&h), "the menu item opens the dialog");
    assert_eq!(h.state().reading_colors, ReadingColors::default(), "and applying is still the reader's choice");

    h.get_by_label("Sepia: #e6d8c0").click();
    h.run_steps(2);
    h.get_by_label("Done").click();
    h.run_steps(2);
    let id = h.state().views[0].id;
    assert_eq!(h.state().session.reading_colors(id).and_then(|c| c.background_hex()).as_deref(), Some("#e6d8c0"));
    open_page_menu(&mut h);
    assert_eq!(mark(&h, "Custom eye comfort colour…"), egui::accesskit::Toggled::True, "the menu reads back what is in use");
    assert_eq!(mark(&h, "Eye comfort colours"), egui::accesskit::Toggled::False, "a custom colour is not the preset");
}

/// A command-bound row shows its label in the interface language. The command registry stores
/// English (`engine::commands::CommandSpec::label`) and a widget bound to a command paints that
/// verbatim, so a menu of bound rows would otherwise stay English in a translated interface — the
/// rows beside it in the same menu come from `tl!` and do translate (app-agents.md rules 16, 21).
#[test]
fn the_full_screen_menu_rows_follow_the_interface_language() {
    if !pdfcraft_ui_egui::i18n::catalogs_embedded() {
        eprintln!("skipped: built without craft-i18n (set CRAFT_I18N_DIR to a craft-i18n checkout); the interface is English only");
        return;
    }
    let lang = pdfcraft_ui_egui::i18n::Lang::from_code("zh-hans").expect("zh-hans is registered");
    let mut h = presenting_harness_in("zh-hans");
    open_page_menu(&mut h);
    // Reading a row's state is the part a screen reader announces, so it matters that the translated
    // row is the same command-bound row, not a look-alike label.
    for id in ["view.eye_comfort", "view.custom_reading_color", "view.canvas_background_follow"] {
        let english = pdfcraft_engine::commands::command(id).expect("a registered command").label;
        let shown = pdfcraft_ui_egui::i18n::tr(lang, english);
        assert_ne!(shown, english, "{id}: zh-hans has no row for {english:?}, so the menu cannot be checked here");
        let row = h.get_by_label(shown);
        assert_eq!(row.accesskit_node().role(), Role::MenuItemCheckBox, "{id}: the translated row is the command's own");
        assert!(
            h.query_all_by(|n| n.label().is_some_and(|label| label == english)).next().is_none(),
            "{id}: the English registry text is still on screen",
        );
    }
    // The translated row still runs its command: the dialog opens, under its own translated title.
    h.get_by_label(pdfcraft_ui_egui::i18n::tr(lang, "Custom eye comfort colour…")).click();
    h.run_steps(3);
    let title = pdfcraft_ui_egui::i18n::tr(lang, DIALOG);
    assert!(h.query_by_role_and_label(Role::Dialog, title).is_some(), "the translated row opens the dialog (title {title:?})");
}

/// A picture written where a test can hand its path to the file picker.
fn paper_file(name: &str, side: u32) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("pdfcraft-{name}-{}.png", std::process::id()));
    let img =
        craft_image_codecs::Image::from_u8(side, side, craft_image_codecs::ChannelLayout::Rgb, vec![200u8; (side as usize) * (side as usize) * 3])
            .unwrap();
    std::fs::write(&path, craft_image_codecs::encode(&img, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()).unwrap())
        .unwrap();
    path
}

/// An app with a control channel and a file picker that answers with `path` once.
fn harness_picking_control(pages: usize, path: &std::path::Path) -> (Harness<'static, PdfCraftApp>, ControlClient) {
    let slot = std::sync::Arc::<std::sync::Mutex<Option<ControlClient>>>::default();
    let s = slot.clone();
    let path = path.to_path_buf();
    let files = std::sync::Arc::new(craft::host::ScriptedFiles::answering([craft::host::Picked::Paths(vec![path])]));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let (tx, rx) = std::sync::mpsc::channel();
        *s.lock().unwrap() = Some(tx);
        {
            let mut app = crate::control::app_with_files(files.clone());
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.attach_control(craft::automation::ControlChannel::new(rx), None);
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(pages)).unwrap();
            app
        }
    });
    h.run_steps(4);
    (h, slot.lock().unwrap().take().unwrap())
}

/// The page's own paper, chosen in the dialog: the picked file lands on the live document, the dialog
/// reads it back, the repeat and take-off rows work, and the choice survives a restart.
#[test]
fn the_dialog_lays_a_picture_under_the_page() {
    let path = paper_file("reading-paper", 20);
    let (mut h, c) = harness_picking_control(1, &path);
    let id = h.state().views[0].id;
    assert!(h.state().reading_paper_image.is_none(), "a page starts on its solid colour");

    ok(&mut h, &c, "ui.command", json!({"id": "view.custom_reading_color"}));
    h.run_steps(3);
    assert!(dialog_shown(&h), "the command opens the dialog");
    for label in ["Picture under the page", "Choose a picture…", "Take the picture off", "Repeat the picture instead of stretching it"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is missing from the dialog");
    }
    // With no picture there is nothing to repeat and nothing to take off, so neither row pretends.
    assert!(h.get_by_label("Take the picture off").accesskit_node().is_disabled());
    assert!(h.get_by_label("Repeat the picture instead of stretching it").accesskit_node().is_disabled());

    h.get_by_label("Choose a picture…").click();
    h.run_steps(4);
    assert_eq!(h.state().reading_paper.as_deref(), Some(path.as_path()), "the picked file becomes the page's paper");
    let shape = h.state().session.reading_image(id).map(|img| (img.width, img.height, img.tile));
    assert_eq!(shape, Some((20, 20, false)), "the open document wears the same picture the app chose");
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_image_colour"], "#c8c8c8", "the paper the ink is judged against");
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["dirty"], false, "a page paper is a display choice");

    // The dialog mirrors what took effect, and its rows wake up.
    assert!(h.query_by_label(&path.display().to_string()).is_some(), "the dialog names the picture in use");
    assert!(!h.get_by_label("Take the picture off").accesskit_node().is_disabled());
    h.get_by_label("Repeat the picture instead of stretching it").click();
    h.run_steps(3);
    assert_eq!(h.state().session.reading_image(id).map(|img| img.tile), Some(true), "the repeat row is the reader's");

    // A restart: the same file, the same way of laying it.
    let mut restored = crate::control::new_app();
    restored.apply_settings(&h.state().settings_snapshot());
    assert_eq!(restored.reading_paper.as_deref(), Some(path.as_path()));
    assert!(restored.reading_paper_tile && restored.reading_paper_image.is_some(), "the paper survives a restart");

    h.get_by_label("Take the picture off").click();
    h.run_steps(3);
    assert!(h.state().reading_paper.is_none() && h.state().session.reading_image(id).is_none(), "the page goes back to its colour");
    std::fs::remove_file(&path).ok();
}

/// The same paper headless: `ui.set` reaches it, a value that can't work is refused with the setting
/// left alone, and the state reads back what the page wears.
#[test]
fn the_control_channel_sets_reads_and_refuses_a_page_picture() {
    let path = paper_file("reading-paper-channel", 8);
    let (mut h, c) = harness_control(1);
    let id = h.state().views[0].id;
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_image"], Value::Null, "no picture starts under the page");
    // Repeating needs a picture to repeat.
    assert!(call(&mut h, &c, "ui.set", json!({"key": "reading-bg-tile", "value": "true"})).is_err(), "tile with nothing to tile");

    for bad in ["", "D:/no/such/paper-here.png", "D:/winapp"] {
        let e = call(&mut h, &c, "ui.set", json!({"key": "reading-bg-image", "value": bad}));
        assert!(e.is_err(), "{bad:?} must be refused: {e:?}");
        assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_image"], Value::Null, "{bad:?} left the page alone");
        assert!(h.state().session.reading_image(id).is_none());
    }

    let p = path.display().to_string();
    ok(&mut h, &c, "ui.set", json!({"key": "reading-bg-image", "value": &p}));
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["reading_bg_image"], p);
    assert_eq!(state["reading_bg_tile"], false);
    assert_eq!(state["reading_bg_image_colour"], "#c8c8c8");
    assert_eq!(h.state().session.reading_image(id).map(|img| (img.width, img.height)), Some((8, 8)), "the open document follows");
    // A picture that isn't one reads as refused, not as a plain page.
    let not_a_picture = std::env::temp_dir().join(format!("pdfcraft-reading-paper-junk-{}.txt", std::process::id()));
    std::fs::write(&not_a_picture, b"just words, no pixels").unwrap();
    assert!(call(&mut h, &c, "ui.set", json!({"key": "reading-bg-image", "value": not_a_picture.display().to_string()})).is_err());
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_image"], p, "a file that isn't a picture leaves the one in use");
    std::fs::remove_file(&not_a_picture).ok();

    ok(&mut h, &c, "ui.set", json!({"key": "reading-bg-tile", "value": "true"}));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_tile"], true);
    assert_eq!(h.state().session.reading_image(id).map(|img| img.tile), Some(true));
    assert!(call(&mut h, &c, "ui.set", json!({"key": "reading-bg-tile", "value": "yes"})).is_err());

    ok(&mut h, &c, "ui.set", json!({"key": "reading-bg-image", "value": "none"}));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["reading_bg_image"], Value::Null);
    assert!(h.state().session.reading_image(id).is_none(), "taking it off reaches the document too");
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["dirty"], false);
    std::fs::remove_file(&path).ok();
}
