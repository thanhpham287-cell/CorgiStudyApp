//! Soft elevated `Card` container and `StatCard` KPI widget.

use egui::{
    epaint::Shadow, Color32, Frame, InnerResponse, Margin, Response, RichText, Rounding, Sense,
    Stroke, Ui, Vec2, Widget, WidgetText,
};

use crate::metrics::UiMetrics;
use crate::palette::{with_alpha, Palette};

/// Soft elevated rounded card container for grouping related content.
#[derive(Default)]
#[must_use = "Call `.show(ui, |ui| ...)` to render the card."]
pub struct Card {
    heading: Option<WidgetText>,
    subtitle: Option<WidgetText>,
    padding: Option<Margin>,
    fill: Option<Color32>,
    border_color: Option<Color32>,
    accent_bar: Option<Color32>,
    bordered: bool,
    elevated: bool,
    rounding: Option<Rounding>,
}

impl Card {
    /// Create a card with default theme padding (`16px`), soft `12px` corners, and 1px hairline border.
    pub fn new() -> Self {
        Self {
            heading: None,
            subtitle: None,
            padding: None,
            fill: None,
            border_color: None,
            accent_bar: None,
            bordered: true,
            elevated: true,
            rounding: None,
        }
    }

    /// Optional card heading rendered at the top.
    pub fn heading(mut self, heading: impl Into<WidgetText>) -> Self {
        self.heading = Some(heading.into());
        self
    }

    /// Optional muted subtitle rendered under the heading.
    pub fn subtitle(mut self, subtitle: impl Into<WidgetText>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Override inner padding margin.
    pub fn padding(mut self, margin: impl Into<Margin>) -> Self {
        self.padding = Some(margin.into());
        self
    }

    /// Override background fill color.
    pub fn fill(mut self, fill: Color32) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Override border color.
    pub fn border_color(mut self, color: Color32) -> Self {
        self.border_color = Some(color);
        self
    }

    /// Paint a subtle colored accent stripe along the left edge of the card.
    pub fn accent_bar(mut self, color: Color32) -> Self {
        self.accent_bar = Some(color);
        self
    }

    /// Enable or disable the 1px border (default: `true`).
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Enable or disable soft elevation shadow (default: `true`).
    pub fn elevated(mut self, elevated: bool) -> Self {
        self.elevated = elevated;
        self
    }

    /// Override corner rounding.
    pub fn rounding(mut self, rounding: impl Into<Rounding>) -> Self {
        self.rounding = Some(rounding.into());
        self
    }

    /// Render the card and its body contents.
    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let p = Palette::of(ui.ctx());
        let m = UiMetrics::of(ui.ctx());

        let margin = self.padding.unwrap_or_else(|| m.card_margin());
        let rounding = self.rounding.unwrap_or_else(|| Rounding::same(m.radius_lg));
        let stroke = if self.bordered {
            Stroke::new(1.0_f32, self.border_color.unwrap_or(p.border))
        } else {
            Stroke::NONE
        };
        let shadow = if self.elevated {
            Shadow {
                offset: egui::vec2(0.0, 2.0),
                blur: 8.0,
                spread: 0.0,
                color: with_alpha(Color32::BLACK, if p.is_dark { 48 } else { 14 }),
            }
        } else {
            Shadow::NONE
        };

        let frame = Frame::none()
            .fill(self.fill.unwrap_or(p.card))
            .stroke(stroke)
            .rounding(rounding)
            .inner_margin(margin)
            .shadow(shadow);

        let accent_bar = self.accent_bar;
        let resp = frame.show(ui, |ui| {
            if let Some(h) = self.heading {
                ui.label(
                    RichText::new(h.text())
                        .size(m.font_ct)
                        .color(p.text_strong)
                        .strong(),
                );
                if let Some(sub) = self.subtitle {
                    ui.add_space(2.0);
                    ui.label(RichText::new(sub.text()).size(m.font_sm).color(p.text_muted));
                }
                ui.add_space(m.space_sm);
            } else if let Some(sub) = self.subtitle {
                ui.label(RichText::new(sub.text()).size(m.font_sm).color(p.text_muted));
                ui.add_space(m.space_sm);
            }
            add_contents(ui)
        });

        if let Some(bar_color) = accent_bar {
            let rect = resp.response.rect;
            let bar_rect = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 1.0, rect.min.y + 8.0),
                egui::pos2(rect.min.x + 4.5, rect.max.y - 8.0),
            );
            ui.painter()
                .rect_filled(bar_rect, Rounding::same(2.0), bar_color);
        }

        resp
    }
}

/// Compact dashboard KPI / summary stat card.
#[must_use = "Add with `ui.add(...)`."]
pub struct StatCard<'a> {
    title: &'a str,
    value: &'a str,
    subtitle: Option<&'a str>,
    accent: Option<Color32>,
    icon: Option<&'a str>,
    width: Option<f32>,
}

impl<'a> StatCard<'a> {
    /// Create a stat card with a title and primary metric value.
    pub fn new(title: &'a str, value: &'a str) -> Self {
        Self {
            title,
            value,
            subtitle: None,
            accent: None,
            icon: None,
            width: None,
        }
    }

    /// Set secondary descriptive subtitle (e.g. `"5 sessions today"`).
    #[inline]
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// Set the accent color for the top/left accent mark and value highlight.
    #[inline]
    pub fn accent(mut self, color: Color32) -> Self {
        self.accent = Some(color);
        self
    }

    /// Set an optional icon glyph rendered beside the title.
    #[inline]
    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Fix the minimum width of the stat card.
    #[inline]
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(80.0));
        self
    }
}

impl Widget for StatCard<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui.ctx());
        let m = UiMetrics::of(ui.ctx());
        let accent = self.accent.unwrap_or(p.primary);

        let min_w = self.width.unwrap_or(0.0);
        let frame = Frame::none()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(m.radius_lg))
            .inner_margin(Margin::symmetric(m.card_padding, 14.0));

        let inner = frame.show(ui, |ui| {
            if min_w > 0.0 {
                ui.set_min_width((min_w - m.card_padding * 2.0).max(40.0));
            }
            ui.horizontal(|ui| {
                if let Some(ic) = self.icon {
                    let dot_size = Vec2::splat(22.0);
                    let (dot_rect, _) = ui.allocate_exact_size(dot_size, Sense::hover());
                    ui.painter().rect_filled(
                        dot_rect,
                        Rounding::same(6.0),
                        with_alpha(accent, if p.is_dark { 42 } else { 30 }),
                    );
                    ui.painter().text(
                        dot_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        ic,
                        egui::FontId::proportional(m.font_sm),
                        accent,
                    );
                }
                ui.label(
                    RichText::new(self.title)
                        .size(m.font_sm)
                        .color(p.text_muted),
                );
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(self.value)
                    .size(m.font_xl)
                    .color(p.text_strong)
                    .strong(),
            );

            if let Some(sub) = self.subtitle {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.0, accent);
                    ui.label(RichText::new(sub).size(m.font_xs).color(p.text_muted));
                });
            }
        });

        inner.response
    }
}
