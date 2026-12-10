//! The reading background: the eye-comfort page colours, the area behind the pages (theme,
//! colour or picture), and the full-screen menu that reaches both without a mouse hunt.

use std::path::PathBuf;

use crate::control::{ControlClient, call, ok};
use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_render::ReadingColors;
use pdfcraft_ui_egui::PdfCraftApp;
use pdfcraft_ui_egui::reading_background::CanvasBackground;
use serde_json::json;

fn pdf(pages: usize) -> Vec<u8> {
    crate::support::fixtures::pdf_pages(pages)
}

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(1)).expect("opens");
            app
        }
    });
    h.run_steps(4);
    h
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

/// An app whose picker answers with `path` for the background picture it is asked to choose.
fn harness_picking(pages: usize, path: PathBuf) -> Harness<'static, PdfCraftApp> {
    let files = std::sync::Arc::new(craft::host::ScriptedFiles::answering([craft::host::Picked::Paths(vec![path])]));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::app_with_files(files);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(pages)).expect("opens");
            app
        }
    });
    h.run_steps(4);
    h
}

/// The shapes one page's canvas drew, on a context of its own. The render frame is left undone so
/// no texture can race an assertion, the same way the reading-colours test reads the canvas.
fn canvas_shapes(app: &mut PdfCraftApp, page: usize) -> Vec<egui::Shape> {
    let ctx = egui::Context::default();
    crate::support::install_runtime(&ctx);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 600.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| pdfcraft_ui_egui::canvas::document_area(app, page, ui));
    // Nothing here feeds a GPU, so the texture work is simply not carried over.
    output.textures_delta.clear();
    output.shapes.iter().map(|c| c.shape.clone()).collect()
}

/// The pass's shapes in paint order, a canvas's nested groups walked in place: an earlier entry lies
/// behind a later one, which is what the reader sees of a page and the area it sits on.
fn painted(shapes: &[egui::Shape]) -> Vec<egui::Shape> {
    fn walk(shapes: &[egui::Shape], out: &mut Vec<egui::Shape>) {
        for shape in shapes {
            match shape {
                egui::Shape::Vec(children) => walk(children, out),
                other => out.push(other.clone()),
            }
        }
    }
    let mut out = Vec::new();
    walk(shapes, &mut out);
    out
}

/// Filled rectangles in paint order: the earlier one is behind the later one.
fn fills(drew: &[egui::Shape]) -> Vec<(usize, egui::Rect, egui::Color32)> {
    drew.iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            egui::Shape::Rect(r) if r.stroke.width == 0.0 => Some((i, r.rect, r.fill)),
            _ => None,
        })
        .collect()
}

/// Where a colour paints: a plain fill and the canvas's feathered surround polygons alike.
fn colour_paint(drew: &[egui::Shape], color: egui::Color32) -> Vec<(usize, egui::Rect)> {
    drew.iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            egui::Shape::Rect(r) if r.stroke.width == 0.0 && r.fill == color => Some((i, r.rect)),
            egui::Shape::Mesh(m) if m.vertices.iter().any(|v| v.color == color) => Some((i, m.calc_bounds())),
            _ => None,
        })
        .collect()
}

/// The paper quads of a background picture: a mesh carrying a picture texture, not the font one.
fn picture_paint(drew: &[egui::Shape]) -> Vec<(usize, egui::Rect)> {
    drew.iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::Managed(0) => Some((i, m.calc_bounds())),
            _ => None,
        })
        .collect()
}

/// Where the page's own paper paints, so a background can be placed against it in paint order.
fn paper(drew: &[egui::Shape], page: egui::Rect) -> (usize, egui::Rect, egui::Color32) {
    fills(drew).into_iter().find(|(_, rect, fill)| rect.contains(page.center()) && *fill == egui::Color32::WHITE).expect("the page paints its paper")
}

#[test]
fn the_eye_comfort_command_sets_the_preference_and_the_open_document() {
    let mut h = harness();
    let id = h.state().views[0].id;
    assert_eq!(h.state().reading_colors, ReadingColors::default());
    assert!(h.execute("view.eye_comfort"), "the command is registered");
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT);
    assert_eq!(h.state().session.reading_colors(id), Some(ReadingColors::EYE_COMFORT), "the open document follows");
    // The same command is the way back out.
    assert!(h.execute("view.eye_comfort"));
    assert_eq!(h.state().reading_colors, ReadingColors::default());
    assert_eq!(h.state().session.reading_colors(id), Some(ReadingColors::default()));
    // Another preset doesn't read as eye comfort, so the toggle turns eye comfort on, not off.
    h.state_mut().set_reading_colors(ReadingColors::WHITE_ON_BLACK);
    assert!(h.execute("view.eye_comfort"));
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT);
}

#[test]
fn a_colour_background_paints_the_area_behind_the_pages() {
    let chosen = [0x3c, 0x2f, 0x1a];
    let color = egui::Color32::from_rgb(chosen[0], chosen[1], chosen[2]);
    let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 600.0));
    for background in [CanvasBackground::Follow, CanvasBackground::Color(chosen), CanvasBackground::default()] {
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(1)).expect("opens");
        app.canvas_background = background.clone();
        let drew = painted(&canvas_shapes(&mut app, 0));
        let page = app.views[0].page_screen_rect(0).expect("page on screen");
        let painted_at = colour_paint(&drew, color);
        match background {
            CanvasBackground::Color(_) => {
                assert!(!painted_at.is_empty(), "the chosen colour paints the area the page sits on");
                // The area beside and above the page takes it, and the page itself doesn't: the
                // reader chose a background, not a veil over the document.
                let beside = egui::pos2((area.left() + page.left()) / 2.0, page.center().y);
                let above = egui::pos2(page.center().x, (area.top() + page.top()) / 2.0);
                assert!(painted_at.iter().any(|(_, rect)| rect.contains(beside)), "the colour paints beside the page");
                assert!(painted_at.iter().any(|(_, rect)| rect.contains(above)), "the colour paints above the page");
                assert!(!painted_at.iter().any(|(_, rect)| rect.contains(page.center())), "the colour leaves the page showing");
                assert!(painted_at.iter().all(|(at, _)| *at < paper(&drew, page).0), "the colour paints before the page can sit on it");
            }
            _ => assert!(painted_at.is_empty(), "{background:?} should paint no colour of its own"),
        }
    }
}

#[test]
fn a_picture_background_stretches_or_repeats_and_an_unreadable_one_falls_back() {
    let path = std::env::temp_dir().join(format!("pdfcraft-canvas-bg-{}.png", std::process::id()));
    let img = craft_image_codecs::Image::from_u8(400, 300, craft_image_codecs::ChannelLayout::Rgb, vec![90u8; 400 * 300 * 3]).unwrap();
    std::fs::write(&path, craft_image_codecs::encode(&img, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()).unwrap())
        .unwrap();
    let path = PathBuf::from(&path);

    for (tile, repeat) in [(false, false), (true, true)] {
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf(1)).expect("opens");
        app.set_canvas_background(CanvasBackground::Image { path: path.clone(), tile });
        let drew = painted(&canvas_shapes(&mut app, 0));
        let page = app.views[0].page_screen_rect(0).expect("page on screen");
        let quads = picture_paint(&drew);
        assert!(quads.iter().any(|(_, rect)| rect.contains(page.center())), "the picture reaches behind the page (tile {tile})");
        assert!(quads.iter().all(|(at, _)| *at < paper(&drew, page).0), "the picture paints before the page can sit on it (tile {tile})");
        assert_eq!(quads.len() > 1, repeat, "tile {tile} drew {} quads", quads.len());
    }
    std::fs::remove_file(&path).ok();

    // A picture that can't be read leaves the theme behind the pages and says so, rather than
    // drawing an empty frame and calling it a background.
    let mut h = harness();
    h.state_mut().set_canvas_background(CanvasBackground::Image { path: std::env::temp_dir().join("no-such-file-here.png"), tile: false });
    let _ = canvas_shapes(h.state_mut(), 0);
    h.run_steps(3);
    assert_eq!(h.state().canvas_background, CanvasBackground::Follow, "an unreadable picture reverts to the theme");
    let notice = crate::support::shown_notice(&h).expect("the reader is told");
    assert!(notice.contains("background"), "{notice:?}");
}

#[test]
fn the_canvas_background_round_trips_and_a_bad_value_leaves_it_alone() {
    let (mut h, c) = harness_control(1);
    assert_eq!(h.state().canvas_background, CanvasBackground::Follow, "the theme is the default");

    ok(&mut h, &c, "ui.set", json!({"key": "canvas-background", "value": "#3c2f1a"}));
    assert_eq!(h.state().canvas_background, CanvasBackground::Color([0x3c, 0x2f, 0x1a]));
    // The state the channel reports reads the setting back, so an agent needn't guess.
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["canvas_background"], json!({"mode": "color", "color": "#3c2f1a"}));
    assert_eq!(state["reading_colors"], "off");
    for bad in ["", "#12", "#gggggg", "#1234567"] {
        assert!(call(&mut h, &c, "ui.set", json!({"key": "canvas-background", "value": bad})).is_err(), "{bad:?}");
        assert_eq!(h.state().canvas_background, CanvasBackground::Color([0x3c, 0x2f, 0x1a]), "{bad:?} left the setting alone");
    }
    // Repeating a picture is a flag on the picture, so it needs one under it first.
    assert!(call(&mut h, &c, "ui.set", json!({"key": "canvas-background-tile", "value": "true"})).is_err());
    // The setting survives a restart through the same path the settings file uses.
    let mut restored = crate::control::new_app();
    restored.apply_settings(&h.state().settings_snapshot());
    assert_eq!(restored.canvas_background, CanvasBackground::Color([0x3c, 0x2f, 0x1a]), "the setting survives a restart");
    // Settings written elsewhere: a picture is a path, and anything malformed falls back to the theme.
    let restore = |app: &mut PdfCraftApp, json: &str| app.apply_settings(&pdfcraft_ui_egui::settings::import_json(json).0);
    let mut other = crate::control::new_app();
    restore(&mut other, r#"{"canvas_background": {"mode":"image","path":"C:/pics/a.png","tile":true}}"#);
    assert_eq!(other.canvas_background, CanvasBackground::Image { path: PathBuf::from("C:/pics/a.png"), tile: true });
    restore(&mut other, r##"{"canvas_background": {"mode":"colour","color":"#000000"}}"##);
    assert_eq!(other.canvas_background, CanvasBackground::Follow);
    restore(&mut other, r#"{"canvas_background": 42}"#);
    assert_eq!(other.canvas_background, CanvasBackground::Follow);

    // The shortcuts behind the menu items are commands an agent can reach too, and none of this
    // touches the document.
    ok(&mut h, &c, "ui.command", json!({"id": "view.canvas_background_dim"}));
    assert!(matches!(h.state().canvas_background, CanvasBackground::Color(_)), "dim paints a solid area");
    ok(&mut h, &c, "ui.command", json!({"id": "view.eye_comfort"}));
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT, "the eye command works with no dialog open");
    ok(&mut h, &c, "ui.command", json!({"id": "view.canvas_background_follow"}));
    assert_eq!(h.state().canvas_background, CanvasBackground::Follow);
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["documents"][0]["dirty"], false);
    assert_eq!(state["canvas_background"], "follow", "the theme is read back after the commands");
    assert_eq!(state["reading_colors"], "eye-comfort");
}

/// A document shown full screen, on page 3 of 3.
fn presenting_harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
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
    // Turning pages needs the window's keyboard focus, which the harness gives one frame at a time.
    h.input_mut().focused = true;
    h.run_steps(1);
    h
}

/// The reader's page colours belong to the page wherever the page shows, so an ordinary window's page
/// menu offers the same rows full screen does. Framing a region of the screen only means something in
/// full screen, so those rows stay out of the windowed menu.
#[test]
fn the_windowed_page_menu_offers_the_reading_rows_without_the_framing_ones() {
    let (mut h, c) = harness_control(1);
    assert!(!h.state().views[0].presenting(), "an ordinary window, not full screen");
    right_click_page(&mut h, false);
    h.run_steps(2);
    for label in
        ["Eye comfort colours", "Custom eye comfort colour…", "Dim background behind pages", "Picture behind pages…", "Follow the theme behind pages"]
    {
        assert!(h.query_by_label(label).is_some(), "{label} is missing from a windowed page's menu");
    }
    for label in ["Frame full screen area", "Auto frame full screen area"] {
        assert!(h.query_by_label(label).is_none(), "{label} frames the screen, which this window is not");
    }
    // The row runs the command, so the menu is an entry point rather than a picture of one: the state
    // changes and reads back, exactly as the control channel and the preferences card report it.
    h.get_by_label("Eye comfort colours").click();
    h.run_steps(2);
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT);
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["dirty"], false, "a display choice, not an edit");
}

#[test]
fn full_screen_right_click_offers_framing_and_reading_background() {
    let mut h = presenting_harness();
    open_page_menu(&mut h);
    for label in [
        "Frame full screen area",
        "Auto frame full screen area",
        "Show whole page in full screen",
        "Eye comfort colours",
        "Dim background behind pages",
        "Picture behind pages…",
        "Follow the theme behind pages",
    ] {
        assert!(h.query_by_label(label).is_some(), "{label} is missing from the full-screen menu");
    }
    // Each item says its own state, so colour is never the only signal.
    assert!(h.get_by_label("Show whole page in full screen").accesskit_node().is_disabled(), "nothing is framed yet");
    assert_eq!(mark(&h, "Follow the theme behind pages"), egui::accesskit::Toggled::True);
    assert_eq!(mark(&h, "Eye comfort colours"), egui::accesskit::Toggled::False);

    // Each item is a switch: clicking it takes the menu away, so reading a state means opening it
    // again, exactly as a reader does.
    let id = h.state().views[0].id;

    h.get_by_label("Eye comfort colours").click();
    h.run_steps(2);
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT);
    assert_eq!(h.state().session.reading_colors(id), Some(ReadingColors::EYE_COMFORT));
    open_page_menu(&mut h);
    assert_eq!(mark(&h, "Eye comfort colours"), egui::accesskit::Toggled::True, "the item reads back what it sets");

    h.get_by_label("Auto frame full screen area").click();
    h.run_steps(2);
    assert!(h.state().views[0].present_crop_auto, "auto framing starts from the menu");
    open_page_menu(&mut h);
    assert_eq!(mark(&h, "Auto frame full screen area"), egui::accesskit::Toggled::True);
    assert!(!h.get_by_label("Show whole page in full screen").accesskit_node().is_disabled(), "with a frame there is something to clear");

    h.get_by_label("Dim background behind pages").click();
    h.run_steps(2);
    assert!(matches!(h.state().canvas_background, CanvasBackground::Color(_)), "the menu sets the area behind the pages");
    open_page_menu(&mut h);
    assert_eq!(mark(&h, "Dim background behind pages"), egui::accesskit::Toggled::True);
    assert_eq!(mark(&h, "Follow the theme behind pages"), egui::accesskit::Toggled::False);
}

/// Full screen's own display-area letters: C starts and leaves picking the area the page is
/// enlarged to, X puts the whole page back. They are the presenter's claims rather than app
/// shortcuts, so outside full screen the two letters stay the page's and frame nothing.
#[test]
fn full_screen_c_picks_the_display_area_and_x_clears_it() {
    let mut h = presenting_harness();
    h.key_press(egui::Key::C);
    h.run_steps(2);
    assert!(h.state().views[0].present_crop_pick, "C starts picking the area full screen shows");
    h.key_press(egui::Key::C);
    h.run_steps(2);
    assert!(!h.state().views[0].present_crop_pick, "C again leaves picking");

    // With an area framed, X brings the whole page back.
    h.state_mut().views[0].set_present_crop([0.1, 0.2, 0.9, 0.8]);
    h.run_steps(2);
    assert!(h.state().views[0].present_crop.is_some(), "the framed area is held");
    h.key_press(egui::Key::X);
    h.run_steps(2);
    let v = &h.state().views[0];
    assert!(v.present_crop.is_none() && !v.present_crop_auto, "X shows the whole page again");

    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(4);
    assert!(!h.state().full_screen(), "Ctrl+L leaves full screen");
    h.key_press(egui::Key::C);
    h.key_press(egui::Key::X);
    h.run_steps(2);
    let v = &h.state().views[0];
    assert!(!v.present_crop_pick && v.present_crop.is_none() && !v.present_crop_auto, "C and X frame nothing outside full screen");
}

/// A full-screen page turn waits a double-click delay, so a gesture is followed by this, which
/// moves the frame time past it.
fn advance(h: &mut Harness<'static, PdfCraftApp>) {
    let now = h.ctx.input(|i| i.time);
    h.input_mut().time = Some(now + 3.0);
    h.run_steps(3);
}

/// Right-click the page the reader is on, with or without Shift. The modifiers are held before the
/// press, as a platform reports them, since the canvas reads the press' modifiers from the input state.
fn right_click_page(h: &mut Harness<'static, PdfCraftApp>, shifted: bool) {
    h.input_mut().focused = true;
    // A framed display area enlarges the page past the window, so the click goes where the reader
    // can see the page: the middle of the part of it the window shows.
    let page = h.state().views[0].page_screen_rect(h.state().views[0].current()).expect("page on screen");
    let at = page.intersect(h.ctx.input(|i| i.viewport_rect())).center();
    let modifiers = if shifted { egui::Modifiers { shift: true, ..Default::default() } } else { Default::default() };
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.hover_at(at);
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: true, modifiers });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: false, modifiers });
    h.run_steps(1);
    h.event(egui::Event::ModifiersChanged(Default::default()));
    h.run_steps(1);
}

/// The same gesture with the modifier the menu answers to, then wait for it to be laid out.
fn open_page_menu(h: &mut Harness<'static, PdfCraftApp>) {
    right_click_page(h, true);
    h.run_steps(2);
}

/// The mark a menu row shows, read from the row's own accessibility state: which choice is in use is
/// something a screen reader can answer, not only something the menu paints.
fn mark(h: &Harness<'static, PdfCraftApp>, label: &str) -> egui::accesskit::Toggled {
    h.get_by_label(label).accesskit_node().toggled().expect("a marked menu row reports its state")
}

/// A full-screen right-click: the plain gesture turns the page back as Acrobat says, Shift+right-click
/// is the menu's. Neither does both, so a reader never turns a page behind an open menu.
#[test]
fn full_screen_turns_on_a_plain_right_click_and_menus_on_a_shifted_one() {
    let menu = |h: &Harness<'static, PdfCraftApp>| h.query_by_role(egui::accesskit::Role::Menu).is_some();
    let mut h = presenting_harness();
    right_click_page(&mut h, false);
    advance(&mut h);
    assert_eq!(h.state().views[0].current(), 1, "a plain right click turns back a page");
    assert!(!menu(&h), "and opens no menu");

    right_click_page(&mut h, true);
    advance(&mut h);
    assert_eq!(h.state().views[0].current(), 1, "shift+right click opens the page's menu, it doesn't navigate");
    assert!(menu(&h), "and the menu is on screen");
}

/// A framed display area is fitted to the window on every pass, so it also re-centres the page it
/// shows. That centring has to belong to the page the reader stands on, not the one they just left:
/// with an area framed, the presenter's keys still turn pages, and clearing the frame changes nothing
/// about that.
#[test]
fn full_screen_keys_still_turn_pages_while_an_area_is_framed() {
    let mut h = presenting_harness();
    h.state_mut().views[0].set_present_crop([0.1, 0.2, 0.9, 0.8]);
    h.run_steps(4);
    assert!(h.state().views[0].present_crop_fits(2).is_some(), "page 3 shows a framed area");
    for (key, to) in [(egui::Key::PageUp, 1), (egui::Key::Backspace, 0), (egui::Key::Space, 1), (egui::Key::Enter, 2)] {
        h.key_press(key);
        advance(&mut h);
        assert_eq!(h.state().views[0].current(), to, "{key:?} turns a page while an area is framed");
        assert!(h.state().views[0].present_crop.is_some(), "and the frame stays up while turning");
    }
    // X shows the whole page again; the keys were never the frame's to keep.
    h.state_mut().views[0].clear_present_crop();
    advance(&mut h);
    h.key_press(egui::Key::PageUp);
    advance(&mut h);
    assert_eq!(h.state().views[0].current(), 1, "and they turn with the frame cleared too");
}

/// A small PNG the test hands to the picture picker in place of the file dialog.
fn png_at(path: &std::path::Path) {
    let img = craft_image_codecs::Image::from_u8(64, 48, craft_image_codecs::ChannelLayout::Rgb, vec![200u8; 64 * 48 * 3]).unwrap();
    std::fs::write(path, craft_image_codecs::encode(&img, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()).unwrap())
        .unwrap();
}

#[test]
fn the_preferences_card_offers_the_soft_presets_and_the_area_behind_the_pages() {
    let path = std::env::temp_dir().join(format!("pdfcraft-prefs-bg-{}.png", std::process::id()));
    png_at(&path);
    let mut h = harness_picking(1, path.clone());
    h.set_option("dialog", "preferences").unwrap();
    h.run_steps(6);
    let theme = h.state().theme_preference;
    // The reading row names the colour in use, so the choice is readable before it is opened.
    assert_eq!(choice(&h, "Reading colours"), "Off", "no reading colour starts on");
    for label in ["Eye comfort", "Parchment"] {
        pick_choice(&mut h, "Reading colours", label);
    }
    assert_eq!(h.state().reading_colors, ReadingColors::PARCHMENT, "the last preset picked is the setting");
    assert_eq!(choice(&h, "Reading colours"), "Parchment", "the row reads back the colour in use");
    assert_eq!(h.state().theme_preference, theme, "a reading preset is not the interface theme");
    pick_choice(&mut h, "Reading colours", "Eye comfort");
    assert_eq!(h.state().reading_colors, ReadingColors::EYE_COMFORT);

    // The area behind the pages: the theme, a colour, or a picture picked from disk.
    assert_eq!(choice(&h, "Background behind pages"), "Follow the theme", "the theme shows behind the pages by default");
    assert!(!shows(&h, "Picture…"), "no file button while the theme is followed");
    assert!(!shows(&h, "Repeat the picture instead of stretching it"), "no repeat row while the theme is followed");

    // A solid colour is the second choice, and its swatch is where the colour comes from.
    pick_choice(&mut h, "Background behind pages", "A solid colour");
    assert!(shows(&h, "Background colour"), "choosing a colour offers the swatch");
    assert_eq!(
        h.state().canvas_background,
        CanvasBackground::Color(pdfcraft_ui_egui::reading_background::DIM),
        "the card starts a new colour at the dim one"
    );

    // A picture is the third choice; its own row is where the file comes from.
    pick_choice(&mut h, "Background behind pages", "A picture from your files");
    assert!(shows(&h, "Picture…"), "choosing a picture offers the file button");
    click_shown(&mut h, "Picture…");
    h.run_steps(4);
    assert_eq!(h.state().canvas_background, CanvasBackground::Image { path: path.clone(), tile: false }, "the picked file becomes the background");
    assert!(shows(&h, "Repeat the picture instead of stretching it"), "the picked picture offers repeating");
    click_shown(&mut h, "Repeat the picture instead of stretching it");
    assert_eq!(h.state().canvas_background, CanvasBackground::Image { path: path.clone(), tile: true });
    pick_choice(&mut h, "Background behind pages", "Follow the theme");
    assert_eq!(h.state().canvas_background, CanvasBackground::Follow);
    std::fs::remove_file(&path).ok();
}

/// Picks `option` in the Preferences choice row `row`, as a reader does: a short list shows as segments
/// and takes the click directly, a longer one is a combo box whose options only exist once it is open.
fn pick_choice(h: &mut Harness<'static, PdfCraftApp>, row: &str, option: &str) {
    use egui::accesskit::Role;
    if h.query_by_role_and_label(Role::RadioGroup, row).is_some() {
        h.get_by_role_and_label(Role::RadioGroup, row).scroll_to_me();
        h.run_steps(4);
        h.get_by_role_and_label(Role::RadioGroup, row).get_by_label(option).click();
    } else {
        h.get_by_role_and_label(Role::ComboBox, row).scroll_to_me();
        h.run_steps(4);
        h.get_by_role_and_label(Role::ComboBox, row).click();
        h.run_steps(3);
        h.get_all_by_label(option).last().unwrap_or_else(|| panic!("the {option:?} option is open")).click();
    }
    h.run_steps(3);
}

/// Clicks a Preferences control by name: a row's text and its control share the name, and the
/// control is the node the tree lists last.
fn click_shown(h: &mut Harness<'static, PdfCraftApp>, label: &str) {
    h.get_all_by_label(label).last().unwrap_or_else(|| panic!("{label:?} is on the card")).scroll_to_me();
    h.run_steps(3);
    h.get_all_by_label(label).last().expect("the row stayed on the card").click();
    h.run_steps(3);
}

/// Whether a Preferences row is on the card: a row the card hides has no node in the tree at all,
/// and a visible one may answer to its name twice (its text and its control).
fn shows(h: &Harness<'static, PdfCraftApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// The choice a Preferences row reports: the combo box's accessible value, which is the entry in use.
fn choice(h: &Harness<'static, PdfCraftApp>, row: &str) -> String {
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, row)
        .accesskit_node()
        .value()
        .unwrap_or_else(|| panic!("the {row:?} row reports no choice"))
        .to_owned()
}
