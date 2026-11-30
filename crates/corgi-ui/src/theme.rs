//! Embedded Vietnamese fonts and theme installation for `corgi-ui`.

use egui::{
    epaint::Shadow, Context, FontData, FontDefinitions, FontFamily, Id, Rounding, Stroke, Style,
    Visuals,
};

use crate::icons::{ICON_FONT_BYTES, ICON_FONT_KEY};
use crate::metrics::UiMetrics;
use crate::palette::{with_alpha, Palette, ResolvedTheme, ThemeMode};

/// Embedded Vietnamese-capable UI sans-serif font (`Inter-Vietnamese.ttf`, ~53.4 KB).
pub const SANS_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/Inter-Vietnamese.ttf");

/// Embedded Vietnamese-capable monospace font (`JetBrainsMono-Vietnamese.ttf`, ~83.8 KB).
pub const MONO_FONT_BYTES: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Vietnamese.ttf");

/// Font key for the embedded proportional UI font.
pub const SANS_FONT_KEY: &str = "corgi-inter";
/// Font key for the embedded monospace font.
pub const MONO_FONT_KEY: &str = "corgi-jetbrains-mono";

#[derive(Clone, Copy, PartialEq)]
struct AppliedThemeState {
    resolved: ResolvedTheme,
    font_scale: f32,
}

/// Install the embedded Vietnamese sans, monospace, and icon fonts into `ctx`.
///
/// Safe to call multiple times: tracks an internal marker in `ctx` temp data so
/// the font atlas is only populated once unless `ctx` is newly created.
pub fn install_fonts(ctx: &Context) {
    let flag_id = Id::new("corgi_ui_fonts_installed");
    let already_installed = ctx.data(|d| d.get_temp::<bool>(flag_id).unwrap_or(false));
    if already_installed {
        return;
    }

    let mut fonts = FontDefinitions::default();

    fonts
        .font_data
        .insert(SANS_FONT_KEY.to_owned(), FontData::from_static(SANS_FONT_BYTES));
    fonts
        .font_data
        .insert(MONO_FONT_KEY.to_owned(), FontData::from_static(MONO_FONT_BYTES));
    fonts
        .font_data
        .insert(ICON_FONT_KEY.to_owned(), FontData::from_static(ICON_FONT_BYTES));

    // Proportional family: Inter (Vietnamese) primary, icons fallback, mono fallback.
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, SANS_FONT_KEY.to_owned());
    prop.push(ICON_FONT_KEY.to_owned());
    prop.push(MONO_FONT_KEY.to_owned());

    // Monospace family: JetBrainsMono (Vietnamese) primary, icons fallback, sans fallback.
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.insert(0, MONO_FONT_KEY.to_owned());
    mono.push(ICON_FONT_KEY.to_owned());
    mono.push(SANS_FONT_KEY.to_owned());

    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(flag_id, true));
}

/// Install embedded fonts and apply the `corgi-ui` theme & typography scale.
///
/// - `mode`: `Light` (Warm Paper & Matcha), `Dark` (Midnight Café), or `Auto` (Dark 18:00–06:00).
/// - `font_scale`: multiplier applied to all font sizes and control heights (e.g., `1.0`).
///
/// Calling this on every frame is cheap: font atlas setup runs once, and `Style`
/// is only rewritten when the resolved theme or `font_scale` actually changes.
pub fn install_fonts_and_theme(ctx: &Context, mode: ThemeMode, font_scale: f32) {
    install_fonts(ctx);
    apply_theme(ctx, mode, font_scale);
}

/// Apply the `corgi-ui` theme palette and metrics without reinstalling fonts.
pub fn apply_theme(ctx: &Context, mode: ThemeMode, font_scale: f32) {
    let resolved = mode.resolve();
    let metrics = UiMetrics::new(font_scale);
    let desired = AppliedThemeState {
        resolved,
        font_scale: metrics.font_scale,
    };

    let state_id = Id::new("corgi_ui_applied_theme");
    let prev = ctx.data(|d| d.get_temp::<AppliedThemeState>(state_id));
    if prev == Some(desired) {
        return;
    }

    let palette = Palette::for_resolved(resolved);
    palette.store(ctx);
    metrics.store(ctx);

    let mut style = (*ctx.style()).clone();
    apply_palette_to_style(&mut style, &palette, &metrics);
    metrics.apply_to_style(&mut style);
    ctx.set_style(style);

    ctx.data_mut(|d| d.insert_temp(state_id, desired));
}

/// Map a [`Palette`] and [`UiMetrics`] onto an [`egui::Style`].
pub fn apply_palette_to_style(style: &mut Style, p: &Palette, m: &UiMetrics) {
    let mut visuals = if p.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.dark_mode = p.is_dark;
    visuals.override_text_color = Some(p.text);

    visuals.panel_fill = p.bg;
    visuals.window_fill = p.elevated;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(m.radius_lg);
    visuals.menu_rounding = Rounding::same(m.radius_md);
    visuals.extreme_bg_color = p.surface_alt;
    visuals.faint_bg_color = with_alpha(p.surface_alt, if p.is_dark { 110 } else { 140 });
    visuals.code_bg_color = p.surface_alt;

    visuals.selection.bg_fill = with_alpha(p.primary, if p.is_dark { 75 } else { 52 });
    visuals.selection.stroke = Stroke::new(1.5_f32, p.primary);
    visuals.hyperlink_color = p.primary;
    visuals.error_fg_color = p.danger;
    visuals.warn_fg_color = p.warning;
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, p.primary);

    visuals.window_shadow = Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 16.0,
        spread: 0.0,
        color: with_alpha(egui::Color32::BLACK, if p.is_dark { 110 } else { 28 }),
    };
    visuals.popup_shadow = Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: with_alpha(egui::Color32::BLACK, if p.is_dark { 96 } else { 24 }),
    };

    let r_sm = Rounding::same(m.radius_sm);

    let w = &mut visuals.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.rounding = r_sm;

    w.inactive.bg_fill = p.surface_alt;
    w.inactive.weak_bg_fill = p.surface;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.rounding = r_sm;

    w.hovered.bg_fill = p.surface_alt.lerp_to_gamma(p.primary, 0.10);
    w.hovered.weak_bg_fill = p.surface_alt;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_strong);
    w.hovered.rounding = r_sm;

    w.active.bg_fill = p.surface_alt.lerp_to_gamma(p.primary, 0.18);
    w.active.weak_bg_fill = p.surface_alt.lerp_to_gamma(p.primary, 0.18);
    w.active.bg_stroke = Stroke::new(1.5_f32, p.focus);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text_strong);
    w.active.rounding = r_sm;

    w.open.bg_fill = p.surface_alt;
    w.open.weak_bg_fill = p.surface_alt;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.focus);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.text_strong);
    w.open.rounding = r_sm;

    style.visuals = visuals;
}
