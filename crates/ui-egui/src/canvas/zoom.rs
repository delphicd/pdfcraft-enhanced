use craft::behavior::kurbo::Point;
use craft::pages::ui::THUMBNAIL_ZOOM;
use craft::pages::ui::view::GoTo;
use craft::pages::{Fit, LayoutOptions, PageDisplay, ZOOM_RANGE, shown_row};

use super::{DocInfo, DocView, PT, SavedDisplay, vec2};

impl DocView {
    /// Whether Select All of the document applies: it belongs to continuous scrolling, and the flag stays set
    /// while the view is paged.
    pub fn all_text_active(&self) -> bool {
        self.session.all_text && self.view.continuous
    }

    /// Full screen, as Acrobat's Full Screen Mode (#379, #1459): one page at a time (or one
    /// spread, when two-page view was on: #1353), fitted to the screen, from the current page.
    /// With [`Self::full_screen_fill`] off it keeps the display it is entered from (#4273), at the
    /// reading position. The display it replaces is kept for [`Self::leave_presentation`]. A
    /// no-op while presenting.
    pub fn enter_presentation(&mut self) {
        if self.presentation.is_some() {
            return;
        }
        self.presentation = Some(SavedDisplay {
            display: self.view.display,
            continuous: self.view.continuous,
            cover: self.view.cover,
            fit: self.view.fit,
            zoom: self.view.zoom,
        });
        self.session.text.selection = None;
        self.session.presenter = Default::default();
        // The display area the reader framed applies again from this entry.
        self.present_crop_drive = false;
        self.present_crop_last_page = None;
        self.present_crop_centered = None;
        if self.full_screen_fill {
            self.view.continuous = false;
            self.view.fit = Fit::Page;
            self.view.go_to(self.view.current);
        } else {
            self.go_to_reading_position();
        }
    }

    /// Enter full screen with the app's Fill screen preference as it stands (#576, #4273): every
    /// view entering full screen, a document opened in it included, takes the preference here. A
    /// no-op while presenting, so a change made meanwhile waits for the next time.
    pub fn enter_full_screen(&mut self, fill: bool) {
        if self.presentation.is_some() {
            return;
        }
        self.full_screen_fill = fill;
        self.enter_presentation();
    }

    /// Leave full screen: the display from before it comes back, at the page reached meanwhile.
    /// From a display full screen kept, at the reading position.
    pub fn leave_presentation(&mut self) {
        // Picking a display area is a full screen action; the area itself is kept for the next time.
        self.present_crop_pick = false;
        self.session.present_crop_drag.cancel();
        self.present_crop_drive = false;
        self.present_crop_last_page = None;
        self.present_crop_centered = None;
        let filled = self.fills_screen();
        let Some(saved) = self.presentation.take() else { return };
        self.session.presenter = Default::default();
        self.view.display = saved.display;
        self.view.continuous = saved.continuous;
        self.view.cover = saved.cover;
        self.view.fit = saved.fit;
        self.view.zoom = saved.zoom;
        if filled {
            self.view.go_to(self.view.current);
        } else {
            self.go_to_reading_position();
        }
    }

    /// Takes the next pass to where the reader is, as of the last pass: the page at the top of the
    /// page view and the fraction of it scrolled past, or the top of the current page when no page
    /// is there.
    fn go_to_reading_position(&mut self) {
        let top = self.viewport.top();
        let at = self.session.placed.iter().find(|p| p.rect.top() <= top && top < p.rect.bottom() && p.rect.height() > 0.0);
        match at {
            Some(p) => {
                let fraction = f64::from(((top - p.rect.top()) / p.rect.height()).clamp(0.0, 1.0));
                self.view.go_to_fraction(p.page, fraction);
            }
            None => self.view.go_to(self.view.current),
        }
    }

    /// The display shown outside full screen: the one presenting replaced, or the current one.
    pub fn normal_display(&self) -> SavedDisplay {
        self.presentation.unwrap_or(SavedDisplay {
            display: self.view.display,
            continuous: self.view.continuous,
            cover: self.view.cover,
            fit: self.view.fit,
            zoom: self.view.zoom,
        })
    }

    /// The display saved before entering full screen, while presenting.
    pub fn saved_display_mut(&mut self) -> Option<&mut SavedDisplay> {
        self.presentation.as_mut()
    }

    /// Whether the view is in full screen's one-page-at-a-time display.
    pub fn presenting(&self) -> bool {
        self.presentation.is_some()
    }

    /// Whether full screen fills the screen with one page (or spread) at a time: then the page
    /// takes the whole screen, with no margin around it (#576).
    pub fn fills_screen(&self) -> bool {
        self.presentation.is_some() && self.full_screen_fill
    }

    /// Whether full screen is playing a page transition (or holding the page before it until the
    /// next one has rendered).
    pub fn presenting_a_transition(&self) -> bool {
        self.session.presenter.turning()
    }

    /// Whether the view scrolls continuously (as opposed to one page or spread at a time).
    pub fn continuous(&self) -> bool {
        self.view.continuous
    }

    /// Whether the cover page setting applies: only two-page view has a cover page.
    pub fn cover_applies(&self) -> bool {
        self.view.display == PageDisplay::TwoUp
    }

    /// The page (or spread) the view shows first, as `FitWindow` sizes the window to it
    /// ([`crate::viewer_prefs::window_commands`]). `None` when there is no such page.
    ///
    /// The row is the framework's own spread rule. The margins are the spacing the last layout used: the
    /// gutter at each side, the gap between a spread's pages, and the margin above and below.
    pub(crate) fn first_page_now(&self, info: &DocInfo) -> Option<crate::viewer_prefs::PageNow> {
        info.pages.get(self.view.current)?;
        let spacing = self.spacing?;
        let options = LayoutOptions {
            display: self.view.display,
            cover: self.view.cover,
            continuous: self.view.continuous,
            page_gaps: self.view.page_gaps,
            ..LayoutOptions::ACROBAT
        };
        let row = shown_row(info.pages.len(), self.view.current, &options);
        let turned = self.view.rotation % 180 == 90;
        let sizes: Vec<(f32, f32)> =
            info.pages.get(row).unwrap_or_default().iter().map(|p| if turned { (p.height, p.width) } else { (p.width, p.height) }).collect();
        let w: f32 = sizes.iter().map(|s| s.0).sum();
        let h = sizes.iter().map(|s| s.1).fold(0.0, f32::max);
        let gap = if self.view.page_gaps { spacing.gap as f32 } else { 0.0 };
        let across = gap * sizes.len().saturating_sub(1) as f32;
        Some(crate::viewer_prefs::PageNow {
            size: vec2(w * PT, h * PT),
            margins: vec2(2.0 * spacing.side as f32 + across, 2.0 * spacing.margin as f32),
            zoom: (self.view.fit == Fit::None).then_some(self.view.zoom as f32),
        })
    }

    /// Scale of the thumbnails in the Pages inspector (1.0 is the usual size).
    pub fn thumbnail_zoom(&self) -> f32 {
        self.thumbnail_zoom
    }

    /// Resize the inspector thumbnails.
    /// Out-of-range values are clamped to the framework's thumbnail zoom; non-finite values are ignored.
    pub fn set_thumbnail_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            let range = THUMBNAIL_ZOOM.range();
            self.thumbnail_zoom = zoom.clamp(*range.start() as f32, *range.end() as f32);
        }
    }

    /// A zoom typed as a percentage ("150", "150%", " 62.5 % ") as a zoom factor; `None` unless it is a
    /// finite, positive number. The page view clamps it to the supported range.
    pub fn parse_zoom_percent(typed: &str) -> Option<f32> {
        let percent = typed.trim().trim_end_matches('%').trim_end().parse::<f32>().ok()?;
        (percent.is_finite() && percent > 0.0).then_some(percent / 100.0)
    }

    /// Full screen ▸ choose the display area: start (or leave) picking a rectangle of the page to fill
    /// the screen. The area stored stays as it is until a new one is drawn.
    pub fn toggle_present_crop_pick(&mut self) {
        self.present_crop_pick = !self.present_crop_pick;
        self.session.present_crop_drag.cancel();
    }

    /// Full screen ▸ auto frame: turn on (or off) deriving each page's display area from its body text
    /// and margins. Turning it on drops a picked rectangle; the areas are measured again as pages show.
    pub fn toggle_present_crop_auto(&mut self) {
        self.present_crop_auto = !self.present_crop_auto;
        self.present_crop_pick = false;
        self.session.present_crop_drag.cancel();
        self.present_crop_auto_cache.clear();
        self.present_crop_auto_raw.clear();
        self.present_crop_auto_scan.clear();
        self.present_crop_scan_asked.clear();
        self.present_crop_scan_inbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
        if self.present_crop_auto {
            self.present_crop = None;
        }
        self.present_crop_drive = false;
        self.present_crop_last_page = None;
        self.present_crop_centered = None;
    }

    /// Full screen: show the whole page again (drop the display area), and leave picking.
    pub fn clear_present_crop(&mut self) {
        self.present_crop_pick = false;
        self.session.present_crop_drag.cancel();
        let had = self.present_crop.take().is_some() | std::mem::take(&mut self.present_crop_auto);
        self.present_crop_auto_cache.clear();
        self.present_crop_auto_raw.clear();
        self.present_crop_auto_scan.clear();
        self.present_crop_scan_asked.clear();
        self.present_crop_scan_inbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.present_crop_drive = false;
        self.present_crop_last_page = None;
        self.present_crop_centered = None;
        if had && self.presenting() {
            // The page view's own fit comes back: the whole page in the window, from its top.
            self.view.fit = Fit::Page;
            let current = self.view.current;
            self.view.go_to(current);
        }
    }

    /// The rectangle picked for full screen: page fractions [x0, y0, x1, y1] in view space (the page as
    /// rendered, before the view rotation), so it follows the paper when the view turns. A picked
    /// rectangle takes the place of an auto frame.
    pub fn set_present_crop(&mut self, crop: [f32; 4]) {
        self.present_crop = Some(crop);
        self.present_crop_pick = false;
        self.present_crop_auto = false;
        self.present_crop_auto_cache.clear();
        self.present_crop_auto_raw.clear();
        self.present_crop_auto_scan.clear();
        self.present_crop_drive = false;
        self.present_crop_last_page = None;
        self.present_crop_centered = None;
    }

    /// Rebuild the per-page display areas from the raw per-page body frames: the document reference is
    /// the component-wise median of the raw frames seen so far, and each page shows the reference
    /// unioned with its own frame. Paging therefore stays steady — a page with little text keeps the
    /// reference size instead of shrinking the frame and blowing the text up — while a page with wider
    /// or taller content still shows all of it.
    ///
    /// Full-bleed frames (a cover, a photo page: over 95% of the page in both directions) are kept out
    /// of the reference pool — they carry no body layout and would drag the median back to the whole
    /// page. Such a page still shows its own frame through the union.
    pub(crate) fn recompute_present_crop_auto(&mut self) {
        self.present_crop_auto_cache.clear();
        let pool: Vec<[f32; 4]> = self.present_crop_auto_raw.values().copied().filter(|f| (f[2] - f[0]) <= 0.95 || (f[3] - f[1]) <= 0.95).collect();
        let mut reference = [0.0f32; 4];
        for (k, r) in reference.iter_mut().enumerate() {
            let mut vs: Vec<f32> = pool.iter().map(|f| f[k]).collect();
            // With no body page sampled yet there is no reference: each page shows its own frame.
            if vs.is_empty() {
                for (&page, &raw) in self.present_crop_auto_raw.iter() {
                    self.present_crop_auto_cache.insert(page, raw);
                }
                return;
            }
            vs.sort_by(f32::total_cmp);
            *r = vs[vs.len() / 2];
        }
        for (&page, &raw) in self.present_crop_auto_raw.iter() {
            self.present_crop_auto_cache
                .insert(page, [reference[0].min(raw[0]), reference[1].min(raw[1]), reference[2].max(raw[2]), reference[3].max(raw[3])]);
        }
    }

    /// The display area for this frame as fractions of the page *as it shows*: the stored view-space
    /// fractions turned by the view's quarter turn, so the area follows the paper. `None` when nothing
    /// is framed, or the view is not full screen's one page at a time.
    pub fn present_crop_fits(&self, page: usize) -> Option<(f32, f32, f32, f32)> {
        if !(self.presenting() && self.view.display == PageDisplay::Single && !self.view.continuous) {
            return None;
        }
        let c = self.present_crop.or_else(|| self.present_crop_auto_cache.get(&page).copied())?;
        Some(match self.view.rotation % 360 {
            90 => (1.0 - c[3], c[0], 1.0 - c[1], c[2]),
            180 => (1.0 - c[2], 1.0 - c[3], 1.0 - c[0], 1.0 - c[1]),
            270 => (c[1], 1.0 - c[2], c[3], 1.0 - c[0]),
            _ => (c[0], c[1], c[2], c[3]),
        })
    }

    /// The page's size in points *as the view shows it*: the view's quarter turn swaps its sides. The
    /// display area's fractions are fractions of this rect, so a picked area and a measured one mean the
    /// same thing here and in [`Self::present_crop_fits`].
    pub(crate) fn crop_page_size(&self, page: usize) -> Option<(f32, f32)> {
        let (w, h) = self.page_sizes.get(page).copied()?;
        Some(if self.view.rotation % 180 == 90 { (h, w) } else { (w, h) })
    }

    /// Every full screen pass: measure the auto frame for the page showing once its text layer or
    /// analysis raster has arrived, then fit the display area to the window and put its centre at the
    /// window's, so the crop fills the screen however big the page has become. Runs before the page
    /// view's pass, so a sharp crop lands the frame after the text does. Turning a page re-centres it.
    /// A zoom the reader sets takes the scale back until the area changes.
    pub(crate) fn update_present_crop(&mut self, info: &DocInfo, viewport: egui::Rect) {
        if !self.presenting() {
            self.present_crop_last_page = None;
            self.present_crop_centered = None;
            self.present_crop_drive = false;
            return;
        }
        let page = self.view.current.min(info.pages.len().saturating_sub(1));
        let turned = self.present_crop_last_page != Some(page);
        self.present_crop_last_page = Some(page);
        if self.present_crop_auto
            && !self.present_crop_auto_raw.contains_key(&page)
            && let Some(p) = info.pages.get(page)
        {
            // The text layer wins where it has glyphs; a scanned page answers from the measurement of
            // its analysis raster, padded to the same 0.25 cm rule.
            let text_frame = self
                .session
                .texts
                .get(&page)
                .filter(|t| !t.glyphs.is_empty())
                .map(|t| crate::canvas::crop::auto_present_crop(t, p.width, p.height).unwrap_or([0.0, 0.0, 1.0, 1.0]));
            let raw = text_frame.or_else(|| {
                self.present_crop_auto_scan
                    .get(&page)
                    .map(|s| s.and_then(|f| crate::canvas::crop::pad_present_crop(f, p.width, p.height)).unwrap_or([0.0, 0.0, 1.0, 1.0]))
            });
            if let Some(raw) = raw {
                self.present_crop_auto_raw.insert(page, raw);
                self.recompute_present_crop_auto();
            }
        }
        let Some((dx0, dy0, dx1, dy1)) = self.present_crop_fits(page) else {
            self.present_crop_drive = false;
            return;
        };
        let Some((dw, dh)) = self.crop_page_size(page) else { return };
        let cw = f64::from(((dx1 - dx0).max(0.02) * dw).max(1.0) * PT);
        let ch = f64::from(((dy1 - dy0).max(0.02) * dh).max(1.0) * PT);
        if viewport.width() < 1.0 || viewport.height() < 1.0 {
            return;
        }
        let want = (f64::from(viewport.width()) / cw).min(f64::from(viewport.height()) / ch).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        // The wheel and the zoom steps land here as a zoom that is not ours: the reader has taken the
        // scale back, so the area shows at that zoom rather than filling the window again.
        if self.present_crop_drive && (self.view.zoom - self.present_crop_zoom).abs() > self.present_crop_zoom * 1e-3 {
            self.present_crop_drive = false;
            return;
        }
        self.present_crop_drive = true;
        self.present_crop_zoom = want;
        // A scale that is not the one the view is at means the window or the area's shape changed, so the
        // centring has to follow it: the page no longer sits where it was fitted.
        let refit = (self.view.zoom - want).abs() > want * 1e-6;
        self.view.fit = Fit::None;
        self.view.zoom = want;
        // Centre the framed area on this page once: when the page turns, when the area moves, when the
        // window is refitted, and when full screen or the area is (re)entered, which are exactly the
        // moments the memo above is cleared. Asking every pass would be wrong rather than merely wasteful
        // — the page view reads its pending jump after the turn it was given in the same pass, so a jump
        // to the page the reader left pulls them straight back and the presenter's keys look dead.
        let fits = [dx0, dy0, dx1, dy1];
        if turned || refit || self.present_crop_centered != Some((page, fits)) {
            self.present_crop_centered = Some((page, fits));
            let at = Point::new(f64::from((dx0 + dx1) / 2.0 * dw), f64::from((dy0 + dy1) / 2.0 * dh));
            self.view.go_to = Some(GoTo::Point { page, at, view: (0.5, 0.5) });
        }
    }
}

/// Pixels on the long edge of the raster a scanned page is measured from: enough to tell a body of text
/// from its margins, few enough to render in the time of a page turn.
const SCAN_SIDE: u32 = 480;

/// One full screen pass of the auto display area's measurement for pages that have no text layer.
///
/// [`DocView::update_present_crop`] frames a page from its text layer where one exists; a scanned page has
/// none, so its body has to come from its pixels. Those are rendered off the UI thread at `SCAN_SIDE`
/// (a page is a few hundred thousand pixels, which would be a visible stall in a frame) and answered into
/// the view's inbox. The page asking is the one showing, and a page is measured once per document version,
/// so an edit re-measures and a repeat frame does not. A frame arrives a pass later than the page, which is
/// what the page's raster itself needs anyway; until then full screen shows the whole page.
pub(crate) fn present_crop_scan_pass(
    view: &mut DocView,
    info: &DocInfo,
    bytes: std::sync::Arc<Vec<u8>>,
    config: pdfcraft_render::RenderConfig,
    generation: u64,
    jobs: &std::sync::Arc<dyn craft::host::Jobs>,
    wake: &craft::host::Wake,
) {
    let page = view.view.current.min(info.pages.len().saturating_sub(1));
    // Deliver the measurements that came in, for this version of the document. A page the text layer has
    // since framed keeps that frame: the inbox's `entry` never overwrites a measured one.
    let answered = std::mem::take(&mut *view.present_crop_scan_inbox.lock().unwrap_or_else(|e| e.into_inner()));
    for (at_generation, at, frame) in answered {
        if at_generation == generation {
            *view.present_crop_auto_scan.entry(at).or_insert(frame) = frame;
        }
    }
    if !view.present_crop_auto || view.present_crop_auto_raw.contains_key(&page) || view.present_crop_auto_scan.contains_key(&page) {
        return;
    }
    let Some(p) = info.pages.get(page) else { return };
    // The text layer's own pass frames the page as soon as it lands, so the raster is only worth rendering
    // while it is the page's sole source of ink.
    if view.session.texts.get(&page).is_some_and(|t| !t.glyphs.is_empty()) || !view.present_crop_scan_asked.insert((generation, page)) {
        return;
    }
    let inbox = std::sync::Arc::clone(&view.present_crop_scan_inbox);
    let wake = wake.clone();
    let (pw, ph) = (p.width, p.height);
    jobs.spawn(
        "present-crop-scan",
        Box::new(move || {
            let frame = measure_present_crop(bytes, config, page, pw, ph);
            inbox.lock().unwrap_or_else(|e| e.into_inner()).push((generation, page, frame));
            wake.wake();
        }),
    );
}

/// The body frame of a page measured from an analysis raster of its own pixels, in page fractions and
/// unpadded ([`super::crop::pad_present_crop`] adds the margin the text method gets from its glyph boxes).
/// `None` when the page will not render or shows no ink to frame; the caller remembers that answer too, so a
/// blank page is not re-rendered every frame.
fn measure_present_crop(bytes: std::sync::Arc<Vec<u8>>, config: pdfcraft_render::RenderConfig, page: usize, pw: f32, ph: f32) -> Option<[f32; 4]> {
    use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind, Tile};
    let long = f64::from(pw).max(f64::from(ph)).max(1.0);
    let scale = (f64::from(SCAN_SIDE) / long) as f32;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let tile = Tile {
        x: 0,
        y: 0,
        w: (f64::from(pw) * f64::from(scale)).ceil().max(1.0) as u32,
        h: (f64::from(ph) * f64::from(scale)).ceil().max(1.0) as u32,
    };
    // The page unturned, as every picture of it renders: the fractions mean the same thing here as in the
    // text layer's frame, and [`DocView::present_crop_fits`] turns them for the view.
    let mut renderer = PageRenderer::new(bytes, config.on_screen());
    let out = renderer.render(RenderRequest { page, kind: RequestKind::Pixels, tile: Some(tile), scale, tag: 0, preview: false });
    if out.error.is_some() {
        return None;
    }
    super::crop::auto_present_crop_image(&out.rgba, out.width as usize, out.height as usize)
}
