//! Preferences ▸ General ▸ the default PDF reader. Which program opens a `.pdf` is the operating
//! system's choice, so PdfCraft never writes it: not the installer (`test-msi.ps1` checks the
//! default is never set) and not this button. The button hands the person to the system's own page
//! and they choose there; on Windows that page is the `ms-settings:` default-apps editor, offered
//! because the installer registers `Software\PdfCraft\Capabilities`.
//!
//! macOS deliberately never sets type-wide defaults either (`platform/macos_association.rs`), and
//! no other system has a page PdfCraft can name, so `supported()` is the whole story: the row is
//! drawn only where it can do something. The shell call itself runs off the UI thread — asking the
//! shell to activate a Settings page is the shell's work, and waiting for it here holds the whole
//! app up (a cold System Settings page kept a debug build's UI thread busy for minutes).

use std::sync::mpsc::{Receiver, TryRecvError};

use crate::PdfCraftApp;

/// The Windows page that picks the app for `.pdf` files. Naming the type opens the page on it.
#[cfg(target_os = "windows")]
pub const WINDOWS_PDF_PAGE: &str = "ms-settings:defaultapps?fileType=.pdf";

/// The same page without a file type: what a Windows that refuses the deep link still shows.
#[cfg(target_os = "windows")]
pub const WINDOWS_DEFAULT_APPS_PAGE: &str = "ms-settings:defaultapps";

/// Whether this system has a default-app page PdfCraft can open.
pub fn supported() -> bool {
    cfg!(target_os = "windows")
}

/// The shell call in flight: `None` when nothing is waiting for an answer.
#[derive(Default)]
pub(crate) struct DefaultApp {
    rx: Option<Receiver<Result<(), String>>>,
}

impl PdfCraftApp {
    /// Lets the button reach the real system call. The desktop app turns this on and a test harness
    /// leaves it off, so driving the button or its command never opens a Settings window — the same
    /// rule the startup update check follows.
    pub fn set_default_app_settings_open(&mut self, on: bool) {
        self.default_app_open = on;
    }

    /// `app.default_pdf_reader`: open the system page where the person makes PdfCraft the app that
    /// opens a PDF. Nothing is claimed here, so nothing can be quietly undone by an update.
    pub fn open_default_app_settings(&mut self) {
        #[cfg(target_os = "windows")]
        {
            use std::sync::mpsc::channel;
            self.last_opened_settings_page = Some(WINDOWS_PDF_PAGE.to_string());
            if !self.default_app_open {
                return;
            }
            let wake = self.wake.clone();
            let (tx, rx) = channel();
            let spawned = std::thread::Builder::new().name("default-app-settings".into()).spawn(move || {
                let opened = open_settings_page(WINDOWS_PDF_PAGE).or_else(|error| {
                    log::warn!("Windows refused {WINDOWS_PDF_PAGE}: {error}; opening the default-apps page");
                    open_settings_page(WINDOWS_DEFAULT_APPS_PAGE)
                });
                let _ = tx.send(opened);
                wake.wake();
            });
            match spawned {
                Ok(_worker) => self.default_app.rx = Some(rx),
                Err(error) => self.notify_fmt("Couldn't open Windows default app settings: {error}", &[("error", error.to_string().as_str())]),
            }
        }
        #[cfg(not(target_os = "windows"))]
        self.notify_tr("This system has no settings page PdfCraft can open. Choose the app for PDF files in its own settings.");
    }

    /// Picks up the shell call's answer (each frame). A refusal is told, not swallowed: the person
    /// asked for a page and either got it or has a reason to go looking for it themselves.
    pub(crate) fn poll_default_app_settings(&mut self) {
        let answer = self.default_app.rx.as_ref().map(|rx| match rx.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the system call stopped unexpectedly".to_owned())),
        });
        let Some(answer) = answer else { return };
        self.default_app.rx = None;
        if let Some(Err(error)) = answer {
            self.notify_fmt("Couldn't open Windows default app settings: {error}", &[("error", error.as_str())]);
        }
    }
}

/// Hand `page` to the shell, as if it were typed into Run. An `ms-settings:` address is a registered
/// protocol, not a web page: egui's own `open_url` would pass it to the system browser, which can
/// only search for it, so this goes through `ShellExecuteEx` instead — the safe wrapper around the
/// shell call, with no `unsafe` of our own.
#[cfg(target_os = "windows")]
fn open_settings_page(page: &str) -> Result<(), String> {
    use winsafe::{SHELLEXECUTEINFO, ShellExecuteEx, co};
    let request = SHELLEXECUTEINFO { verb: Some("open"), file: page, show: co::SW::SHOWNORMAL, ..Default::default() };
    ShellExecuteEx(&request).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page PdfCraft names is Windows' default-apps editor asked for the `.pdf` type, spelled as
    /// a registered protocol; anything the shell would hand to a browser is wrong here.
    #[cfg(target_os = "windows")]
    #[test]
    fn the_deep_link_is_a_settings_protocol_not_a_web_address() {
        assert!(WINDOWS_PDF_PAGE.starts_with("ms-settings:"), "{WINDOWS_PDF_PAGE}");
        assert!(WINDOWS_PDF_PAGE.contains("defaultapps"), "{WINDOWS_PDF_PAGE}");
        assert!(WINDOWS_PDF_PAGE.ends_with("fileType=.pdf"), "{WINDOWS_PDF_PAGE}");
        assert_eq!(WINDOWS_DEFAULT_APPS_PAGE, "ms-settings:defaultapps");
        assert!(!WINDOWS_PDF_PAGE.contains("http"), "a settings page is not a web page");
    }

    #[test]
    fn only_windows_has_a_page_to_open() {
        assert_eq!(supported(), cfg!(target_os = "windows"));
    }
}
