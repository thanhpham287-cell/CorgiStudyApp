use corgi_core::{
    detect_q2_promotion_suggestions, move_task_to_quadrant_number, now_ms, promote_tasks_to_q1,
    EisenhowerQuadrant, DEFAULT_URGENCY_THRESHOLD_MS,
};
use corgi_ui::{
    icons, with_alpha, Badge, BadgeTone, Modal, Palette, QuadrantBadge, UiExt, UiMetrics,
};
use egui::{
    Area, Color32, Frame, Id, Key, Margin, Order, RichText, Rounding, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};

use crate::state::AppState;

enum TaskAction {
    ToggleComplete(usize),
    StartPomodoro(String),
    Select(String),
    Edit(usize),
    Delete(String),
    MoveToQuadrant(String, EisenhowerQuadrant),
    QuickAddInQuadrant(EisenhowerQuadrant),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    // Ensure revision-cached index buckets are up to date (zero per-frame Task cloning).
    state.ensure_eisenhower_cache();

    // Keyboard shortcuts 1..4 for selected task when no text widget is focused.
    if !ui.ctx().wants_keyboard_input() {
        if let Some(selected_id) = state.eisenhower.selected_task_id.clone() {
            let target_num = ui.ctx().input(|i| {
                if i.key_pressed(Key::Num1) {
                    Some(1u8)
                } else if i.key_pressed(Key::Num2) {
                    Some(2u8)
                } else if i.key_pressed(Key::Num3) {
                    Some(3u8)
                } else if i.key_pressed(Key::Num4) {
                    Some(4u8)
                } else {
                    None
                }
            });

            if let Some(num) = target_num {
                if let Some(task) = state.workspace.tasks.iter_mut().find(|t| t.id == selected_id) {
                    if task.eisenhower_quadrant.as_number() != num
                        && move_task_to_quadrant_number(task, num, now_ms())
                    {
                        let title = task.title.clone();
                        state.workspace.revisions.tasks =
                            state.workspace.revisions.tasks.wrapping_add(1);
                        let _ = state.workspace.save_tasks();
                        state.toasts.info(format!("Đã chuyển \"{title}\" sang Q{num}"));
                        state.ensure_eisenhower_cache();
                    }
                }
            }
        }
    }

    // Header Toolbar
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        ui.add(
            egui::TextEdit::singleline(&mut state.eisenhower.search_query)
                .hint_text(format!("{} Tìm kiếm công việc...", icons::SEARCH))
                .desired_width(220.0),
        );

        // Subject filter
        let current_subj_label = state
            .eisenhower
            .filter_subject_id
            .as_deref()
            .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
            .map(|s| s.name.as_str())
            .unwrap_or("Tất cả môn học");

        egui::ComboBox::from_id_salt("eisenhower_subject_filter")
            .selected_text(current_subj_label)
            .width(160.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut state.eisenhower.filter_subject_id,
                    None,
                    "Tất cả môn học",
                );
                for subj in &state.workspace.subjects {
                    ui.selectable_value(
                        &mut state.eisenhower.filter_subject_id,
                        Some(subj.id.clone()),
                        &subj.name,
                    );
                }
            });

        ui.checkbox(&mut state.eisenhower.show_completed, "Hiện đã xong");

        let collapse_label = if state.eisenhower.collapse_q3_q4 {
            format!("{} Mở rộng Q3/Q4", icons::CHEVRON_DOWN)
        } else {
            format!("{} Thu gọn Q3/Q4", icons::CHEVRON_RIGHT)
        };
        if ui
            .button(RichText::new(collapse_label).size(m.font_sm))
            .on_hover_text("Ẩn/hiện hàng Q3 & Q4 để tập trung vào việc quan trọng")
            .clicked()
        {
            state.eisenhower.collapse_q3_q4 = !state.eisenhower.collapse_q3_q4;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_btn = egui::Button::new(
                RichText::new(format!("{} Thêm việc", icons::PLUS))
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

            if state.eisenhower.selected_task_id.is_some() {
                ui.label(
                    RichText::new("Mẹo: nhấn phím 1–4 để chuyển ô nhanh")
                        .size(m.font_xs)
                        .color(p.text_muted),
                );
            }
        });
    });

    // Re-sync cache immediately if search/filter changed in toolbar
    state.ensure_eisenhower_cache();

    ui.space_sm();

    // Auto-Urgency Banner for Q2 tasks approaching deadline
    let suggestions = detect_q2_promotion_suggestions(
        &state.workspace.tasks,
        now_ms(),
        DEFAULT_URGENCY_THRESHOLD_MS,
    );
    if !suggestions.is_empty()
        && state.eisenhower.urgency_banner_dismissed_rev != state.workspace.revisions.tasks
    {
        let mut promote_all = false;
        let mut dismiss = false;

        Frame::none()
            .fill(with_alpha(p.warning, if p.is_dark { 36 } else { 28 }))
            .stroke(Stroke::new(1.0_f32, with_alpha(p.warning, 160)))
            .rounding(Rounding::same(m.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} Có {} công việc Q2 sắp đến hạn hoặc quá hạn:",
                            icons::WARNING,
                            suggestions.len()
                        ))
                        .size(m.font_sm)
                        .color(p.text_strong)
                        .strong(),
                    );
                    let preview_titles: Vec<&str> = suggestions
                        .iter()
                        .take(2)
                        .map(|s| s.title.as_str())
                        .collect();
                    let extra = if suggestions.len() > 2 {
                        format!(" (+{})", suggestions.len() - 2)
                    } else {
                        String::new()
                    };
                    ui.label(
                        RichText::new(format!("{}{}", preview_titles.join(", "), extra))
                            .size(m.font_sm)
                            .color(p.text_muted),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(icons::CLOSE).clicked() {
                            dismiss = true;
                        }
                        let promo_btn = egui::Button::new(
                            RichText::new("Đẩy lên Q1 ngay")
                                .size(m.font_sm)
                                .color(p.on_primary)
                                .strong(),
                        )
                        .fill(p.warning)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(m.radius_sm));
                        if ui.add(promo_btn).clicked() {
                            promote_all = true;
                        }
                    });
                });
            });

        if promote_all {
            let ids: Vec<String> = suggestions.iter().map(|s| s.task_id.clone()).collect();
            let count = promote_tasks_to_q1(&mut state.workspace.tasks, &ids, now_ms());
            if count > 0 {
                state.workspace.revisions.tasks =
                    state.workspace.revisions.tasks.wrapping_add(1);
                let _ = state.workspace.save_tasks();
                state
                    .toasts
                    .success(format!("Đã đẩy {count} công việc lên Q1 (Làm ngay)."));
                state.ensure_eisenhower_cache();
            }
        } else if dismiss {
            state.eisenhower.urgency_banner_dismissed_rev = state.workspace.revisions.tasks;
        }

        ui.space_sm();
    }

    // 2x2 Matrix Layout
    let mut actions: Vec<TaskAction> = Vec::new();
    let mut new_drag_id: Option<String> = None;
    let dragged_id = state.eisenhower.dragged_task_id.clone();
    let pointer_released = ui.ctx().input(|i| i.pointer.any_released());

    let avail_h = ui.available_height();
    let top_row_h = if state.eisenhower.collapse_q3_q4 {
        (avail_h - 54.0).max(240.0)
    } else {
        ((avail_h - 12.0) * 0.54).max(220.0)
    };
    let bottom_row_h = (avail_h - top_row_h - 12.0).max(180.0);

    // Top Row: Q1 | Q2
    ui.columns(2, |cols| {
        render_quadrant(
            &mut cols[0],
            state,
            EisenhowerQuadrant::Q1,
            "Khẩn cấp & Quan trọng",
            "Làm ngay",
            top_row_h,
            dragged_id.as_deref(),
            pointer_released,
            &mut actions,
            &mut new_drag_id,
        );
        render_quadrant(
            &mut cols[1],
            state,
            EisenhowerQuadrant::Q2,
            "Quan trọng & Không gấp",
            "Lên lịch",
            top_row_h,
            dragged_id.as_deref(),
            pointer_released,
            &mut actions,
            &mut new_drag_id,
        );
    });

    ui.space_sm();

    // Bottom Row: Q3 | Q4 (collapsible)
    if state.eisenhower.collapse_q3_q4 {
        let q3_count = state.eisenhower.buckets.q3.len();
        let q4_count = state.eisenhower.buckets.q4.len();
        Frame::none()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(m.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.muted_label(format!(
                        "Hàng Q3/Q4 đang thu gọn • Q3: {q3_count} việc • Q4: {q4_count} việc"
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Mở rộng").clicked() {
                            state.eisenhower.collapse_q3_q4 = false;
                        }
                    });
                });
            });
    } else {
        ui.columns(2, |cols| {
            render_quadrant(
                &mut cols[0],
                state,
                EisenhowerQuadrant::Q3,
                "Khẩn cấp & Không quan trọng",
                "Ủy thác",
                bottom_row_h,
                dragged_id.as_deref(),
                pointer_released,
                &mut actions,
                &mut new_drag_id,
            );
            render_quadrant(
                &mut cols[1],
                state,
                EisenhowerQuadrant::Q4,
                "Không gấp & Không quan trọng",
                "Loại bỏ",
                bottom_row_h,
                dragged_id.as_deref(),
                pointer_released,
                &mut actions,
                &mut new_drag_id,
            );
        });
    }

    // Floating drag preview ghost while dragging a task card
    if let Some(ref drag_id) = state.eisenhower.dragged_task_id {
        if let Some(pointer_pos) = ui.ctx().pointer_latest_pos() {
            if let Some(task) = state.workspace.tasks.iter().find(|t| &t.id == drag_id) {
                Area::new(Id::new("eisenhower_drag_ghost"))
                    .order(Order::Tooltip)
                    .fixed_pos(pointer_pos + Vec2::new(12.0, 12.0))
                    .interactable(false)
                    .show(ui.ctx(), |ui| {
                        Frame::none()
                            .fill(p.elevated)
                            .stroke(Stroke::new(1.5_f32, p.primary))
                            .rounding(Rounding::same(m.radius_sm))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&task.title)
                                        .size(m.font_sm)
                                        .color(p.text_strong)
                                        .strong(),
                                );
                            });
                    });
            }
        }
    }

    if let Some(started_id) = new_drag_id {
        state.eisenhower.dragged_task_id = Some(started_id);
    } else if pointer_released {
        state.eisenhower.dragged_task_id = None;
    }

    // Apply collected actions safely
    for action in actions {
        match action {
            TaskAction::ToggleComplete(idx) => {
                if let Some(task) = state.workspace.tasks.get_mut(idx) {
                    task.set_completed(!task.completed, now_ms());
                    state.workspace.revisions.tasks =
                        state.workspace.revisions.tasks.wrapping_add(1);
                    let _ = state.workspace.save_tasks();
                }
            }
            TaskAction::StartPomodoro(tid) => {
                state.start_pomodoro_for_task(tid);
            }
            TaskAction::Select(tid) => {
                state.eisenhower.selected_task_id = Some(tid);
            }
            TaskAction::Edit(idx) => {
                if let Some(task) = state.workspace.tasks.get(idx) {
                    state.eisenhower.editing_task_id = Some(task.id.clone());
                    state.eisenhower.edit_title = task.title.clone();
                    state.eisenhower.edit_description = task.description.clone();
                    state.eisenhower.edit_deadline_str =
                        AppState::format_deadline_input(task.deadline);
                    state.eisenhower.edit_est_pomodoros = task.pomodoros_estimated;
                    state.eisenhower.edit_subject_id = task.subject_id.clone();
                }
            }
            TaskAction::Delete(tid) => {
                state.workspace.tasks.retain(|t| t.id != tid);
                if state.eisenhower.selected_task_id.as_deref() == Some(tid.as_str()) {
                    state.eisenhower.selected_task_id = None;
                }
                if state.pomodoro.linked_task_id.as_deref() == Some(tid.as_str()) {
                    state.pomodoro.linked_task_id = None;
                }
                state.workspace.revisions.tasks =
                    state.workspace.revisions.tasks.wrapping_add(1);
                let _ = state.workspace.save_tasks();
                state.toasts.info("Đã xóa công việc.");
            }
            TaskAction::MoveToQuadrant(tid, target_q) => {
                if let Some(task) = state.workspace.tasks.iter_mut().find(|t| t.id == tid) {
                    if task.eisenhower_quadrant != target_q {
                        task.set_quadrant(target_q, now_ms());
                        let title = task.title.clone();
                        state.workspace.revisions.tasks =
                            state.workspace.revisions.tasks.wrapping_add(1);
                        let _ = state.workspace.save_tasks();
                        state.toasts.info(format!(
                            "Đã chuyển \"{title}\" sang {}",
                            target_q.short_label()
                        ));
                    }
                }
            }
            TaskAction::QuickAddInQuadrant(q) => {
                state.quick_add.quadrant = q;
                state.quick_add.open = true;
                state.quick_add.focus_requested = true;
            }
        }
    }

    // Task Edit Modal
    show_edit_task_modal(ui.ctx(), state);
}

#[allow(clippy::too_many_arguments)]
fn render_quadrant(
    ui: &mut Ui,
    state: &AppState,
    quadrant: EisenhowerQuadrant,
    title: &str,
    subtitle: &str,
    min_height: f32,
    dragged_id: Option<&str>,
    pointer_released: bool,
    actions: &mut Vec<TaskAction>,
    new_drag_id: &mut Option<String>,
) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let q_num = quadrant.as_number();
    let q_color = p.quadrant_color(q_num);
    let indices = state.eisenhower.buckets.quadrant(quadrant);
    let active_count = indices
        .iter()
        .filter(|&&idx| !state.workspace.tasks[idx].completed)
        .count();

    let mut is_drop_hovered = false;
    if dragged_id.is_some() {
        if let Some(pos) = ui.ctx().pointer_latest_pos() {
            let approx_rect = egui::Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(ui.available_width(), min_height),
            );
            is_drop_hovered = approx_rect.contains(pos);
        }
    }

    let frame = Frame::none()
        .fill(if is_drop_hovered {
            with_alpha(q_color, if p.is_dark { 32 } else { 22 })
        } else {
            p.card
        })
        .stroke(Stroke::new(
            if is_drop_hovered { 2.0_f32 } else { 1.0_f32 },
            if is_drop_hovered { q_color } else { p.border },
        ))
        .rounding(Rounding::same(m.radius_lg))
        .inner_margin(Margin::same(12.0));

    let resp = frame.show(ui, |ui| {
        ui.set_min_height((min_height - 24.0).max(140.0));
        ui.set_width(ui.available_width());

        // Quadrant Header
        ui.horizontal(|ui| {
            ui.add(QuadrantBadge::new(q_num).compact(true));
            ui.label(
                RichText::new(title)
                    .size(m.font_md)
                    .color(p.text_strong)
                    .strong(),
            );
            let active_count_str = active_count.to_string();
            ui.add(Badge::new(&active_count_str).tone(BadgeTone::Neutral));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(icons::PLUS)
                    .on_hover_text(format!("Thêm việc vào {}", quadrant.short_label()))
                    .clicked()
                {
                    actions.push(TaskAction::QuickAddInQuadrant(quadrant));
                }
                ui.label(RichText::new(subtitle).size(m.font_xs).color(p.text_muted));
            });
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Task list inside quadrant (scrollable)
        let list_h = (min_height - 76.0).max(90.0);
        ScrollArea::vertical()
            .id_salt(("eisenhower_scroll", q_num))
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if indices.is_empty() {
                    ui.muted_label("Kéo thả công việc vào đây hoặc nhấn + để thêm.");
                } else {
                    for &task_idx in indices {
                        render_task_card(
                            ui,
                            state,
                            task_idx,
                            q_color,
                            actions,
                            new_drag_id,
                        );
                        ui.add_space(6.0);
                    }
                }
            });
    });

    // Drop target handling on pointer release
    if let Some(drag_task_id) = dragged_id {
        if pointer_released {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                if resp.response.rect.contains(pos) {
                    actions.push(TaskAction::MoveToQuadrant(
                        drag_task_id.to_string(),
                        quadrant,
                    ));
                }
            }
        }
    }
}

fn render_task_card(
    ui: &mut Ui,
    state: &AppState,
    task_idx: usize,
    q_color: Color32,
    actions: &mut Vec<TaskAction>,
    new_drag_id: &mut Option<String>,
) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let task = &state.workspace.tasks[task_idx];

    let is_selected = state.eisenhower.selected_task_id.as_deref() == Some(task.id.as_str());
    let is_active_pomo =
        state.pomodoro.linked_task_id.as_deref() == Some(task.id.as_str()) && state.pomodoro.running;

    let fill = if task.completed {
        with_alpha(p.surface_alt, if p.is_dark { 110 } else { 150 })
    } else if is_active_pomo {
        with_alpha(p.primary, if p.is_dark { 38 } else { 24 })
    } else {
        p.surface_alt
    };

    let stroke = if is_selected {
        Stroke::new(1.5_f32, q_color)
    } else if is_active_pomo {
        Stroke::new(1.2_f32, p.primary)
    } else {
        Stroke::new(1.0_f32, p.border)
    };

    let card_resp = Frame::none()
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(m.radius_sm))
        .inner_margin(Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut done = task.completed;
                if ui.checkbox(&mut done, "").changed() {
                    actions.push(TaskAction::ToggleComplete(task_idx));
                }

                ui.vertical(|ui| {
                    let mut title_rt = RichText::new(&task.title)
                        .size(m.font_md)
                        .color(if task.completed {
                            p.text_faint
                        } else {
                            p.text_strong
                        });
                    if task.completed {
                        title_rt = title_rt.strikethrough();
                    }
                    let title_resp =
                        ui.add(egui::Label::new(title_rt).sense(Sense::click_and_drag()));
                    if title_resp.clicked() {
                        actions.push(TaskAction::Select(task.id.clone()));
                    }
                    if title_resp.drag_started() {
                        *new_drag_id = Some(task.id.clone());
                        actions.push(TaskAction::Select(task.id.clone()));
                    }

                    // Metadata chips row (subject, deadline, pomodoros)
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if let Some(ref sid) = task.subject_id {
                            if let Some(subj) =
                                state.workspace.subjects.iter().find(|s| &s.id == sid)
                            {
                                ui.add(Badge::new(&subj.name).tone(BadgeTone::Info));
                            }
                        }

                        if let Some(dl) = task.deadline {
                            let dl_str = AppState::format_deadline_input(Some(dl));
                            let overdue = !task.completed && dl < now_ms();
                            let tone = if overdue {
                                BadgeTone::Danger
                            } else {
                                BadgeTone::Warning
                            };
                            let dl_badge = format!("Hạn: {dl_str}");
                            ui.add(Badge::new(&dl_badge).tone(tone));
                        }

                        if task.pomodoros_spent > 0 || task.pomodoros_estimated > 0 {
                            let pomo_label = if task.pomodoros_estimated > 0 {
                                format!(
                                    "{}/{} Pomo",
                                    task.pomodoros_spent, task.pomodoros_estimated
                                )
                            } else {
                                format!("{} Pomo", task.pomodoros_spent)
                            };
                            ui.add(Badge::new(&pomo_label).tone(BadgeTone::Primary));
                        }
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if ui
                        .small_button(icons::TRASH)
                        .on_hover_text("Xóa công việc")
                        .clicked()
                    {
                        actions.push(TaskAction::Delete(task.id.clone()));
                    }

                    if ui
                        .small_button(icons::EDIT)
                        .on_hover_text("Chỉnh sửa công việc")
                        .clicked()
                    {
                        actions.push(TaskAction::Edit(task_idx));
                    }

                    // One-click Pomodoro Play button on every task card
                    let play_btn = egui::Button::new(
                        RichText::new(icons::PLAY)
                            .size(13.0)
                            .color(p.on_primary),
                    )
                    .fill(if is_active_pomo { p.success } else { p.primary })
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(6.0));
                    if ui
                        .add(play_btn)
                        .on_hover_text("Bắt đầu Pomodoro cho việc này")
                        .clicked()
                    {
                        actions.push(TaskAction::StartPomodoro(task.id.clone()));
                    }
                });
            });
        })
        .response;

    let interact = card_resp.interact(Sense::click_and_drag());
    if interact.clicked() {
        actions.push(TaskAction::Select(task.id.clone()));
    }
    if interact.drag_started() {
        *new_drag_id = Some(task.id.clone());
        actions.push(TaskAction::Select(task.id.clone()));
    }
}

fn show_edit_task_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some(edit_id) = state.eisenhower.editing_task_id.clone() else {
        return;
    };

    let p = Palette::of(ctx);
    let m = UiMetrics::of(ctx);
    let mut open = true;
    let mut save = false;
    let mut cancel = false;

    Modal::new("corgi_edit_task_modal", &mut open)
        .heading("Chỉnh sửa công việc")
        .max_width(460.0)
        .show(ctx, |ui| {
            ui.label(RichText::new("Tiêu đề").size(m.font_sm).color(p.text_muted));
            ui.add(
                egui::TextEdit::singleline(&mut state.eisenhower.edit_title)
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(8.0);
            ui.label(RichText::new("Mô tả").size(m.font_sm).color(p.text_muted));
            ui.add(
                egui::TextEdit::multiline(&mut state.eisenhower.edit_description)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Hạn chót (YYYY-MM-DD)")
                            .size(m.font_sm)
                            .color(p.text_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.eisenhower.edit_deadline_str)
                            .hint_text("2026-12-15")
                            .desired_width(140.0),
                    );
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Dự kiến Pomodoro")
                            .size(m.font_sm)
                            .color(p.text_muted),
                    );
                    ui.add(
                        egui::DragValue::new(&mut state.eisenhower.edit_est_pomodoros)
                            .range(0..=20)
                            .suffix(" phiên"),
                    );
                });
            });

            if !state.workspace.subjects.is_empty() {
                ui.add_space(8.0);
                let subj_name = state
                    .eisenhower
                    .edit_subject_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                    .map(|s| s.name.as_str())
                    .unwrap_or("Không gắn môn");
                egui::ComboBox::from_id_salt("edit_task_subject_combo")
                    .selected_text(subj_name)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.eisenhower.edit_subject_id,
                            None,
                            "Không gắn môn",
                        );
                        for subj in &state.workspace.subjects {
                            ui.selectable_value(
                                &mut state.eisenhower.edit_subject_id,
                                Some(subj.id.clone()),
                                &subj.name,
                            );
                        }
                    });
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save_btn = egui::Button::new(
                        RichText::new(format!("{} Lưu thay đổi", icons::SAVE))
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm));
                    if ui.add(save_btn).clicked() {
                        save = true;
                    }
                    if ui.button("Hủy").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if cancel {
        open = false;
    }

    if save {
        let title = state.eisenhower.edit_title.trim().to_string();
        if !title.is_empty() {
            if let Some(task) = state.workspace.tasks.iter_mut().find(|t| t.id == edit_id) {
                task.title = title;
                task.description = state.eisenhower.edit_description.trim().to_string();
                task.deadline = AppState::parse_deadline_input(&state.eisenhower.edit_deadline_str);
                task.pomodoros_estimated = state.eisenhower.edit_est_pomodoros;
                task.subject_id = state.eisenhower.edit_subject_id.clone();
                task.updated_at = Some(now_ms());
                state.workspace.revisions.tasks =
                    state.workspace.revisions.tasks.wrapping_add(1);
                let _ = state.workspace.save_tasks();
                state.toasts.success("Đã lưu công việc.");
            }
            open = false;
        } else {
            state.toasts.warning("Tiêu đề không được để trống.");
        }
    }

    if !open {
        state.eisenhower.editing_task_id = None;
    }
}
