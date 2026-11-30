use std::time::Duration;

use corgi_core::{now_ms, EisenhowerQuadrant, PomodoroSessionKind, Task};
use corgi_ui::{icons, with_alpha, Modal, Palette, UiMetrics};
use egui::{Frame, Key, Margin, Modifiers, RichText, Rounding, Stroke, Vec2};

use crate::components;
use crate::state::{core_to_ui_theme, AppState, AppTab};
use crate::views;

pub struct CorgiApp {
    pub state: AppState,
}

impl CorgiApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut state = AppState::new();
        let ui_mode = core_to_ui_theme(state.workspace.settings.theme);
        let font_scale = (state.workspace.settings.font_size / 14.0).clamp(0.75, 1.60);
        corgi_ui::install_fonts_and_theme(&cc.egui_ctx, ui_mode, font_scale);
        state.theme_refresh_requested = false;
        Self { state }
    }
}

impl eframe::App for CorgiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Keep theme synced (handles Auto 18h-6h transitions & Settings updates cheaply).
        self.state.sync_theme(ctx);

        // Global Cmd+K / Ctrl+K shortcut for Quick Add.
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.state.quick_add.open = !self.state.quick_add.open;
            if self.state.quick_add.open {
                self.state.quick_add.focus_requested = true;
            }
        }

        // Advance timer and audio auto-advance.
        self.state.tick_pomodoro();
        if self.state.audio.state().lofi_playing {
            self.state.audio.tick();
        }

        // Event-driven 1Hz repaint: ONLY wake at 1Hz while timer or audio is active (0% idle CPU).
        if self.state.needs_1hz_repaint() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        let p = Palette::of(ctx);
        let m = UiMetrics::of(ctx);

        // Top Bar
        egui::TopBottomPanel::top("corgi_topbar")
            .frame(
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(14.0, 8.0)),
            )
            .show(ctx, |ui| {
                components::topbar::show(ui, &mut self.state);
            });

        // Left Sidebar (hidden in Zen Mode)
        if !self.state.zen_mode {
            egui::SidePanel::left("corgi_sidebar")
                .resizable(false)
                .exact_width(m.sidebar_width)
                .frame(
                    Frame::none()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .inner_margin(Margin::symmetric(10.0, 14.0)),
                )
                .show(ctx, |ui| {
                    show_sidebar(ui, &mut self.state);
                });
        }

        // Main Content Area
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(p.bg)
                    .inner_margin(Margin::same(18.0)),
            )
            .show(ctx, |ui| match self.state.active_tab {
                AppTab::Dashboard => views::dashboard::show(ui, &mut self.state),
                AppTab::Eisenhower => views::eisenhower::show(ui, &mut self.state),
                AppTab::Pomodoro => views::pomodoro::show(ui, &mut self.state),
                AppTab::DailyNotes => views::daily_notes::show(ui, &mut self.state),
                AppTab::Subjects => views::subjects::show(ui, &mut self.state),
                AppTab::Files => views::files::show(ui, &mut self.state),
                AppTab::Timetable => views::timetable::show(ui, &mut self.state),
                AppTab::Flashcards => views::flashcards::show(ui, &mut self.state),
                AppTab::Grades => views::grades::show(ui, &mut self.state),
                AppTab::Settings => views::settings::show(ui, &mut self.state),
            });

        // Global Modals
        show_quick_add_modal(ctx, &mut self.state);
        show_pomodoro_completion_modal(ctx, &mut self.state);

        // Toast notifications overlay
        self.state.toasts.show(ctx);
    }
}

fn show_sidebar(ui: &mut egui::Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    // Brand header
    ui.horizontal(|ui| {
        let dot_size = Vec2::splat(28.0);
        let (dot_rect, _) = ui.allocate_exact_size(dot_size, egui::Sense::hover());
        ui.painter()
            .rect_filled(dot_rect, Rounding::same(8.0), p.primary);
        ui.painter().text(
            dot_rect.center(),
            egui::Align2::CENTER_CENTER,
            "C",
            egui::FontId::proportional(m.font_ct),
            p.on_primary,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                RichText::new("CorgiStudy")
                    .size(m.font_ct)
                    .color(p.text_strong)
                    .strong(),
            );
            ui.label(
                RichText::new("Học tập tập trung")
                    .size(m.font_xs)
                    .color(p.text_muted),
            );
        });
    });

    ui.add_space(14.0);
    ui.separator();
    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;

            for tab in AppTab::ALL {
                let selected = state.active_tab == tab;
                let fill = if selected {
                    with_alpha(p.primary, if p.is_dark { 46 } else { 30 })
                } else {
                    egui::Color32::TRANSPARENT
                };
                let text_color = if selected { p.primary } else { p.text };

                let btn = egui::Button::new(
                    RichText::new(format!("{}  {}", tab.icon(), tab.label()))
                        .size(m.font_md)
                        .color(text_color)
                        .strong(),
                )
                .fill(fill)
                .stroke(if selected {
                    Stroke::new(1.0_f32, with_alpha(p.primary, 90))
                } else {
                    Stroke::NONE
                })
                .rounding(Rounding::same(m.radius_sm))
                .min_size(Vec2::new(ui.available_width(), 34.0));

                if ui.add(btn).clicked() {
                    state.active_tab = tab;
                }
            }
        });
}

fn show_quick_add_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.quick_add.open {
        return;
    }

    let p = Palette::of(ctx);
    let m = UiMetrics::of(ctx);
    let mut open = state.quick_add.open;
    let mut submit = false;
    let mut cancel = false;

    Modal::new("corgi_quick_add_modal", &mut open)
        .heading("Thêm nhanh công việc")
        .subtitle("Tạo công việc mới vào Ma trận Eisenhower (Cmd+K)")
        .max_width(480.0)
        .show(ctx, |ui| {
            ui.label(RichText::new("Tiêu đề").size(m.font_sm).color(p.text_muted));
            let title_resp = ui.add(
                egui::TextEdit::singleline(&mut state.quick_add.title)
                    .hint_text("Ví dụ: Ôn tập chương 4 Giải tích...")
                    .desired_width(f32::INFINITY),
            );
            if state.quick_add.focus_requested {
                title_resp.request_focus();
                state.quick_add.focus_requested = false;
            }
            if title_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                submit = true;
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new("Ghi chú ngắn (tùy chọn)")
                    .size(m.font_sm)
                    .color(p.text_muted),
            );
            ui.add(
                egui::TextEdit::multiline(&mut state.quick_add.description)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Chi tiết thêm..."),
            );

            ui.add_space(8.0);
            ui.label(
                RichText::new("Góc phần tư Eisenhower")
                    .size(m.font_sm)
                    .color(p.text_muted),
            );
            ui.horizontal_wrapped(|ui| {
                for (q, label) in [
                    (EisenhowerQuadrant::Q1, "Q1: Làm ngay"),
                    (EisenhowerQuadrant::Q2, "Q2: Lên lịch"),
                    (EisenhowerQuadrant::Q3, "Q3: Ủy thác"),
                    (EisenhowerQuadrant::Q4, "Q4: Loại bỏ"),
                ] {
                    let active = state.quick_add.quadrant == q;
                    let q_color = p.quadrant_color(q.as_number());
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(m.font_xs)
                            .color(if active { p.on_primary } else { p.text }),
                    )
                    .fill(if active { q_color } else { p.surface_alt })
                    .rounding(Rounding::same(m.radius_sm));
                    if ui.add(btn).clicked() {
                        state.quick_add.quadrant = q;
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Hạn chót (YYYY-MM-DD)")
                            .size(m.font_sm)
                            .color(p.text_muted),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.quick_add.deadline_str)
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
                        egui::DragValue::new(&mut state.quick_add.est_pomodoros)
                            .range(0..=20)
                            .suffix(" phiên"),
                    );
                });
            });

            if !state.workspace.subjects.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Môn học").size(m.font_sm).color(p.text_muted));
                let selected_label = state
                    .quick_add
                    .subject_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                    .map(|s| s.name.as_str())
                    .unwrap_or("Không gắn môn");

                egui::ComboBox::from_id_salt("quick_add_subject_combo")
                    .selected_text(selected_label)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.quick_add.subject_id, None, "Không gắn môn");
                        for subj in &state.workspace.subjects {
                            ui.selectable_value(
                                &mut state.quick_add.subject_id,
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
                        RichText::new(format!("{} Thêm công việc", icons::PLUS))
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(m.radius_sm));
                    if ui.add(save_btn).clicked() {
                        submit = true;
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

    if submit {
        let title = state.quick_add.title.trim().to_string();
        if title.is_empty() {
            state.toasts.warning("Vui lòng nhập tiêu đề công việc.");
        } else {
            let mut task = Task::new(title.clone(), state.quick_add.quadrant);
            task.description = state.quick_add.description.trim().to_string();
            task.subject_id = state.quick_add.subject_id.clone();
            task.deadline = AppState::parse_deadline_input(&state.quick_add.deadline_str);
            task.pomodoros_estimated = state.quick_add.est_pomodoros;

            state.workspace.tasks.push(task);
            state.workspace.revisions.tasks = state.workspace.revisions.tasks.wrapping_add(1);
            if let Err(err) = state.workspace.save_tasks() {
                state
                    .toasts
                    .error("Không thể lưu công việc", Some(err.to_string()));
            } else {
                state.toasts.success(format!("Đã thêm: {title}"));
            }

            state.quick_add.title.clear();
            state.quick_add.description.clear();
            state.quick_add.deadline_str.clear();
            state.quick_add.est_pomodoros = 1;
            open = false;
        }
    }

    state.quick_add.open = open;
}

fn show_pomodoro_completion_modal(ctx: &egui::Context, state: &mut AppState) {
    if !state.pomodoro.completion_modal_open {
        return;
    }

    let p = Palette::of(ctx);
    let m = UiMetrics::of(ctx);
    let mut open = state.pomodoro.completion_modal_open;

    let task_id = state.pomodoro.completed_task_id.clone();
    let task_info = task_id.as_deref().and_then(|tid| {
        state
            .workspace
            .tasks
            .iter()
            .find(|t| t.id == tid)
            .map(|t| (t.title.clone(), t.pomodoros_spent, t.pomodoros_estimated))
    });

    let mut action: Option<u8> = None;

    Modal::new("corgi_pomo_completion_modal", &mut open)
        .heading("Hoàn thành phiên Pomodoro!")
        .subtitle("Bạn muốn tiếp tục như thế nào?")
        .max_width(440.0)
        .show(ctx, |ui| {
            if let Some((title, spent, est)) = &task_info {
                Frame::none()
                    .fill(p.surface_alt)
                    .rounding(Rounding::same(m.radius_md))
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(title)
                                .size(m.font_ct)
                                .color(p.text_strong)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        let est_str = if *est > 0 {
                            format!("{spent}/{est} phiên Pomodoro")
                        } else {
                            format!("{spent} phiên Pomodoro đã thực hiện")
                        };
                        ui.label(RichText::new(est_str).size(m.font_sm).color(p.text_muted));
                    });
                ui.add_space(12.0);
            }

            ui.vertical_centered_justified(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                let complete_btn = egui::Button::new(
                    RichText::new(format!("{} Hoàn thành task", icons::CHECK_CIRCLE))
                        .size(m.font_md)
                        .color(p.on_primary)
                        .strong(),
                )
                .fill(p.success)
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(m.radius_sm))
                .min_size(Vec2::new(0.0, 36.0));
                if ui.add(complete_btn).clicked() {
                    action = Some(1);
                }

                let another_btn = egui::Button::new(
                    RichText::new(format!("{} Chạy thêm 1 phiên", icons::PLAY))
                        .size(m.font_md)
                        .color(p.on_primary)
                        .strong(),
                )
                .fill(p.primary)
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(m.radius_sm))
                .min_size(Vec2::new(0.0, 36.0));
                if ui.add(another_btn).clicked() {
                    action = Some(2);
                }

                let break_btn = egui::Button::new(
                    RichText::new("Nghỉ ngắn")
                        .size(m.font_md)
                        .color(p.text_strong),
                )
                .fill(p.surface_alt)
                .rounding(Rounding::same(m.radius_sm))
                .min_size(Vec2::new(0.0, 36.0));
                if ui.add(break_btn).clicked() {
                    action = Some(3);
                }
            });
        });

    match action {
        Some(1) => {
            if let Some(tid) = task_id {
                let completed_title = state
                    .workspace
                    .tasks
                    .iter_mut()
                    .find(|t| t.id == tid)
                    .map(|task| {
                        task.set_completed(true, now_ms());
                        task.title.clone()
                    });
                if let Some(title) = completed_title {
                    state.workspace.revisions.tasks =
                        state.workspace.revisions.tasks.wrapping_add(1);
                    let _ = state.workspace.save_tasks();
                    state.toasts.success(format!("Đã hoàn thành: {title}"));
                }
            }
            state.pomodoro.linked_task_id = None;
            state
                .pomodoro
                .set_mode(&state.workspace.settings, PomodoroSessionKind::ShortBreak);
            open = false;
        }
        Some(2) => {
            if let Some(tid) = task_id {
                state.start_pomodoro_for_task(tid);
            } else {
                state
                    .pomodoro
                    .set_mode(&state.workspace.settings, PomodoroSessionKind::Work);
                state.start_or_resume_pomodoro();
            }
            open = false;
        }
        Some(3) => {
            let cycles_target = state
                .workspace
                .settings
                .pomodoro_cycles_before_long_break
                .max(1);
            #[allow(clippy::manual_is_multiple_of)]
            let break_mode = if state.pomodoro.completed_work_cycles % cycles_target == 0 {
                PomodoroSessionKind::LongBreak
            } else {
                PomodoroSessionKind::ShortBreak
            };
            state
                .pomodoro
                .set_mode(&state.workspace.settings, break_mode);
            state.start_or_resume_pomodoro();
            open = false;
        }
        _ => {}
    }

    state.pomodoro.completion_modal_open = open;
    if !open {
        state.pomodoro.completed_task_id = None;
    }
}
