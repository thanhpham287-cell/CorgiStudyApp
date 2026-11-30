use chrono::{Local, Timelike};
use corgi_core::{
    now_ms, summarize_due, EisenhowerQuadrant, PomodoroSessionKind, StickyNote,
};
use corgi_ui::{
    icons, with_alpha, Card, Palette, QuadrantBadge, StatCard, UiExt, UiMetrics,
};
use egui::{Color32, Frame, Margin, RichText, Rounding, ScrollArea, Stroke, Ui};

use crate::state::{AppState, AppTab};

const STICKY_COLORS: [&str; 4] = ["#FEF08A", "#BFDBFE", "#BBF7D0", "#FBCFE8"];

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Greeting Header
            let now = Local::now();
            let greeting = match now.hour() {
                5..=10 => "Chào buổi sáng",
                11..=13 => "Chào buổi trưa",
                14..=17 => "Chào buổi chiều",
                _ => "Chào buổi tối",
            };
            let date_str = now.format("%d/%m/%Y").to_string();

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("{greeting}!"))
                            .size(m.font_xl)
                            .color(p.text_strong)
                            .strong(),
                    );
                    ui.muted_label(format!(
                        "Hôm nay là ngày {date_str} • Chúc bạn có một buổi học thật tập trung."
                    ));
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let add_btn = egui::Button::new(
                        RichText::new(format!("{} Thêm công việc", icons::PLUS))
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm));
                    if ui.add(add_btn).clicked() {
                        state.quick_add.open = true;
                        state.quick_add.focus_requested = true;
                    }
                });
            });

            ui.space_lg();

            // KPI StatCard Row
            let q1_active = state
                .workspace
                .tasks
                .iter()
                .filter(|t| !t.completed && t.eisenhower_quadrant == EisenhowerQuadrant::Q1)
                .count();
            let q2_active = state
                .workspace
                .tasks
                .iter()
                .filter(|t| !t.completed && t.eisenhower_quadrant == EisenhowerQuadrant::Q2)
                .count();
            let q1_q2_total = q1_active + q2_active;

            let today_date = now.date_naive();
            let today_focus_mins: u64 = state
                .workspace
                .pomodoro
                .sessions
                .iter()
                .filter(|s| s.completed && s.kind == PomodoroSessionKind::Work)
                .filter(|s| {
                    chrono::DateTime::from_timestamp_millis(s.ended_at)
                        .map(|dt| dt.with_timezone(&Local).date_naive() == today_date)
                        .unwrap_or(false)
                })
                .map(|s| u64::from(s.duration_minutes))
                .sum();
            let focus_hours_str = if today_focus_mins >= 60 {
                format!("{:.1} giờ", today_focus_mins as f64 / 60.0)
            } else {
                format!("{today_focus_mins} phút")
            };

            let due_summary = summarize_due(&state.workspace.flashcards, now_ms());
            let subjects_count = state.workspace.subjects.len();

            let q1_q2_val = q1_q2_total.to_string();
            let q1_q2_sub = format!("Q1: {q1_active} • Q2: {q2_active}");
            let focus_sub = format!("Tổng cộng {} phiên", state.workspace.pomodoro.total_sessions);
            let due_val = due_summary.due_now.to_string();
            let due_sub = format!("Tổng {} thẻ", due_summary.total);
            let subj_val = subjects_count.to_string();

            ui.columns(4, |cols| {
                let w = cols[0].available_width();
                cols[0].add(
                    StatCard::new("Việc ưu tiên (Q1/Q2)", &q1_q2_val)
                        .subtitle(&q1_q2_sub)
                        .icon(icons::CHECK_CIRCLE)
                        .accent(p.q1_urgent_important)
                        .width(w),
                );
                let w1 = cols[1].available_width();
                cols[1].add(
                    StatCard::new("Tập trung hôm nay", &focus_hours_str)
                        .subtitle(&focus_sub)
                        .icon(icons::PLAY)
                        .accent(p.primary)
                        .width(w1),
                );
                let w2 = cols[2].available_width();
                cols[2].add(
                    StatCard::new("Flashcard cần ôn", &due_val)
                        .subtitle(&due_sub)
                        .icon(icons::COPY)
                        .accent(p.secondary)
                        .width(w2),
                );
                let w3 = cols[3].available_width();
                cols[3].add(
                    StatCard::new("Môn học", &subj_val)
                        .subtitle("Thư viện 7 thư mục")
                        .icon(icons::FOLDER_OPEN)
                        .accent(p.info)
                        .width(w3),
                );
            });

            ui.space_lg();

            // Two-column main content: Today's Focus (left) + Sticky Notes (right)
            ui.columns(2, |cols| {
                show_todays_focus(&mut cols[0], state);
                show_sticky_notes(&mut cols[1], state);
            });
        });
}

fn show_todays_focus(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    Card::new()
        .heading("Tập trung hôm nay")
        .subtitle("Các công việc Q1 & Q2 chưa hoàn thành")
        .accent_bar(p.primary)
        .show(ui, |ui| {
            state.ensure_eisenhower_cache();

            let mut preview_indices: Vec<usize> = Vec::new();
            for &idx in &state.eisenhower.buckets.q1 {
                if !state.workspace.tasks[idx].completed && preview_indices.len() < 8 {
                    preview_indices.push(idx);
                }
            }
            for &idx in &state.eisenhower.buckets.q2 {
                if !state.workspace.tasks[idx].completed && preview_indices.len() < 8 {
                    preview_indices.push(idx);
                }
            }

            let mut toggle_complete_idx: Option<usize> = None;
            let mut start_pomo_id: Option<String> = None;

            if preview_indices.is_empty() {
                ui.space_sm();
                ui.muted_label("Tuyệt vời! Bạn chưa có việc Q1/Q2 nào tồn đọng.");
                ui.space_sm();
            } else {
                for idx in preview_indices {
                    let task = &state.workspace.tasks[idx];
                    let q_num = task.eisenhower_quadrant.as_number();
                    let is_active_pomo = state.pomodoro.linked_task_id.as_deref()
                        == Some(task.id.as_str())
                        && state.pomodoro.running;

                    Frame::none()
                        .fill(if is_active_pomo {
                            with_alpha(p.primary, if p.is_dark { 36 } else { 22 })
                        } else {
                            p.surface_alt
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_active_pomo { p.primary } else { p.border },
                        ))
                        .rounding(Rounding::same(m.radius_sm))
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mut done = task.completed;
                                if ui.checkbox(&mut done, "").changed() {
                                    toggle_complete_idx = Some(idx);
                                }

                                ui.add(QuadrantBadge::new(q_num).compact(true));

                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&task.title)
                                            .size(m.font_md)
                                            .color(p.text_strong),
                                    );
                                    if task.pomodoros_spent > 0 || task.pomodoros_estimated > 0 {
                                        let pomo_txt = if task.pomodoros_estimated > 0 {
                                            format!(
                                                "{}/{} Pomodoro",
                                                task.pomodoros_spent, task.pomodoros_estimated
                                            )
                                        } else {
                                            format!("{} Pomodoro", task.pomodoros_spent)
                                        };
                                        ui.label(
                                            RichText::new(pomo_txt)
                                                .size(m.font_xs)
                                                .color(p.text_muted),
                                        );
                                    }
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let play_btn = egui::Button::new(
                                            RichText::new(icons::PLAY)
                                                .size(13.0)
                                                .color(p.on_primary),
                                        )
                                        .fill(p.primary)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(6.0));
                                        if ui
                                            .add(play_btn)
                                            .on_hover_text("Bắt đầu Pomodoro cho việc này")
                                            .clicked()
                                        {
                                            start_pomo_id = Some(task.id.clone());
                                        }
                                    },
                                );
                            });
                        });
                    ui.space_xs();
                }
            }

            if let Some(idx) = toggle_complete_idx {
                if let Some(task) = state.workspace.tasks.get_mut(idx) {
                    task.set_completed(!task.completed, now_ms());
                    state.workspace.revisions.tasks =
                        state.workspace.revisions.tasks.wrapping_add(1);
                    let _ = state.workspace.save_tasks();
                    state.toasts.success("Đã cập nhật trạng thái công việc.");
                }
            }
            if let Some(tid) = start_pomo_id {
                state.start_pomodoro_for_task(tid);
            }

            ui.space_sm();
            ui.horizontal(|ui| {
                if ui
                    .button(format!("Mở Ma trận Eisenhower {}", icons::ARROW_RIGHT_SYM))
                    .clicked()
                {
                    state.active_tab = AppTab::Eisenhower;
                }
                if ui.button("Mở Pomodoro").clicked() {
                    state.active_tab = AppTab::Pomodoro;
                }
            });
        });
}

fn show_sticky_notes(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    Card::new()
        .heading("Ghi chú nhanh (Sticky Notes)")
        .subtitle("Lưu nhanh ý tưởng, công thức hoặc lời nhắc")
        .accent_bar(p.secondary)
        .show(ui, |ui| {
            // Draft / Edit form
            let is_editing = state.editing_sticky_id.is_some();
            ui.add(
                egui::TextEdit::singleline(&mut state.sticky_draft_title)
                    .hint_text("Tiêu đề ghi chú...")
                    .desired_width(f32::INFINITY),
            );
            ui.space_xs();
            ui.add(
                egui::TextEdit::multiline(&mut state.sticky_draft_content)
                    .desired_rows(2)
                    .hint_text("Nội dung ghi chú...")
                    .desired_width(f32::INFINITY),
            );
            ui.space_xs();

            ui.horizontal(|ui| {
                for hex in STICKY_COLORS {
                    let c = parse_hex_color(hex).unwrap_or(p.secondary);
                    let selected = state.sticky_draft_color.eq_ignore_ascii_case(hex);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                    ui.painter().circle_filled(rect.center(), 8.0, c);
                    if selected {
                        ui.painter().circle_stroke(
                            rect.center(),
                            9.5,
                            Stroke::new(2.0_f32, p.text_strong),
                        );
                    }
                    if resp.clicked() {
                        state.sticky_draft_color = hex.to_string();
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save_label = if is_editing {
                        format!("{} Cập nhật", icons::SAVE)
                    } else {
                        format!("{} Thêm", icons::PLUS)
                    };
                    let btn = egui::Button::new(
                        RichText::new(save_label)
                            .size(m.font_sm)
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm));

                    if ui.add(btn).clicked() {
                        let title = state.sticky_draft_title.trim().to_string();
                        let content = state.sticky_draft_content.trim().to_string();
                        if title.is_empty() && content.is_empty() {
                            state.toasts.warning("Vui lòng nhập nội dung ghi chú.");
                        } else if let Some(edit_id) = state.editing_sticky_id.take() {
                            if let Some(note) =
                                state.workspace.sticky_notes.iter_mut().find(|n| n.id == edit_id)
                            {
                                note.title = title;
                                note.content = content;
                                note.color = state.sticky_draft_color.clone();
                                note.updated_at = now_ms();
                            }
                            state.workspace.revisions.sticky_notes =
                                state.workspace.revisions.sticky_notes.wrapping_add(1);
                            let _ = state.workspace.save_sticky_notes();
                            state.sticky_draft_title.clear();
                            state.sticky_draft_content.clear();
                            state.toasts.success("Đã cập nhật ghi chú nhanh.");
                        } else {
                            let mut note = StickyNote::new(title, content);
                            note.color = state.sticky_draft_color.clone();
                            state.workspace.sticky_notes.insert(0, note);
                            state.workspace.revisions.sticky_notes =
                                state.workspace.revisions.sticky_notes.wrapping_add(1);
                            let _ = state.workspace.save_sticky_notes();
                            state.sticky_draft_title.clear();
                            state.sticky_draft_content.clear();
                            state.toasts.success("Đã thêm ghi chú nhanh.");
                        }
                    }

                    if is_editing && ui.button("Hủy").clicked() {
                        state.editing_sticky_id = None;
                        state.sticky_draft_title.clear();
                        state.sticky_draft_content.clear();
                    }
                });
            });

            ui.space_md();
            ui.separator();
            ui.space_sm();

            // Sticky Notes list
            let mut delete_id: Option<String> = None;
            let mut edit_note: Option<(String, String, String, String)> = None;

            if state.workspace.sticky_notes.is_empty() {
                ui.muted_label("Chưa có ghi chú nhanh nào.");
            } else {
                for note in &state.workspace.sticky_notes {
                    let accent = parse_hex_color(&note.color).unwrap_or(p.secondary);
                    let card_fill = if p.is_dark {
                        with_alpha(accent, 28)
                    } else {
                        with_alpha(accent, 90)
                    };
                    Frame::none()
                        .fill(card_fill)
                        .stroke(Stroke::new(1.0_f32, with_alpha(accent, 140)))
                        .rounding(Rounding::same(m.radius_sm))
                        .inner_margin(Margin::symmetric(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if !note.title.is_empty() {
                                    ui.label(
                                        RichText::new(&note.title)
                                            .size(m.font_md)
                                            .color(p.text_strong)
                                            .strong(),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button(icons::TRASH)
                                            .on_hover_text("Xóa ghi chú")
                                            .clicked()
                                        {
                                            delete_id = Some(note.id.clone());
                                        }
                                        if ui
                                            .small_button(icons::EDIT)
                                            .on_hover_text("Sửa ghi chú")
                                            .clicked()
                                        {
                                            edit_note = Some((
                                                note.id.clone(),
                                                note.title.clone(),
                                                note.content.clone(),
                                                note.color.clone(),
                                            ));
                                        }
                                    },
                                );
                            });
                            if !note.content.is_empty() {
                                ui.label(
                                    RichText::new(&note.content)
                                        .size(m.font_sm)
                                        .color(p.text),
                                );
                            }
                        });
                    ui.space_xs();
                }
            }

            if let Some((id, title, content, color)) = edit_note {
                state.editing_sticky_id = Some(id);
                state.sticky_draft_title = title;
                state.sticky_draft_content = content;
                state.sticky_draft_color = color;
            }
            if let Some(id) = delete_id {
                state.workspace.sticky_notes.retain(|n| n.id != id);
                state.workspace.revisions.sticky_notes =
                    state.workspace.revisions.sticky_notes.wrapping_add(1);
                let _ = state.workspace.save_sticky_notes();
                state.toasts.info("Đã xóa ghi chú nhanh.");
            }
        });
}

fn parse_hex_color(hex: &str) -> Option<Color32> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}
