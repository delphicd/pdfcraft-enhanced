//! Preferences ▸ Interface size: how large the interface is drawn. `Auto` keeps the display's own
//! scale and adds the desktop's text scaling (GNOME's "Large Text" or text scaling factor, which
//! the desktop app reads at launch), so PdfCraft's labels match the other apps' instead of staying
//! small and showing their pixels on a 1× display. A chosen size is absolute, as PhotoCraft's
//! Interface ▸ UI Scale is: "100%" is one screen pixel per point whatever scale the display
//! reports, so a system that reports 200% on a 1080p screen doesn't make "100%" draw at 200%.
//!
//! The scale is egui's zoom factor: `pixels_per_point` grows with it, so page rasters, which are
//! rendered at `pixels_per_point` (`canvas::render_scale`), stay one texel per screen pixel.
//!
//! A size is spelled two ways that mean the same thing: the percent Preferences ▸ General offers,
//! and the interface's body height in screen pixels that Preferences ▸ Interface fonts offers,
//! because a person choosing a font thinks in points and pixels. [`BASE_BODY_PX`] is the one number
//! that converts between them.

/// The smallest and largest interface sizes, as factors.
pub const MIN: f32 = 0.5;
pub const MAX: f32 = 3.0;

/// The sizes the Preferences menu offers, in percent.
pub const PRESETS: [u16; 14] = [75, 80, 85, 90, 95, 100, 110, 115, 125, 150, 175, 200, 250, 300];

/// The height of the interface's body text at 100 %, in points: the number that turns a size in
/// pixels into a factor and back. Craft writes its `TypeRole::Body` at this height, which the test
/// below measures rather than assumes, because the pixels the card prints have to be the pixels on
/// the screen.
pub const BASE_BODY_PX: f32 = 13.0;

/// The sizes the pixel box offers: whole pixel heights a person asks for, every one inside the range
/// the interface can be drawn at.
pub const PX_PRESETS: [u32; 11] = [11, 12, 13, 14, 15, 16, 17, 18, 20, 22, 24];

/// The smallest and largest body heights the pixel box takes, from [`MIN`] and [`MAX`].
pub const PX_MIN: f32 = BASE_BODY_PX * MIN;
pub const PX_MAX: f32 = BASE_BODY_PX * MAX;

/// A factor from settings, the control channel or the system: finite and within [`MIN`]..=[`MAX`],
/// or `None`.
pub fn valid(factor: f64) -> Option<f32> {
    let factor = factor as f32;
    (factor.is_finite() && (MIN..=MAX).contains(&factor)).then_some(factor)
}

/// egui's zoom factor on a display whose own scale is `native`: the system's text scale for
/// `Auto` (`None`), or the chosen size with the display's scale divided back out.
pub fn zoom(preference: Option<f32>, system: f32, native: f32) -> f32 {
    match preference {
        None => valid(f64::from(system)).unwrap_or(1.0),
        Some(size) => size / usable(native),
    }
}

/// The size the interface is drawn at (screen pixels per point) for [`zoom`]'s arguments.
pub fn drawn(preference: Option<f32>, system: f32, native: f32) -> f32 {
    usable(native) * zoom(preference, system, native)
}

/// The display's scale, or 1.0 when egui doesn't know it (or reports nonsense).
fn usable(native: f32) -> f32 {
    if native.is_finite() && native > 0.0 { native } else { 1.0 }
}

/// `value` with a trailing `px` of any case taken off, or `None` when it doesn't spell pixels. The
/// cuts are at character boundaries: a settings file is untrusted input.
fn pixels(value: &str) -> Option<&str> {
    let last = value.chars().next_back()?;
    if !matches!(last, 'x' | 'X') {
        return None;
    }
    let rest = &value[..value.len() - last.len_utf8()];
    let second = rest.chars().next_back()?;
    if !matches!(second, 'p' | 'P') {
        return None;
    }
    Some(rest[..rest.len() - second.len_utf8()].trim())
}

/// Parse a control-channel value: `auto`, a percentage such as `125` or `125%`, or a body height in
/// pixels such as `15px` — the two spellings of the same choice, `15px` being 15 / [`BASE_BODY_PX`].
pub fn parse(value: &str) -> Result<Option<f32>, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    let (number, in_pixels) = match pixels(value) {
        Some(number) => (number, true),
        None => (value.trim_end_matches('%').trim(), false),
    };
    let amount: f64 = number
        .parse()
        .map_err(|_| format!("ui-scale must be auto, a percentage such as 125%, or a body height in pixels such as 15px, not {value}"))?;
    if in_pixels {
        return px_to_factor(amount as f32)
            .map(Some)
            .ok_or_else(|| format!("ui-scale must be between {} px and {} px", format_px(PX_MIN), format_px(PX_MAX)));
    }
    valid(amount / 100.0).map(Some).ok_or_else(|| format!("ui-scale must be between {}% and {}%", (MIN * 100.0).round(), (MAX * 100.0).round()))
}

/// The size the pixel box means: an empty box or `auto` for the default that follows the system, a
/// percentage when the text says `%`, and a bare number as pixels because pixels are the unit the
/// box is labelled with.
pub fn parse_px(value: &str) -> Result<Option<f32>, String> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    if value.ends_with('%') || pixels(value).is_some() {
        return parse(value);
    }
    let amount: f64 = value.parse().map_err(|_| format!("type a size in pixels, such as 15, or clear the box for the default, not {value}"))?;
    px_to_factor(amount as f32)
        .ok_or_else(|| format!("type a size between {} px and {} px, or clear the box for the default", format_px(PX_MIN), format_px(PX_MAX)))
        .map(Some)
}

/// The percentage a factor shows as.
pub fn percent(factor: f32) -> u32 {
    // In MIN..=MAX (every factor here went through `valid`, or is 1.0), so the cast can't overflow.
    (factor * 100.0).round().clamp(0.0, 1000.0) as u32
}

/// The factor that draws the interface body `px` screen pixels tall, or `None` for a height outside
/// the range the interface can be drawn at.
pub fn px_to_factor(px: f32) -> Option<f32> {
    valid(f64::from(px / BASE_BODY_PX))
}

/// The body height a factor draws, in screen pixels.
pub fn factor_to_px(factor: f32) -> f32 {
    factor * BASE_BODY_PX
}

/// The body height the interface is drawn at right now, in screen pixels: `Auto` (`None`) includes
/// the system's own text scaling, a chosen size does not.
pub fn body_px(preference: Option<f32>, system: f32, native: f32) -> f32 {
    factor_to_px(drawn(preference, system, native))
}

/// `px` the way the box shows it: whole heights without a decimal point, everything else to one
/// decimal. Not a number, or no height at all, is spelled empty so a caller can fall back to text.
pub fn format_px(px: f32) -> String {
    if !px.is_finite() || px <= 0.0 {
        return String::new();
    }
    let rounded = (px * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 { format!("{}", rounded as i64) } else { format!("{rounded:.1}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_a_usable_system_scale_only() {
        assert_eq!(zoom(None, 1.25, 1.0), 1.25);
        assert_eq!(drawn(None, 1.25, 2.0), 2.5, "Auto keeps the display's scale");
        for system in [f32::NAN, f32::INFINITY, -1.0, 0.0, 0.1, 40.0] {
            assert_eq!(zoom(None, system, 1.0), 1.0, "{system}");
        }
    }

    #[test]
    fn a_chosen_size_is_absolute_whatever_the_display_reports() {
        for native in [1.0, 1.25, 2.0, 3.0] {
            assert_eq!(drawn(Some(1.0), 1.25, native), 1.0, "100% on a {native}× display");
            assert_eq!(drawn(Some(1.5), 1.0, native), 1.5, "150% on a {native}× display");
        }
        assert_eq!(zoom(Some(1.0), 1.0, 2.0), 0.5);
        for native in [f32::NAN, f32::INFINITY, 0.0, -2.0] {
            assert_eq!(drawn(Some(1.25), 1.0, native), 1.25, "{native}");
        }
    }

    #[test]
    fn control_values_parse_or_say_what_is_allowed() {
        assert_eq!(parse("auto"), Ok(None));
        assert_eq!(parse(" AUTO "), Ok(None));
        assert_eq!(parse("125"), Ok(Some(1.25)));
        assert_eq!(parse("150%"), Ok(Some(1.5)));
        for bad in ["", "big", "10", "1000", "NaN", "inf", "-125"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for p in PRESETS {
            assert_eq!(parse(&p.to_string()).map(|f| f.map(percent)), Ok(Some(u32::from(p))));
        }
    }

    #[test]
    fn a_pixel_height_and_a_percentage_are_the_same_choice() {
        for px in PX_PRESETS {
            let factor = px_to_factor(px as f32).unwrap_or_else(|| panic!("{px} px is a size the box offers"));
            assert!((factor_to_px(factor) - px as f32).abs() < 0.01, "{px} px round trip");
            assert!((MIN..=MAX).contains(&factor), "{px} px is outside the range the interface takes");
        }
        assert_eq!(px_to_factor(PX_MIN), Some(MIN), "the smallest height the box takes");
        assert_eq!(px_to_factor(PX_MAX), Some(MAX), "the largest");
        for hostile in [PX_MAX + 0.1, 40.0, 1_000.0, PX_MIN - 0.1, 0.0, -13.0, f32::NAN, f32::INFINITY] {
            assert!(px_to_factor(hostile).is_none(), "{hostile}");
        }
    }

    #[test]
    fn a_chosen_pixel_height_is_absolute_whatever_the_display_reports() {
        for native in [1.0, 1.25, 2.0, 3.0] {
            for px in PX_PRESETS {
                let factor = px_to_factor(px as f32).unwrap();
                let drawn = body_px(Some(factor), 1.0, native);
                assert!((drawn - px as f32).abs() < 0.05, "{px} px on a {native}× display draws {drawn}");
            }
        }
        // Auto says what is really on screen, the system's own text scaling included.
        assert!((body_px(None, 1.25, 1.0) - 16.25).abs() < 0.01);
        assert_eq!(format_px(13.0), "13");
        assert_eq!(format_px(16.25), "16.3");
        assert_eq!(format_px(6.5), "6.5");
        for not_a_size in [f32::NAN, f32::INFINITY, 0.0, -13.0] {
            assert_eq!(format_px(not_a_size), "", "{not_a_size}");
        }
    }

    #[test]
    fn pixel_values_parse_as_well_as_percentages() {
        let fifteen = px_to_factor(15.0);
        assert_eq!(parse("15px").ok().flatten(), fifteen);
        for spelling in ["15 PX", "15Px", " 15 px ", "15.0px"] {
            assert_eq!(parse(spelling).ok().flatten(), fifteen, "{spelling}");
        }
        assert_eq!(parse("16.5px").ok().flatten(), px_to_factor(16.5));
        assert_eq!(parse("auto"), Ok(None));
        assert_eq!(parse("150%"), Ok(Some(1.5)));
        for bad in ["40px", "6px", "px", "15xpx", "bigpx", "NaNpx", "15pxpx", "🖼px"] {
            let error = parse(bad).err().unwrap_or_else(|| panic!("{bad} is not a size"));
            assert!(error.contains("px") || error.contains("pixels"), "{bad}: {error} says nothing about pixels");
        }
    }

    #[test]
    fn the_pixel_box_takes_a_bare_number_as_pixels() {
        let fifteen = px_to_factor(15.0);
        assert_eq!(parse_px("15").ok().flatten(), fifteen, "a box labelled px means pixels");
        for spelling in ["15 px", "15px", "15Px", " 15 "] {
            assert_eq!(parse_px(spelling).ok().flatten(), fifteen, "{spelling}");
        }
        assert_eq!(parse_px("150%"), parse("150%"), "a percentage still means a percentage");
        assert_eq!(parse_px(""), Ok(None));
        assert_eq!(parse_px(" auto "), Ok(None));
        for bad in ["6", "40", "big", "1e30", "NaN", "inf", "-15"] {
            assert!(parse_px(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_app_draws_at_the_system_scale_until_a_size_is_chosen() {
        // A display that reports 200% (#456: a 1080p screen whose system reports 2×), and a desktop text scale of 125%.
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 700.0)).with_pixels_per_point(2.0).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            craft::ui::testing::style::report_os_text_scale(&cc.egui_ctx, Some(1.25));
            crate::PdfCraftApp::for_unit_tests()
        });
        h.run_steps(3);
        let ctx = h.ctx.clone();
        assert_eq!(ctx.pixels_per_point(), 2.5, "Auto follows the display's scale and the system's text scale");
        h.state_mut().set_option(&ctx, "ui-scale", "100%").expect("a valid size");
        h.run_steps(3);
        assert_eq!(h.ctx.pixels_per_point(), 1.0, "100% is one screen pixel per point");
        h.state_mut().set_option(&ctx, "ui-scale", "150%").expect("a valid size");
        h.run_steps(3);
        assert_eq!(h.ctx.pixels_per_point(), 1.5);
        assert!(h.state_mut().set_option(&ctx, "ui-scale", "5000").is_err());
        // The chosen size survives a restart; a hostile one in the settings follows the system.
        let saved = h.state().settings_snapshot();
        h.state_mut().apply_settings(&saved);
        h.run_steps(3);
        assert_eq!(h.ctx.pixels_per_point(), 1.5, "the saved size is restored");
        h.state_mut().apply_settings(&crate::app::settings::import_json(r#"{"ui_scale":1e30}"#).0);
        h.run_steps(3);
        assert_eq!(h.ctx.pixels_per_point(), 2.5, "a hostile saved size is no choice");
        h.state_mut().set_option(&ctx, "ui-scale", "auto").expect("auto");
        h.run_steps(3);
        assert_eq!(h.ctx.pixels_per_point(), 2.5);
    }
}
