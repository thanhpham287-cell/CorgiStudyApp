use chrono::{Duration as ChronoDuration, Local};
use corgi_core::{now_ms, PomodoroSessionKind};
use corgi_ui::{icons, with_alpha, Card, Palette, ProgressRing, UiExt, UiMetrics};
use egui::{Align2, FontId, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::state::AppState;

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // Left column: Main Pomodoro Timer Card
                show_timer_panel(&mut cols[0], state);

                // Right column: Linked task + Settings + 7-day Focus Bar Chart
                cols[1].vertical(|ui| {
                    show_linked_task_panel(ui, state);
                    ui.space_md();
                    show_focus_bar_chart(ui, state, &p, &m);
                });
            });
        });
}

fn show_timer_panel(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    Card::new()
        .heading("Đồng hồ Pomodoro")
        .subtitle("Tập trung sâu từng phiên — tự động giảm âm Lo-fi khi kết thúc")
        .accent_bar(p.primary)
        .show(ui, |ui| {
            // Mode selector pills
            ui.horizontal(|ui| {
                let modes = [
                    (PomodoroSessionKind::Work, "Tập trung"),
                    (PomodoroSessionKind::ShortBreak, "Nghỉ ngắn"),
                    (PomodoroSessionKind::LongBreak, "Nghỉ dài"),
                ];
                for (mode, label) in modes {
                    let active = state.pomodoro.mode == mode;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(m.font_sm)
                            .color(if active { p.on_primary } else { p.text })
                            .strong(),
                    )
                    .fill(if active { p.primary } else { p.surface_alt })
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm));
                    if ui.add(btn).clicked() && !active {
                        state.pomodoro.set_mode(&state.workspace.settings, mode);
                    }
                }
            });

            ui.space_lg();

            // Large ProgressRing
            let ring_color = match state.pomodoro.mode {
                PomodoroSessionKind::Work => p.primary,
                PomodoroSessionKind::ShortBreak => p.success,
                PomodoroSessionKind::LongBreak => p.info,
            };
            let formatted = state.pomodoro.formatted_remaining();
            let subtitle = state.pomodoro.mode_label();

            ui.vertical_centered(|ui| {
                ui.add(
                    ProgressRing::new(state.pomodoro.progress())
                        .size(230.0)
                        .stroke_width(12.0)
                        .accent_color(ring_color)
                        .center_text(&formatted)
                        .subtitle(subtitle),
                );

                ui.space_lg();

                // Primary control buttons
                ui.horizontal(|ui| {
                    let avail = ui.available_width();
                    let pad = ((avail - 260.0) * 0.5).max(0.0);
                    ui.add_space(pad);

                    let main_label = if state.pomodoro.running {
                        format!("{} Tạm dừng", icons::PAUSE)
                    } else {
                        format!("{} Bắt đầu", icons::PLAY)
                    };
                    let main_btn = egui::Button::new(
                        RichText::new(main_label)
                            .size(m.font_md)
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(ring_color)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm))
                    .min_size(Vec2::new(118.0, 38.0));

                    if ui.add(main_btn).clicked() {
                        if state.pomodoro.running {
                            state.pause_pomodoro();
                        } else {
                            state.start_or_resume_pomodoro();
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(format!("{} Đặt lại", icons::REFRESH))
                                .rounding(Rounding::same(m.radius_sm))
                                .min_size(Vec2::new(72.0, 38.0)),
                        )
                        .clicked()
                    {
                        state.reset_pomodoro();
                    }

                    if ui
                        .add(
                            egui::Button::new("Bỏ qua")
                                .rounding(Rounding::same(m.radius_sm))
                                .min_size(Vec2::new(62.0, 38.0)),
                        )
                        .on_hover_text("Chuyển sang phiên tiếp theo")
                        .clicked()
                    {
                        state.skip_pomodoro();
                    }
                });

                ui.space_md();
                ui.muted_label(format!(
                    "Chu kỳ hôm nay: {} phiên hoàn thành",
                    state.pomodoro.completed_work_cycles
                ));
            });

            ui.space_md();
            ui.separator();
            ui.space_sm();

            // Auto-fade Lo-fi toggle
            let mut auto_fade = state.workspace.settings.audio_presets.fade_out_on_pomodoro_end;
            if ui
                .checkbox(
                    &mut auto_fade,
                    "Tự động giảm dần (fade-out) nhạc Lo-fi khi hết giờ",
                )
                .changed()
            {
                state.workspace.settings.audio_presets.fade_out_on_pomodoro_end = auto_fade;
                state.workspace.revisions.settings =
                    state.workspace.revisions.settings.wrapping_add(1);
                let _ = state.workspace.save_settings();
            }
        });
}

fn show_linked_task_panel(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    Card::new()
        .heading("Công việc đang gắn")
        .subtitle("Liên kết Pomodoro với một công việc từ Ma trận Eisenhower")
        .accent_bar(p.secondary)
        .show(ui, |ui| {
            let current_label = state
                .pomodoro
                .linked_task_id
                .as_deref()
                .and_then(|tid| state.workspace.tasks.iter().find(|t| t.id == tid))
                .map(|t| t.title.as_str())
                .unwrap_or("Chưa gắn công việc");

            egui::ComboBox::from_id_salt("pomodoro_linked_task_combo")
                .selected_text(current_label)
                .width(ui.available_width().min(360.0))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.pomodoro.linked_task_id,
                        None,
                        "Không gắn công việc",
                    );
                    for task in &state.workspace.tasks {
                        if !task.completed {
                            let label = format!(
                                "[{}] {}",
                                task.eisenhower_quadrant.short_label(),
                                task.title
                            );
                            ui.selectable_value(
                                &mut state.pomodoro.linked_task_id,
                                Some(task.id.clone()),
                                label,
                            );
                        }
                    }
                });

            if let Some(tid) = state.pomodoro.linked_task_id.clone() {
                if let Some(task) = state.workspace.tasks.iter().find(|t| t.id == tid) {
                    ui.space_sm();
                    let pomo_text = if task.pomodoros_estimated > 0 {
                        format!(
                            "Tiến độ: {}/{} phiên Pomodoro",
                            task.pomodoros_spent, task.pomodoros_estimated
                        )
                    } else {
                        format!("Đã chạy: {} phiên Pomodoro", task.pomodoros_spent)
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(pomo_text).size(m.font_sm).color(p.text_muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let done_btn = egui::Button::new(
                                RichText::new(format!("{} Đánh dấu xong", icons::CHECK_CIRCLE))
                                    .size(m.font_sm)
                                    .color(p.on_primary),
                            )
                            .fill(p.success)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(m.radius_sm));
                            if ui.add(done_btn).clicked() {
                                if let Some(t) =
                                    state.workspace.tasks.iter_mut().find(|t| t.id == tid)
                                {
                                    t.set_completed(true, now_ms());
                                    let title = t.title.clone();
                                    state.workspace.revisions.tasks =
                                        state.workspace.revisions.tasks.wrapping_add(1);
                                    let _ = state.workspace.save_tasks();
                                    state.pomodoro.linked_task_id = None;
                                    state.toasts.success(format!("Đã hoàn thành: {title}"));
                                }
                            }
                        });
                    });
                }
            }
        });
}

fn show_focus_bar_chart(ui: &mut Ui, state: &AppState, p: &Palette, m: &UiMetrics) {
    let today = Local::now().date_naive();
    let mut days: [(chrono::NaiveDate, u64); 7] = [(today, 0); 7];
    for (i, slot) in days.iter_mut().enumerate() {
        let offset = (6 - i) as i64;
        *slot = (today - ChronoDuration::days(offset), 0);
    }

    for sess in &state.workspace.pomodoro.sessions {
        if !sess.completed || sess.kind != PomodoroSessionKind::Work {
            continue;
        }
        if let Some(dt) = chrono::DateTime::from_timestamp_millis(sess.ended_at) {
            let d = dt.with_timezone(&Local).date_naive();
            for (slot_date, mins) in &mut days {
                if *slot_date == d {
                    *mins = mins.saturating_add(u64::from(sess.duration_minutes));
                    break;
                }
            }
        }
    }

    let week_total: u64 = days.iter().map(|(_, mins)| *mins).sum();
    let max_mins = days.iter().map(|(_, mins)| *mins).max().unwrap_or(0).max(25);

    Card::new()
        .heading("Thống kê tập trung 7 ngày qua")
        .subtitle(format!(
            "Tuần này: {week_total} phút • Tổng cộng: {} phút ({} phiên)",
            state.workspace.pomodoro.total_focus_minutes,
            state.workspace.pomodoro.total_sessions
        ))
        .accent_bar(p.info)
        .show(ui, |ui| {
            let chart_height = 170.0;
            let avail_w = ui.available_width().max(200.0);
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(avail_w, chart_height), Sense::hover());

            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                let top_pad = 18.0;
                let bottom_pad = 26.0;
                let plot_top = rect.min.y + top_pad;
                let plot_bottom = rect.max.y - bottom_pad;
                let plot_h = (plot_bottom - plot_top).max(20.0);

                // Subtle horizontal baseline
                painter.line_segment(
                    [
                        Pos2::new(rect.min.x, plot_bottom),
                        Pos2::new(rect.max.x, plot_bottom),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );

                let col_w = rect.width() / 7.0;
                let bar_w = (col_w * 0.52).clamp(16.0, 44.0);

                for (i, (date, mins)) in days.iter().enumerate() {
                    let cx = rect.min.x + col_w * (i as f32 + 0.5);
                    let ratio = (*mins as f32 / max_mins as f32).clamp(0.0, 1.0);
                    let bar_h = if *mins > 0 {
                        (plot_h * ratio).max(6.0)
                    } else {
                        3.0
                    };

                    let bar_rect = Rect::from_min_max(
                        Pos2::new(cx - bar_w * 0.5, plot_bottom - bar_h),
                        Pos2::new(cx + bar_w * 0.5, plot_bottom),
                    );

                    let is_today = *date == today;
                    let bar_color = if *mins == 0 {
                        with_alpha(p.border_strong, 90)
                    } else if is_today {
                        p.primary
                    } else {
                        with_alpha(p.primary, if p.is_dark { 170 } else { 150 })
                    };

                    painter.rect_filled(bar_rect, Rounding::same(4.0), bar_color);

                    // Minutes value above bar
                    if *mins > 0 {
                        painter.text(
                            Pos2::new(cx, bar_rect.min.y - 4.0),
                            Align2::CENTER_BOTTOM,
                            format!("{mins}p"),
                            FontId::proportional(m.font_xs),
                            p.text_muted,
                        );
                    }

                    // Date label below axis (dd/mm)
                    let day_label = date.format("%d/%m").to_string();
                    painter.text(
                        Pos2::new(cx, plot_bottom + 6.0),
                        Align2::CENTER_TOP,
                        day_label,
                        FontId::proportional(m.font_xs),
                        if is_today { p.primary } else { p.text_muted },
                    );
                }
            }

            let _ = response.on_hover_text("Số phút tập trung (Pomodoro) mỗi ngày trong 7 ngày gần nhất");
        });
}
