//! `corgi-ui` — Lightweight design system, Vietnamese font loader, themes, and widgets
//! for CorgiStudy in Pure Rust (`egui 0.29`).

pub mod icons;
pub mod metrics;
pub mod palette;
pub mod theme;
pub mod widgets;

pub use metrics::{UiExt, UiMetrics};
pub use palette::{with_alpha, Palette, ResolvedTheme, ThemeMode};
pub use theme::{
    apply_palette_to_style, apply_theme, install_fonts, install_fonts_and_theme, MONO_FONT_BYTES,
    SANS_FONT_BYTES,
};
pub use widgets::{
    days_in_month, render_markdown, Badge, BadgeTone, Card, DateBadge, MarkdownViewer,
    MiniCalendar, Modal, ProgressRing, QuadrantBadge, StatCard, Tag, TagResponse, ToastItem,
    ToastKind, ToastManager, WeekStrip,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use egui::{Context, RawInput};

    fn run_frame(ctx: &Context, input: RawInput, mut draw: impl FnMut(&Context, &mut egui::Ui)) {
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw(ctx, ui);
            });
        });
    }

    #[test]
    fn auto_theme_hours_match_18_to_06_dark_schedule() {
        for hour in 0..24 {
            let resolved = ThemeMode::Auto.resolve_at_hour(hour);
            if !(6..18).contains(&hour) {
                assert_eq!(resolved, ResolvedTheme::Dark, "hour {hour} should be Dark");
            } else {
                assert_eq!(
                    resolved,
                    ResolvedTheme::Light,
                    "hour {hour} should be Light"
                );
            }
        }
        assert_eq!(ThemeMode::Light.resolve_at_hour(22), ResolvedTheme::Light);
        assert_eq!(ThemeMode::Dark.resolve_at_hour(12), ResolvedTheme::Dark);
    }

    #[test]
    fn install_fonts_and_theme_sets_palettes_and_metrics() {
        let ctx = Context::default();

        install_fonts_and_theme(&ctx, ThemeMode::Light, 1.0);
        assert_eq!(Palette::of(&ctx), Palette::warm_paper_matcha());
        assert!(!ctx.style().visuals.dark_mode);
        assert_eq!(UiMetrics::of(&ctx).font_scale, 1.0);

        install_fonts_and_theme(&ctx, ThemeMode::Dark, 1.25);
        assert_eq!(Palette::of(&ctx), Palette::midnight_cafe());
        assert!(ctx.style().visuals.dark_mode);
        assert!((UiMetrics::of(&ctx).font_scale - 1.25).abs() < 1e-6);

        // Embedded fonts should be compact and non-empty.
        assert!(std::hint::black_box(SANS_FONT_BYTES).len() > 10_000);
        assert!(std::hint::black_box(MONO_FONT_BYTES).len() > 10_000);
        assert!(std::hint::black_box(icons::ICON_FONT_BYTES).len() > 1_000);
    }

    #[test]
    fn toast_manager_queues_and_expires() {
        let mut toasts = ToastManager::new()
            .with_max_visible(3)
            .with_default_duration(2.0);
        assert!(toasts.is_empty());

        toasts.info("One");
        toasts.success("Two");
        toasts.warning("Three");
        toasts.error("Four", Some("Detail".into()));

        // Capped at max_visible = 3.
        assert_eq!(toasts.len(), 3);

        toasts.prune_at(10.0);
        assert_eq!(toasts.len(), 3);

        // Info/Success/Warning expire at 10 + 2.0 + 0.25 = 12.25; Error has 6.0s duration.
        toasts.prune_at(13.0);
        assert_eq!(toasts.len(), 1);

        toasts.prune_at(17.0);
        assert!(toasts.is_empty());
    }

    #[test]
    fn headless_render_smoke_test_all_widgets() {
        let ctx = Context::default();
        install_fonts_and_theme(&ctx, ThemeMode::Light, 1.0);

        let mut modal_open = true;
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut visible_month = today;
        let marked = [today];
        let mut toasts = ToastManager::new();
        toasts.success("Đã lưu ghi chú tiếng Việt!");

        run_frame(&ctx, RawInput::default(), |ctx, ui| {
            ui.section_title("Học tập cùng CorgiStudy");
            ui.muted_label("Kiểm tra giao diện tiếng Việt có dấu đầy đủ: ă â đ ê ô ơ ư.");
            ui.space_sm();

            Card::new()
                .heading("Tổng quan")
                .subtitle("Hôm nay")
                .accent_bar(Palette::of(ui.ctx()).primary)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            StatCard::new("Pomodoro", "4")
                                .subtitle("100 phút")
                                .icon(icons::PLAY),
                        );
                        ui.add(
                            ProgressRing::new(0.65)
                                .size(120.0)
                                .center_text("16:15")
                                .subtitle("Tập trung"),
                        );
                        ui.add(ProgressRing::new(f32::NAN).size(64.0));
                        ui.add(ProgressRing::new(1.5).size(64.0));
                    });

                    ui.horizontal(|ui| {
                        ui.add(Badge::new("Đang học").tone(BadgeTone::Success));
                        ui.add(QuadrantBadge::new(1));
                        ui.add(QuadrantBadge::new(2).compact(true));
                        let _ = Tag::new("Giải tích").removable(true).show(ui);
                    });
                });

            ui.space_md();
            MarkdownViewer::new().show(
                ui,
                "# Ghi chú\n\n- [x] Ôn **Toán rời rạc**\n- [ ] Đọc *chương 3* với `O(n log n)`\n\n> Trích dẫn hay\n\n| Môn | Điểm |\n| --- | --- |\n| Giải tích | 9.0 |\n\n```rust\nlet x = 42;\n```\n\n[Link](https://example.com)\n",
            );

            ui.space_md();
            ui.add(DateBadge::new(today).today(true));
            let _ = WeekStrip::new(today).today(today).marked_dates(&marked).show(ui);
            let _ = MiniCalendar::new(&mut visible_month, today)
                .today(today)
                .marked_dates(&marked)
                .show(ui);

            Modal::new("quick_add", &mut modal_open)
                .heading("Thêm nhanh")
                .subtitle("Nhấn Esc để đóng")
                .footer(|ui| {
                    let _ = ui.button("Lưu");
                })
                .show(ctx, |ui| {
                    ui.label("Nội dung modal");
                });

            toasts.show(ctx);
        });
        assert!(modal_open);

        // Pressing Escape should close the modal.
        let mut esc_input = RawInput::default();
        esc_input.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        run_frame(&ctx, esc_input, |ctx, _ui| {
            Modal::new("quick_add", &mut modal_open)
                .heading("Thêm nhanh")
                .show(ctx, |ui| {
                    ui.label("Nội dung modal");
                });
        });
        assert!(!modal_open);
    }

    #[test]
    fn calendar_days_in_month_handles_leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(2026, 11), 30);
        assert_eq!(days_in_month(2026, 12), 31);
    }
}
