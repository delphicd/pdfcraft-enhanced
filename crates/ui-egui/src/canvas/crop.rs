//! The Crop tool (Acrobat: Edit ▸ Crop pages): drag a rectangle on a page to crop it to that
//! rectangle; double-click a page to open Set Page Boxes for it.

use craft::behavior::{CancelReason, Cursor, CursorIcon};
use craft::pages::ui::PlacedPage;
use craft::ui::canvas::{CanvasTool, CropShield, ToolAction, ToolContext, ToolPath, ToolPointer, paint_outside};
use craft::ui::primitives::Draw;
use craft::ui::style::DataColor;
use egui::Rect;
use pdfcraft_engine::{BoxSpec, Edit, PageBox};
use pdfcraft_render::{DocInfo, PageText};

use super::page_box_drag::{PageBoxDrag, page_under};
use crate::canvas::PageXform;

/// The smallest crop rectangle, in screen points on either side (the gesture constant of L-159).
const MIN_SIDE: f32 = 4.0;

/// A finished crop drag: the page and the rectangle in page view points [x0, y0, x1, y1].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CropResult {
    pub(crate) page: usize,
    pub(crate) view_rect: [f32; 4],
}

/// The edit that crops `done.page` to its rectangle, in user space.
pub(crate) fn crop_edit(info: &DocInfo, done: &CropResult) -> Option<Edit> {
    let page = info.pages.get(done.page)?;
    let [x0, y0, x1, y1] = done.view_rect;
    let (a, b) = (to_user(page, x0, y0), to_user(page, x1, y1));
    let rect = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
    Some(Edit::SetPageBox { pages: vec![done.page], which: PageBox::Crop, spec: BoxSpec::Rect(rect) })
}

fn to_user(page: &pdfcraft_render::PageInfo, vx: f32, vy: f32) -> [f64; 2] {
    let u = page.view_to_user(vx, vy);
    [f64::from(u[0]), f64::from(u[1])]
}

/// The Crop tool, built per pass over the placed pages.
pub(crate) struct CropTool<'a> {
    allowed: bool,
    placed: Vec<PlacedPage>,
    /// Per placed page: its unrotated view-space size.
    sizes: Vec<(usize, (f32, f32))>,
    rotation: u16,
    /// The session's drag, kept from the press to the release.
    drag: &'a mut PageBoxDrag,
    done: Option<CropResult>,
    open_boxes: Option<usize>,
}

impl<'a> CropTool<'a> {
    // PLAN: pdf-canvas-w9 asked for `CropTool::new(allowed)`; the tool needs the placed pages to know which page a press is on.
    /// A tool over `placed`, with its rectangle in `drag`; `allowed` is false when page editing is forbidden.
    pub(crate) fn new(
        allowed: bool,
        drag: &'a mut PageBoxDrag,
        placed: &[PlacedPage],
        rotation: u16,
        page_size_of: impl Fn(usize) -> (f32, f32),
    ) -> Self {
        let sizes = placed.iter().map(|p| (p.page, page_size_of(p.page))).collect();
        Self { allowed, placed: placed.to_vec(), sizes, rotation, drag, done: None, open_boxes: None }
    }

    /// The crop the last release made, once.
    pub(crate) fn take_result(&mut self) -> Option<CropResult> {
        self.done.take()
    }

    /// The page a double click asked Set Page Boxes for, once.
    pub(crate) fn take_open_boxes(&mut self) -> Option<usize> {
        self.open_boxes.take()
    }

    fn xform(&self, placed: &PlacedPage) -> Option<PageXform> {
        let size = self.sizes.iter().find(|(p, _)| *p == placed.page).map(|(_, s)| *s)?;
        Some(PageXform::of(placed, self.rotation, size))
    }
}

impl CanvasTool for CropTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) -> ToolAction {
        if !self.allowed {
            return ToolAction::Ignored;
        }
        let Some(placed) = page_under(&self.placed, pointer.pos) else { return ToolAction::Ignored };
        if pointer.clicks == 2 {
            self.open_boxes = Some(placed.page);
            return ToolAction::Done;
        }
        if self.drag.press(placed, pointer.pos) { ToolAction::Claimed } else { ToolAction::Ignored }
    }

    fn drag(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        self.drag.drag(pointer.pos);
    }

    fn release(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        self.drag.drag(pointer.pos);
        let Some((page, rect)) = self.drag.release(MIN_SIDE) else { return };
        let Some(placed) = self.placed.iter().find(|p| p.page == page) else { return };
        let Some(xf) = self.xform(placed) else { return };
        let (a, b) = (xf.screen_to_view(rect.left_top()), xf.screen_to_view(rect.right_bottom()));
        self.done = Some(CropResult { page, view_rect: [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)] });
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {
        self.drag.cancel();
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some((page, rect)) = self.drag.current() else { return };
        paint_crop_shield(draw, cx, page, rect);
        self.drag.paint(cx);
    }

    fn cursor(&self, cx: &ToolContext<'_>) -> Cursor {
        let over = cx.pointer.is_some_and(|p| page_under(&self.placed, p.pos).is_some());
        match (over, self.allowed) {
            (true, true) => Cursor::System(CursorIcon::Crosshair),
            (true, false) => Cursor::System(CursorIcon::NotAllowed),
            _ => Cursor::System(CursorIcon::Default),
        }
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Set Page Boxes dialog")
    }
}

/// The dimming of what a rectangle cuts away, shared by the Crop tool and the full screen
/// display-area pick: the page's quad with the dragged rectangle punched out of it.
fn paint_crop_shield(draw: &Draw<'_>, cx: &ToolContext<'_>, page: Rect, rect: Rect) {
    let (Some(space), Some(style)) = (cx.space(), cx.style()) else { return };
    let canvas = style.color(style.tokens.color.surface.canvas).egui();
    if let Some(fill) = CropShield::default().fill_on(&space, canvas, true) {
        let hole = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
        let quad = [page.left_top(), page.right_top(), page.right_bottom(), page.left_bottom()];
        paint_outside(draw, quad, &hole, DataColor::new(fill));
    }
}

/// Full screen ▸ choose the display area (what reading apps call trimming the white margins): drag a
/// rectangle on the page and its content then fills the screen. The answer is the area as fractions of
/// the page in view space, so it stays on the paper when the view rotates; a click that draws no area
/// stops the pick. The tool takes a press wherever it lands on a page, text included: while an area is
/// being picked, the page belongs to the pick.
pub(crate) struct PresentCropTool<'a> {
    placed: &'a [PlacedPage],
    /// Per page: its unrotated view-space size.
    sizes: &'a [(f32, f32)],
    rotation: u16,
    /// The session's drag, kept from the press to the release.
    drag: &'a mut PageBoxDrag,
    /// The area a release picked, taken once by the caller.
    picked: Option<[f32; 4]>,
    /// A release that drew no area: the caller stops picking.
    clicked: bool,
}

impl<'a> PresentCropTool<'a> {
    /// A pick over `placed` with the page sizes of `sizes`, drawn with the view's `rotation`.
    pub(crate) fn new(drag: &'a mut PageBoxDrag, placed: &'a [PlacedPage], sizes: &'a [(f32, f32)], rotation: u16) -> Self {
        Self { placed, sizes, rotation, drag, picked: None, clicked: false }
    }

    /// The area the last release picked, once.
    pub(crate) fn take_crop(&mut self) -> Option<[f32; 4]> {
        self.picked.take()
    }

    /// Whether the last release was a click that drew nothing.
    pub(crate) fn take_clicked(&mut self) -> bool {
        std::mem::take(&mut self.clicked)
    }

    fn xform(&self, placed: &PlacedPage) -> PageXform {
        PageXform::of(placed, self.rotation, self.sizes.get(placed.page).copied().unwrap_or((1.0, 1.0)))
    }
}

impl CanvasTool for PresentCropTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(placed) = page_under(self.placed, pointer.pos) else { return ToolAction::Ignored };
        if self.drag.press(placed, pointer.pos) { ToolAction::Claimed } else { ToolAction::Ignored }
    }

    fn drag(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        self.drag.drag(pointer.pos);
    }

    fn release(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        self.drag.drag(pointer.pos);
        let Some((page, rect)) = self.drag.release(MIN_SIDE) else { return };
        self.clicked = true;
        let Some(placed) = self.placed.iter().find(|p| p.page == page) else { return };
        let xf = self.xform(placed);
        if rect.width() < 8.0 || rect.height() < 8.0 {
            return;
        }
        // The mapping is affine, so the screen rectangle's two corners are the view rectangle's two.
        let (u0, v0) = xf.screen_to_norm(rect.min);
        let (u1, v1) = xf.screen_to_norm(rect.max);
        let (x0, x1) = (u0.min(u1).clamp(0.0, 1.0), u0.max(u1).clamp(0.0, 1.0));
        let (y0, y1) = (v0.min(v1).clamp(0.0, 1.0), v0.max(v1).clamp(0.0, 1.0));
        if x1 - x0 >= 0.02 && y1 - y0 >= 0.02 {
            self.picked = Some([x0, y0, x1, y1]);
            self.clicked = false;
        }
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {
        self.drag.cancel();
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some((page, rect)) = self.drag.current() else { return };
        paint_crop_shield(draw, cx, page, rect);
        self.drag.paint(cx);
    }

    fn cursor(&self, cx: &ToolContext<'_>) -> Cursor {
        let over = cx.pointer.is_some_and(|p| page_under(self.placed, p.pos).is_some());
        Cursor::System(if over { CursorIcon::Crosshair } else { CursorIcon::Default })
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the full screen display-area command")
    }
}

/// Full screen ▸ auto frame: the body text area of a page, as view-space page fractions.
///
/// Text lines are clustered by vertical adjacency. Headers and footers are the small edge
/// clusters that sit inside the page's margin bands; everything else is body, merged even across
/// a large mid-page gap (a section break must not cut the frame short). The area is padded by
/// 0.25 cm and clamped to the page. `None` when the page has no text, or the
/// body is too small to frame (a scanned page has no text layer yet — see the plan to add OCR).
pub(crate) fn auto_present_crop(text: &PageText, pw: f32, ph: f32) -> Option<[f32; 4]> {
    const PAD: f32 = 28.346457 / 4.0; // 0.25 cm, in points
    if !(pw.is_finite() && ph.is_finite()) || pw <= 0.0 || ph <= 0.0 || text.glyphs.is_empty() {
        return None;
    }
    // One box per line: the union of its glyphs' boxes (view space, y down).
    let n_lines = text.line_of.iter().copied().max().map_or(0, |m| m as usize + 1);
    let mut boxes: Vec<Option<[f32; 4]>> = vec![None; n_lines];
    for (g, &li) in text.glyphs.iter().zip(&text.line_of) {
        let Ok(l) = usize::try_from(li) else { continue };
        let Some(slot) = boxes.get_mut(l) else { continue };
        let [x0, y0, x1, y1] = g.rect;
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            continue;
        }
        *slot = Some(match *slot {
            Some([a, b, c, d]) => [a.min(x0), b.min(y0), c.max(x1), d.max(y1)],
            None => [x0, y0, x1, y1],
        });
    }
    let mut lines: Vec<[f32; 4]> = boxes.into_iter().flatten().collect();
    if lines.is_empty() {
        return None;
    }
    lines.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let mut heights: Vec<f32> = lines.iter().map(|l| (l[3] - l[1]).max(0.5)).collect();
    heights.sort_by(f32::total_cmp);
    let h_med = heights[heights.len() / 2].max(0.5);
    // A gap of more than two and a half lines, or 4% of the page, starts a new cluster.
    let gap_min = (2.5 * h_med).max(0.04 * ph);
    let mut clusters: Vec<(usize, [f32; 4])> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (mut cl, mut n) = (lines[i], 1);
        let mut j = i + 1;
        while j < lines.len() && lines[j][1] - cl[3] <= gap_min {
            cl = [cl[0].min(lines[j][0]), cl[1].min(lines[j][1]), cl[2].max(lines[j][2]), cl[3].max(lines[j][3])];
            n += 1;
            j += 1;
        }
        clusters.push((n, cl));
        i = j;
    }
    // A header or footer is a short cluster at the very top or bottom of the text, inside the
    // page's margin band (20% of its height). The body is every other cluster, unioned: a big
    // gap *between* two body runs (a section break, a displayed quote) must not cut the frame.
    let edge = |c: &[f32; 4], first: bool, last: bool| match (first, last) {
        (true, _) => c[3] <= 0.2 * ph,
        (_, true) => c[1] >= 0.8 * ph,
        (false, false) => false,
    };
    let mut body: Option<[f32; 4]> = None;
    let mut all: Option<[f32; 4]> = None;
    let add = |slot: &mut Option<[f32; 4]>, c: [f32; 4]| {
        *slot = Some(match *slot {
            Some([a, b, d, e]) => [a.min(c[0]), b.min(c[1]), d.max(c[2]), e.max(c[3])],
            None => c,
        });
    };
    for (k, (n, c)) in clusters.iter().enumerate() {
        add(&mut all, *c);
        let short = *n <= 3;
        let first = k == 0;
        let last = k + 1 == clusters.len();
        if clusters.len() > 1 && short && edge(c, first, last) {
            continue;
        }
        add(&mut body, *c);
    }
    // A page whose only text lives in the margin bands (a stub end-of-chapter page): frame it all.
    let [x0, y0, x1, y1] = body.or(all)?;
    let (fx0, fy0) = ((x0 - PAD).max(0.0) / pw, (y0 - PAD).max(0.0) / ph);
    let (fx1, fy1) = ((x1 + PAD).min(pw) / pw, (y1 + PAD).min(ph) / ph);
    ((fx1 - fx0) >= 0.02 && (fy1 - fy0) >= 0.02).then_some([fx0, fy0, fx1, fy1])
}

/// Add the 0.25 cm padding to an unpadded body frame given in page fractions, clamped to the
/// page; `None` when the padded frame is too small to show.
pub(crate) fn pad_present_crop(f: [f32; 4], pw: f32, ph: f32) -> Option<[f32; 4]> {
    const PAD: f32 = 28.346457 / 4.0; // 0.25 cm, in points
    if !(pw.is_finite() && ph.is_finite()) || pw <= 0.0 || ph <= 0.0 {
        return None;
    }
    let (fx0, fy0) = ((f[0] * pw - PAD).max(0.0) / pw, (f[1] * ph - PAD).max(0.0) / ph);
    let (fx1, fy1) = ((f[2] * pw + PAD).min(pw) / pw, (f[3] * ph + PAD).min(ph) / ph);
    ((fx1 - fx0) >= 0.02 && (fy1 - fy0) >= 0.02).then_some([fx0, fy0, fx1, fy1])
}

/// Full screen ▸ auto frame for a scanned page: the body area measured from the rendered page's
/// pixels instead of a text layer. Ink (luma below `INK`) is projected onto rows; content rows
/// cluster into bands across small blank gaps. The top and bottom bands count as a running header
/// or footer only when they are thin, inside the page's margin bands **and** separated from the
/// text by more than the page's typical line gap — position alone would eat the last text line of
/// a book that runs close to the page edge. The result is unpadded page fractions (the caller
/// knows the page size and adds the 0.25 cm via [`pad_present_crop`]). `None` when the page shows
/// no ink to frame.
pub(crate) fn auto_present_crop_image(rgba: &[u8], w: usize, h: usize) -> Option<[f32; 4]> {
    const INK: u16 = 200;
    const THETA: f32 = 0.01; // a line counts as content past 1% ink
    const GAP: f32 = 0.012; // a blank run this long (of page height) splits bands
    const EDGE: f32 = 0.10; // header/footer bands live in the outer 10%
    const BAND_MAX: f32 = 0.06; // and stay thinner than 6% of the page
    const TARGET: usize = 256; // sample the page on a grid this fine at most
    let size = w.checked_mul(h)?.checked_mul(4)?;
    if w == 0 || h == 0 || rgba.len() < size {
        return None;
    }
    let step = (w.max(h) / TARGET).max(1);
    let cols = w.div_ceil(step);
    let rows = h.div_ceil(step);
    let ink_at = |sx: usize, sy: usize| -> bool {
        let i = (sy * step * w + sx * step) * 4;
        (u16::from(rgba[i]) * 77 + u16::from(rgba[i + 1]) * 151 + u16::from(rgba[i + 2]) * 28) / 256 < INK
    };
    let mut content: Vec<bool> = Vec::with_capacity(rows);
    for sy in 0..rows {
        let cnt = (0..cols).filter(|&sx| ink_at(sx, sy)).count();
        content.push(cnt as f32 / cols as f32 > THETA);
    }
    let gap = ((GAP * rows as f32) as usize).max(2);
    let mut bands: Vec<(usize, usize)> = Vec::new();
    let mut y = 0;
    while y < rows {
        if !content[y] {
            y += 1;
            continue;
        }
        let s = y;
        let (mut e, mut blanks) = (y, 0);
        while y < rows && (content[y] || blanks < gap) {
            if content[y] {
                blanks = 0;
                e = y;
            } else {
                blanks += 1;
            }
            y += 1;
        }
        bands.push((s, e));
    }
    if bands.is_empty() {
        return None;
    }
    let thin = ((BAND_MAX * rows as f32) as usize).max(1);
    let (mut lo, mut hi) = (0usize, bands.len() - 1);
    // A band in the outer zone is only a running header or footer if the page's own rhythm says
    // so: it has to be pulled away from the text by a blank run clearly larger than the gap
    // between two ordinary lines. Thinness and position alone are not enough — a book whose body
    // runs to 92% of the page has its last text line inside the footer zone, and dropping it cut
    // a line off every such page.
    if bands.len() > 2 {
        let mut gaps: Vec<usize> = bands.windows(2).map(|pair| pair[1].0.saturating_sub(pair[0].1 + 1)).collect();
        gaps.sort_unstable();
        let typical = gaps.get(gaps.len() / 2).copied().unwrap_or(0).max(1);
        let separated = |gap: usize| gap.saturating_mul(2) > typical.saturating_mul(3);
        if let (Some(&(s, e)), Some(next)) = (bands.first(), bands.get(1))
            && (e + 1) as f32 <= EDGE * rows as f32
            && e.saturating_sub(s) < thin
            && separated(next.0.saturating_sub(e + 1))
        {
            lo = 1;
        }
        if let (Some(&(s, e)), Some(prev)) = (bands.last(), bands.get(bands.len() - 2))
            && s as f32 >= (1.0 - EDGE) * rows as f32
            && e.saturating_sub(s) < thin
            && separated(s.saturating_sub(prev.1 + 1))
        {
            hi = hi.saturating_sub(1);
        }
    }
    if lo > hi {
        // Every band sits in a margin (a stub page): measure them all.
        lo = 0;
        hi = bands.len() - 1;
    }
    let body = &bands[lo..=hi];
    let y0 = body.iter().map(|b| b.0).min().unwrap_or(0);
    let y1 = body.iter().map(|b| b.1).max().unwrap_or(rows - 1);
    let n = (y1 - y0 + 1) as f32;
    let mut cnts = vec![0u32; cols];
    for sy in y0..=y1 {
        for (sx, c) in cnts.iter_mut().enumerate() {
            if ink_at(sx, sy) {
                *c += 1;
            }
        }
    }
    let xs: Vec<usize> = cnts.iter().enumerate().filter(|(_, c)| **c as f32 / n > THETA).map(|(x, _)| x).collect();
    let (&x0, &x1) = (xs.first()?, xs.last()?);
    let fx0 = x0.saturating_mul(step) as f32 / w as f32;
    let fx1 = ((x1.saturating_mul(step)).saturating_add(1)).min(w) as f32 / w as f32;
    let fy0 = y0.saturating_mul(step) as f32 / h as f32;
    let fy1 = ((y1.saturating_mul(step)).saturating_add(1)).min(h) as f32 / h as f32;
    ((fx1 - fx0) >= 0.02 && (fy1 - fy0) >= 0.02).then_some([fx0, fy0, fx1, fy1])
}
