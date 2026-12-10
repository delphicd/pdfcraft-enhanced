//! Preferences ▸ General ▸ the default PDF reader. PdfCraft never claims a file type itself: the
//! row, and the command behind it, only hand the person the system's own page — and a test harness
//! never lets that page actually open, so the suite does not pop a Settings window.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support::AppHarness as _;

/// What Windows calls the default-apps editor for one file type. Pinned here as the contract the
/// button keeps: a registered settings protocol, never an address for a browser.
#[cfg(windows)]
const WINDOWS_PDF_PAGE: &str = "ms-settings:defaultapps?fileType=.pdf";

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_preferences();
        app
    });
    h.run_steps(6);
    h
}

/// Whether the app asked the platform to hand an address to the browser this frame.
fn opened_in_browser(h: &Harness<'static, PdfCraftApp>) -> bool {
    h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(u) if u.url.starts_with("ms-settings")))
}

/// The row is in the General card, it records the page it opens, the command reaches the same thing
/// headlessly, and neither of them touches the browser or the association.
#[cfg(windows)]
#[test]
fn the_row_and_the_command_open_the_windows_page_and_leave_the_choice_to_windows() {
    let mut h = harness();
    let question = h.get_by_label("Make PdfCraft your default PDF app?");
    question.scroll_to_me();
    h.run_steps(3);
    let question = h.get_by_label("Make PdfCraft your default PDF app?").rect();
    let button = h.get_by_role_and_label(Role::Button, "Open default app settings");
    let box_rect = button.rect();
    assert!(question.max.x <= box_rect.min.x + 1.0, "the button sits beside its question, not over it: {question:?} vs {box_rect:?}");
    assert!(!question.intersects(box_rect), "nothing is drawn on top of the question: {question:?} vs {box_rect:?}");
    assert!(
        h.get_by_label("The system keeps this choice, so PdfCraft never changes it by itself.").rect().max.y > box_rect.max.y,
        "the card says underneath what the button does and does not do"
    );

    button.click();
    h.run_steps(2);
    assert_eq!(
        h.state().last_opened_settings_page.as_deref(),
        Some(WINDOWS_PDF_PAGE),
        "the page named is Windows' default-apps editor asked for the .pdf type"
    );
    assert!(!opened_in_browser(&h), "a settings page is never handed to the web browser");

    // The same action through the command registry: the palette, the shortcut-free desktop path, and
    // `pdfcraft-cli ui command` all land here.
    let spec = pdfcraft_engine::commands::command("app.default_pdf_reader").expect("the command is registered");
    assert_eq!(spec.label, "Open default app settings");
    h.state_mut().last_opened_settings_page = None;
    assert!(h.execute("app.default_pdf_reader"), "the command runs");
    h.run_steps(2);
    assert_eq!(h.state().last_opened_settings_page.as_deref(), Some(WINDOWS_PDF_PAGE), "and opens the same page");
}

/// Off Windows there is no page PdfCraft is allowed to name, so the row isn't drawn and the command
/// records nothing.
#[cfg(not(windows))]
#[test]
fn a_system_without_a_named_page_shows_no_row() {
    let mut h = harness();
    assert!(h.query_by_label("Open default app settings").is_none(), "no row where there is no page to open");
    assert!(h.execute("app.default_pdf_reader"), "the command still answers");
    h.run_steps(2);
    assert_eq!(h.state().last_opened_settings_page, None, "and nothing is opened");
}
