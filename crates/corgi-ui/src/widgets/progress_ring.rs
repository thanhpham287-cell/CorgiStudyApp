//! Smooth custom-painted circular `ProgressRing` for the Pomodoro timer and KPIs.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{
    epaint::PathShape, Align2, Color32, FontId, Pos2, Response, Sense, Stroke, Ui, Vec2, Widget,
};

use crate::metrics::UiMetrics;
use crate::palette::{with_alpha, Palette};

/// Number of line segments used to draw a full circle smoothly.
const FULL_CIRCLE_SEGMENTS: usize = 72;

/// Determinate circular progress ring painted directly via [`egui::Painter`].
#[must_use = "Add with `ui.add(...)`."]
pub struct ProgressRing<'a> {
    progress: f32,
    size: f32,
    stroke_width: Option<f32>,
    accent_color: Option<Color32>,
    track_color: Option<Color32>,
    center_text: Option<&'a str>,
    subtitle: Option<&'a str>,
}

impl<'a> ProgressRing<'a> {
    /// Create a progress ring with normalized progress in `0.0..=1.0`.
    pub fn new(progress: f32) -> Self {
        let clamped = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            progress: clamped,
            size: 180.0,
            stroke_width: None,
            accent_color: None,
            track_color: None,
            center_text: None,
            subtitle: None,
        }
    }

    /// Set outer ring diameter in points (default: `180.0`, minimum `24.0`).
    #[inline]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(24.0);
        self
    }

    /// Set arc stroke thickness in points (default: ~6.5% of diameter, clamped to `3.0..=14.0`).
    #[inline]
    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = Some(width.max(1.5));
        self
    }

    /// Set the active progress arc color (defaults to palette `primary`).
    #[inline]
    pub fn accent_color(mut self, color: Color32) -> Self {
        self.accent_color = Some(color);
        self
    }

    /// Override the background ring track color.
    #[inline]
    pub fn track_color(mut self, color: Color32) -> Self {
        self.track_color = Some(color);
        self
    }

    /// Set primary center text (e.g. `"25:00"`).
    #[inline]
    pub fn center_text(mut self, text: &'a str) -> Self {
        self.center_text = Some(text);
        self
    }

    /// Set muted subtitle below the center text (e.g. `"Deep Focus"`).
    #[inline]
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }
}

impl Widget for ProgressRing<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui.ctx());
        let m = UiMetrics::of(ui.ctx());

        let (rect, response) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::hover());

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let center = rect.center();
            let stroke_w = self
                .stroke_width
                .unwrap_or_else(|| (self.size * 0.065).clamp(3.0, 14.0));
            let radius = (self.size * 0.5 - stroke_w * 0.5 - 1.0).max(4.0);

            let track = self.track_color.unwrap_or_else(|| {
                with_alpha(p.border_strong, if p.is_dark { 110 } else { 95 })
            });
            let accent = self.accent_color.unwrap_or(p.primary);

            // Background full track circle.
            painter.circle_stroke(center, radius, Stroke::new(stroke_w, track));

            // Active clockwise arc starting at 12 o'clock (-PI/2).
            if self.progress > 0.0005 {
                let segments =
                    ((self.progress * FULL_CIRCLE_SEGMENTS as f32).ceil() as usize).max(2);
                let start_angle = -FRAC_PI_2;
                let sweep = self.progress * TAU;
                let mut points = Vec::with_capacity(segments + 1);
                for i in 0..=segments {
                    let t = i as f32 / segments as f32;
                    let angle = start_angle + sweep * t;
                    let (sin, cos) = angle.sin_cos();
                    points.push(Pos2::new(
                        center.x + radius * cos,
                        center.y + radius * sin,
                    ));
                }

                let start_pt = points[0];
                let end_pt = *points.last().unwrap_or(&start_pt);
                painter.add(PathShape::line(points, Stroke::new(stroke_w, accent)));

                // Smooth rounded end-caps at arc start & end.
                let cap_r = stroke_w * 0.5;
                painter.circle_filled(start_pt, cap_r, accent);
                painter.circle_filled(end_pt, cap_r, accent);
            }

            // Center text + optional subtitle.
            let has_sub = self.subtitle.is_some_and(|s| !s.is_empty());
            if let Some(main_txt) = self.center_text {
                if !main_txt.is_empty() {
                    let main_size = (self.size * 0.21).clamp(m.font_sm, m.font_2xl * 1.35);
                    let y_offset = if has_sub { -main_size * 0.26 } else { 0.0 };
                    painter.text(
                        Pos2::new(center.x, center.y + y_offset),
                        Align2::CENTER_CENTER,
                        main_txt,
                        FontId::monospace(main_size),
                        p.text_strong,
                    );
                }
            }

            if let Some(sub) = self.subtitle {
                if !sub.is_empty() {
                    let sub_size = (self.size * 0.085).clamp(m.font_xs, m.font_md);
                    let y_offset = if self.center_text.is_some_and(|s| !s.is_empty()) {
                        (self.size * 0.14).max(10.0)
                    } else {
                        0.0
                    };
                    painter.text(
                        Pos2::new(center.x, center.y + y_offset),
                        Align2::CENTER_CENTER,
                        sub,
                        FontId::proportional(sub_size),
                        p.text_muted,
                    );
                }
            }
        }

        response
    }
}
