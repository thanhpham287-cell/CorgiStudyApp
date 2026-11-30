//! Non-blocking `ToastManager` queue with auto-expire and smooth fade-out.

use std::collections::VecDeque;
use std::time::Duration;

use egui::{
    epaint::Shadow, Align2, Area, Color32, Context, Frame, Id, Margin, Order, RichText, Rounding,
    Sense, Stroke, Vec2,
};

use crate::icons;
use crate::metrics::UiMetrics;
use crate::palette::{with_alpha, Palette};

const DEFAULT_DURATION_SECS: f64 = 4.0;
const FADE_OUT_SECS: f64 = 0.25;
const DEFAULT_MAX_VISIBLE: usize = 5;
const TOAST_WIDTH: f32 = 320.0;

/// Severity kind for a toast notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

impl ToastKind {
    fn accent(self, p: &Palette) -> Color32 {
        match self {
            ToastKind::Info => p.info,
            ToastKind::Success => p.success,
            ToastKind::Warning => p.warning,
            ToastKind::Error => p.danger,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            ToastKind::Info => icons::INFO,
            ToastKind::Success => icons::CHECK_CIRCLE,
            ToastKind::Warning => icons::WARNING,
            ToastKind::Error => icons::ERROR_CIRCLE,
        }
    }
}

/// Single toast entry in [`ToastManager`].
#[derive(Clone, Debug)]
pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub message: Option<String>,
    pub duration_secs: f64,
    /// Timestamp (`ctx.input(|i| i.time)`) when first displayed.
    pub born_at: Option<f64>,
}

/// Queue-based non-blocking toast notification manager.
#[derive(Clone, Debug)]
pub struct ToastManager {
    queue: VecDeque<ToastItem>,
    next_id: u64,
    max_visible: usize,
    default_duration_secs: f64,
}

impl Default for ToastManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastManager {
    /// Create an empty toast manager with default capacity (`5`) and duration (`4.0s`).
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            next_id: 1,
            max_visible: DEFAULT_MAX_VISIBLE,
            default_duration_secs: DEFAULT_DURATION_SECS,
        }
    }

    /// Set the maximum number of concurrently visible toasts.
    pub fn with_max_visible(mut self, max: usize) -> Self {
        self.max_visible = max.max(1);
        self
    }

    /// Set the default auto-dismiss duration in seconds.
    pub fn with_default_duration(mut self, secs: f64) -> Self {
        self.default_duration_secs = secs.max(0.5);
        self
    }

    /// Push a custom toast onto the queue and return its assigned ID.
    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: Option<String>,
        duration_secs: Option<f64>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        while self.queue.len() >= self.max_visible {
            self.queue.pop_front();
        }
        self.queue.push_back(ToastItem {
            id,
            kind,
            title: title.into(),
            message,
            duration_secs: duration_secs.unwrap_or(self.default_duration_secs).max(0.5),
            born_at: None,
        });
        id
    }

    /// Enqueue an informational toast.
    pub fn info(&mut self, title: impl Into<String>) -> u64 {
        self.push(ToastKind::Info, title, None, None)
    }

    /// Enqueue a success toast.
    pub fn success(&mut self, title: impl Into<String>) -> u64 {
        self.push(ToastKind::Success, title, None, None)
    }

    /// Enqueue a warning toast.
    pub fn warning(&mut self, title: impl Into<String>) -> u64 {
        self.push(ToastKind::Warning, title, None, None)
    }

    /// Enqueue an error toast with optional detail message.
    pub fn error(&mut self, title: impl Into<String>, detail: Option<String>) -> u64 {
        self.push(ToastKind::Error, title, detail, Some(6.0))
    }

    /// Dismiss a specific toast by ID.
    pub fn dismiss(&mut self, id: u64) {
        self.queue.retain(|t| t.id != id);
    }

    /// Remove all queued toasts.
    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Number of currently queued/visible toasts.
    #[inline]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Returns `true` when there are no active toasts.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Stamp uninitialized `born_at` times and drop expired toasts at `now` seconds.
    pub fn prune_at(&mut self, now: f64) {
        for item in &mut self.queue {
            if item.born_at.is_none() {
                item.born_at = Some(now);
            }
        }
        self.queue.retain(|item| {
            let born = item.born_at.unwrap_or(now);
            (now - born) < (item.duration_secs + FADE_OUT_SECS)
        });
    }

    /// Render active toasts in the bottom-right corner and schedule auto-expire repaints.
    pub fn show(&mut self, ctx: &Context) {
        if self.queue.is_empty() {
            return;
        }

        let now = ctx.input(|i| i.time);
        self.prune_at(now);

        if self.queue.is_empty() {
            return;
        }

        let p = Palette::of(ctx);
        let m = UiMetrics::of(ctx);

        let mut dismissed_id: Option<u64> = None;
        let mut min_next_repaint = f64::INFINITY;

        Area::new(Id::new("corgi_ui_toast_stack"))
            .order(Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(TOAST_WIDTH);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                    ui.spacing_mut().item_spacing.y = m.space_sm;

                    for item in self.queue.iter() {
                        let born = item.born_at.unwrap_or(now);
                        let elapsed = (now - born).max(0.0);

                        let alpha_f = if elapsed > item.duration_secs {
                            let t = ((elapsed - item.duration_secs) / FADE_OUT_SECS).clamp(0.0, 1.0);
                            min_next_repaint = min_next_repaint.min(0.016);
                            1.0 - t as f32
                        } else {
                            let until_fade = (item.duration_secs - elapsed).max(0.05);
                            min_next_repaint = min_next_repaint.min(until_fade);
                            1.0
                        };

                        let alpha_u8 = (alpha_f * 255.0).round() as u8;
                        let accent = with_alpha(item.kind.accent(&p), alpha_u8);
                        let fill = with_alpha(p.elevated, alpha_u8);
                        let border = with_alpha(p.border, alpha_u8);
                        let text_color = with_alpha(p.text_strong, alpha_u8);
                        let muted_color = with_alpha(p.text_muted, alpha_u8);

                        let frame = Frame::none()
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(m.radius_lg))
                            .inner_margin(Margin::symmetric(14.0, 10.0))
                            .shadow(Shadow {
                                offset: Vec2::new(0.0, 4.0),
                                blur: 14.0,
                                spread: 0.0,
                                color: with_alpha(
                                    Color32::BLACK,
                                    ((if p.is_dark { 100.0 } else { 28.0 }) * alpha_f) as u8,
                                ),
                            });

                        let resp = frame.show(ui, |ui| {
                            ui.set_width(TOAST_WIDTH - 28.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(item.kind.icon())
                                        .size(m.font_ct)
                                        .color(accent),
                                );
                                ui.vertical(|ui| {
                                    ui.set_max_width(TOAST_WIDTH - 80.0);
                                    ui.label(
                                        RichText::new(&item.title)
                                            .size(m.font_md)
                                            .color(text_color)
                                            .strong(),
                                    );
                                    if let Some(msg) = &item.message {
                                        if !msg.is_empty() {
                                            ui.label(
                                                RichText::new(msg)
                                                    .size(m.font_sm)
                                                    .color(muted_color),
                                            );
                                        }
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::TOP),
                                    |ui| {
                                        let close_btn = ui.add(
                                            egui::Label::new(
                                                RichText::new(icons::CLOSE)
                                                    .size(m.font_sm)
                                                    .color(muted_color),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        if close_btn.clicked() {
                                            dismissed_id = Some(item.id);
                                        }
                                    },
                                );
                            });
                        });

                        // Left color accent bar.
                        let r = resp.response.rect;
                        let bar = egui::Rect::from_min_max(
                            egui::pos2(r.min.x + 1.0, r.min.y + 6.0),
                            egui::pos2(r.min.x + 4.0, r.max.y - 6.0),
                        );
                        ui.painter()
                            .rect_filled(bar, Rounding::same(2.0), accent);
                    }
                });
            });

        if let Some(id) = dismissed_id {
            self.dismiss(id);
        }

        if min_next_repaint.is_finite() {
            ctx.request_repaint_after(Duration::from_secs_f64(min_next_repaint.max(0.016)));
        }
    }
}
