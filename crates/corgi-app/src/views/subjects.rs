//! Subject manager view: create subjects (with 7 standard Library subfolders),
//! edit/delete metadata, and quick-jump to a subject's Files, Notes, or Grades.

use corgi_core::{now_ms, STANDARD_LIBRARY_SUBFOLDERS};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, Modal, Palette, StatCard, Tag, UiExt, UiMetrics,
};
use egui::{Color32, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};

use crate::state::{AppState, AppTab};
use crate::views::study_state::{
    parse_hex_color, subject_icon_glyph, subfolder_display_name, NotesSubTab,
    SUBJECT_COLOR_PRESETS, SUBJECT_ICON_PRESETS,
};

#[derive(Clone)]
enum SubjectAction {
    StartEdit(String),
    AskDelete(String),
    JumpFiles(String),
    JumpNotes(String),
    JumpGrades(String),
    JumpFlashcards(String),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    ui.horizontal(|ui| {
        ui.section_title("Quản lý Môn học");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                TextEdit::singleline(&mut state.study.subjects.search_query)
                    .hint_text(format!("{} Tìm tên môn hoặc học kỳ...", icons::SEARCH))
                    .desired_width(240.0),
            );
        });
    });
    ui.space_sm();

    // Summary StatCards
    let total_subjects = state.workspace.subjects.len().to_string();
    let total_files = state.workspace.files.len().to_string();
    let total_subj_notes = state
        .workspace
        .notes_index
        .iter()
        .filter(|n| n.date.is_none())
        .count()
        .to_string();

    let mut distinct_semesters: Vec<String> = state
        .workspace
        .subjects
        .iter()
        .filter_map(|s| s.semester.as_ref())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    distinct_semesters.sort();
    distinct_semesters.dedup();
    let sem_count = distinct_semesters.len().to_string();

    ui.horizontal_wrapped(|ui| {
        ui.add(
            StatCard::new("Tổng số môn học", &total_subjects)
                .subtitle("7 thư mục chuẩn / môn")
                .icon(icons::FOLDER_OPEN)
                .accent(p.primary)
                .width(190.0),
        );
        ui.add(
            StatCard::new("Tài liệu thư viện", &total_files)
                .subtitle("Trong Library/")
                .icon(icons::FILE)
                .accent(p.secondary)
                .width(190.0),
        );
        ui.add(
            StatCard::new("Ghi chú môn học", &total_subj_notes)
                .subtitle("Markdown (.md)")
                .icon(icons::FILE_TEXT)
                .accent(p.info)
                .width(190.0),
        );
        ui.add(
            StatCard::new("Học kỳ", &sem_count)
                .subtitle("Đang phân loại")
                .icon(icons::CHECK_CIRCLE)
                .accent(p.success)
                .width(170.0),
        );
    });

    ui.space_md();

    // Create New Subject Card
    Card::new()
        .heading("Thêm môn học mới")
        .subtitle("Tự động khởi tạo cấu trúc 7 thư mục chuẩn trong Library/<slug>/")
        .accent_bar(parse_hex_color(&state.study.subjects.new_color, p.primary))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.muted_label("Tên môn học *");
                    ui.add(
                        TextEdit::singleline(&mut state.study.subjects.new_name)
                            .hint_text("VD: Hệ thống thông tin, Giải tích 2...")
                            .desired_width(250.0),
                    );
                });

                ui.vertical(|ui| {
                    ui.muted_label("Học kỳ");
                    ui.add(
                        TextEdit::singleline(&mut state.study.subjects.new_semester)
                            .hint_text("VD: Học kỳ 2 (2026)")
                            .desired_width(160.0),
                    );
                });

                ui.vertical(|ui| {
                    ui.muted_label("Biểu tượng");
                    let cur_icon_label = SUBJECT_ICON_PRESETS
                        .iter()
                        .find(|(k, _)| *k == state.study.subjects.new_icon)
                        .map(|(_, l)| *l)
                        .unwrap_or("Thư mục");
                    egui::ComboBox::from_id_salt("new_subject_icon")
                        .selected_text(format!(
                            "{} {}",
                            subject_icon_glyph(&state.study.subjects.new_icon),
                            cur_icon_label
                        ))
                        .width(165.0)
                        .show_ui(ui, |ui| {
                            for (key, label) in SUBJECT_ICON_PRESETS {
                                let selected = state.study.subjects.new_icon == *key;
                                let display = format!("{} {}", subject_icon_glyph(key), label);
                                if ui.selectable_label(selected, display).clicked() {
                                    state.study.subjects.new_icon = (*key).to_string();
                                }
                            }
                        });
                });

                ui.vertical(|ui| {
                    ui.muted_label("Màu nhận diện");
                    render_color_swatches(ui, &mut state.study.subjects.new_color, p.border_strong);
                });
            });

            ui.space_sm();
            ui.horizontal_wrapped(|ui| {
                let create_btn = egui::Button::new(
                    RichText::new(format!("{} Tạo môn học", icons::PLUS))
                        .color(p.on_primary)
                        .strong(),
                )
                .fill(p.primary);

                if ui.add(create_btn).clicked() {
                    let name = state.study.subjects.new_name.trim().to_string();
                    if name.is_empty() {
                        state.toasts.warning("Vui lòng nhập tên môn học");
                    } else {
                        let sem = {
                            let s = state.study.subjects.new_semester.trim();
                            if s.is_empty() {
                                None
                            } else {
                                Some(s.to_string())
                            }
                        };
                        let color = state.study.subjects.new_color.clone();
                        let chosen_icon = state.study.subjects.new_icon.clone();
                        match state.workspace.create_subject(name, color, sem) {
                            Ok(created) => {
                                if chosen_icon != "folder" {
                                    if let Some(s) = state
                                        .workspace
                                        .subjects
                                        .iter_mut()
                                        .find(|s| s.id == created.id)
                                    {
                                        s.icon = chosen_icon;
                                        let _ = state.workspace.save_subjects();
                                    }
                                }
                                state.study.subjects.new_name.clear();
                                state.selected_subject_id = Some(created.id);
                                state.toasts.success(format!(
                                    "Đã tạo \"{}\" tại {}",
                                    created.name, created.relative_path
                                ));
                            }
                            Err(err) => {
                                state
                                    .toasts
                                    .error("Không thể tạo môn học", Some(err.to_string()));
                            }
                        }
                    }
                }

                ui.muted_label("Thư mục tạo tự động:");
                for sub in STANDARD_LIBRARY_SUBFOLDERS {
                    ui.add(Badge::new(subfolder_display_name(sub)).tone(BadgeTone::Neutral));
                }
            });
        });

    ui.space_md();

    // Semester filter tags
    if !distinct_semesters.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.muted_label("Lọc học kỳ:");
            let all_sel = state.study.subjects.semester_filter.is_none();
            if Tag::new("Tất cả")
                .selected(all_sel)
                .show(ui)
                .response
                .clicked()
            {
                state.study.subjects.semester_filter = None;
            }
            for sem in &distinct_semesters {
                let sel = state.study.subjects.semester_filter.as_deref() == Some(sem.as_str());
                if Tag::new(sem)
                    .selected(sel)
                    .color(p.secondary)
                    .show(ui)
                    .response
                    .clicked()
                {
                    state.study.subjects.semester_filter = if sel {
                        None
                    } else {
                        Some(sem.clone())
                    };
                }
            }
        });
        ui.space_sm();
    }

    // Filtered subjects
    let query = state.study.subjects.search_query.trim().to_lowercase();
    let sem_filter = state.study.subjects.semester_filter.as_deref();

    let filtered_indices: Vec<usize> = state
        .workspace
        .subjects
        .iter()
        .enumerate()
        .filter(|(_, s)| match sem_filter {
            Some(sf) => s.semester.as_deref().map(str::trim) == Some(sf),
            None => true,
        })
        .filter(|(_, s)| {
            query.is_empty()
                || s.name.to_lowercase().contains(&query)
                || s.slug.to_lowercase().contains(&query)
                || s.semester
                    .as_deref()
                    .is_some_and(|sem| sem.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect();

    if filtered_indices.is_empty() {
        Card::new().elevated(false).show(ui, |ui| {
            ui.muted_label("Chưa có môn học nào khớp bộ lọc. Hãy thêm môn học mới ở khung phía trên!");
        });
    } else {
        let mut pending_action: Option<SubjectAction> = None;

        ScrollArea::vertical()
            .id_salt("subjects_cards_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for &idx in &filtered_indices {
                    let subj = &state.workspace.subjects[idx];
                    let subj_color = parse_hex_color(&subj.color, p.primary);
                    let icon_glyph = subject_icon_glyph(&subj.icon);
                    let is_active =
                        state.selected_subject_id.as_deref() == Some(subj.id.as_str());

                    let file_cnt = state
                        .workspace
                        .files
                        .iter()
                        .filter(|f| f.subject_id.as_deref() == Some(subj.id.as_str()))
                        .count();
                    let note_cnt = state
                        .workspace
                        .notes_index
                        .iter()
                        .filter(|n| n.subject_id.as_deref() == Some(subj.id.as_str()))
                        .count();
                    let task_cnt = state
                        .workspace
                        .tasks
                        .iter()
                        .filter(|t| {
                            !t.completed && t.subject_id.as_deref() == Some(subj.id.as_str())
                        })
                        .count();
                    let fc_cnt = state
                        .workspace
                        .flashcards
                        .iter()
                        .filter(|c| c.subject_id.as_deref() == Some(subj.id.as_str()))
                        .count();

                    Card::new()
                        .accent_bar(subj_color)
                        .border_color(if is_active { subj_color } else { p.border })
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                // Color & icon badge
                                ui.add(Badge::new(&subj.name).color(subj_color).icon(icon_glyph));

                                if let Some(ref sem) = subj.semester {
                                    if !sem.trim().is_empty() {
                                        ui.add(Badge::new(sem).tone(BadgeTone::Info));
                                    }
                                }
                                ui.add(Badge::new(&subj.relative_path).tone(BadgeTone::Neutral));
                                if is_active {
                                    ui.add(Badge::new("Đang chọn").tone(BadgeTone::Success));
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icons::icon_button(ui, icons::TRASH, "Xóa môn học")
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(SubjectAction::AskDelete(subj.id.clone()));
                                        }
                                        if icons::icon_button(ui, icons::EDIT, "Chỉnh sửa môn học")
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(SubjectAction::StartEdit(subj.id.clone()));
                                        }
                                    },
                                );
                            });

                            ui.space_xs();
                            ui.horizontal_wrapped(|ui| {
                                ui.muted_label(format!(
                                    "{file_cnt} tài liệu  •  {note_cnt} ghi chú  •  {task_cnt} việc cần làm  •  {fc_cnt} flashcards"
                                ));

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button(format!("{} Điểm số", icons::INFO))
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(SubjectAction::JumpGrades(subj.id.clone()));
                                        }
                                        if ui
                                            .small_button(format!("{} Flashcards", icons::COPY))
                                            .clicked()
                                        {
                                            pending_action = Some(SubjectAction::JumpFlashcards(
                                                subj.id.clone(),
                                            ));
                                        }
                                        if ui
                                            .small_button(format!("{} Ghi chú", icons::FILE_TEXT))
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(SubjectAction::JumpNotes(subj.id.clone()));
                                        }
                                        if ui
                                            .small_button(format!("{} Tài liệu", icons::FOLDER_OPEN))
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(SubjectAction::JumpFiles(subj.id.clone()));
                                        }
                                    },
                                );
                            });
                        });
                    ui.space_sm();
                }
            });

        if let Some(action) = pending_action {
            handle_subject_action(state, action);
        }
    }

    render_edit_subject_modal(ui.ctx(), state, &p, &m);
    render_delete_subject_modal(ui.ctx(), state, &p);
}

fn handle_subject_action(state: &mut AppState, action: SubjectAction) {
    match action {
        SubjectAction::StartEdit(id) => {
            if let Some(subj) = state.workspace.subjects.iter().find(|s| s.id == id) {
                state.study.subjects.editing_id = Some(subj.id.clone());
                state.study.subjects.edit_name = subj.name.clone();
                state.study.subjects.edit_semester = subj.semester.clone().unwrap_or_default();
                state.study.subjects.edit_color = subj.color.clone();
                state.study.subjects.edit_icon = subj.icon.clone();
            }
        }
        SubjectAction::AskDelete(id) => {
            state.study.subjects.delete_confirm_id = Some(id);
        }
        SubjectAction::JumpFiles(id) => {
            state.selected_subject_id = Some(id);
            state.active_tab = AppTab::Files;
        }
        SubjectAction::JumpNotes(id) => {
            state.selected_subject_id = Some(id);
            state.study.notes.tab = NotesSubTab::SubjectNotes;
            state.active_tab = AppTab::DailyNotes;
        }
        SubjectAction::JumpGrades(id) => {
            state.selected_subject_id = Some(id);
            state.active_tab = AppTab::Grades;
        }
        SubjectAction::JumpFlashcards(id) => {
            state.selected_subject_id = Some(id.clone());
            state.study.flashcards.filter_subject_id = Some(id);
            state.active_tab = AppTab::Flashcards;
        }
    }
}

fn render_color_swatches(ui: &mut Ui, current_hex: &mut String, active_border: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (name, hex) in SUBJECT_COLOR_PRESETS {
            let color = parse_hex_color(hex, Color32::GRAY);
            let is_sel = current_hex.eq_ignore_ascii_case(hex);
            let size = Vec2::splat(if is_sel { 24.0 } else { 20.0 });
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            if ui.is_rect_visible(rect) {
                ui.painter()
                    .circle_filled(rect.center(), size.x * 0.44, color);
                if is_sel {
                    ui.painter().circle_stroke(
                        rect.center(),
                        size.x * 0.48,
                        Stroke::new(2.0_f32, active_border),
                    );
                }
            }
            if resp.on_hover_text(format!("{name} ({hex})")).clicked() {
                *current_hex = (*hex).to_string();
            }
        }
    });
}

fn render_edit_subject_modal(
    ctx: &egui::Context,
    state: &mut AppState,
    p: &Palette,
    _m: &UiMetrics,
) {
    let Some(edit_id) = state.study.subjects.editing_id.clone() else {
        return;
    };

    let mut open = true;
    let mut save_clicked = false;

    Modal::new("edit_subject_modal", &mut open)
        .heading("Chỉnh sửa thông tin môn học")
        .subtitle("Giữ nguyên thư mục Library/<slug> hiện tại để tránh gãy đường dẫn tệp")
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Lưu thay đổi", icons::SAVE))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(btn).clicked() {
                save_clicked = true;
            }
        })
        .show(ctx, |ui| {
            ui.strong_label("Tên môn học");
            ui.add(
                TextEdit::singleline(&mut state.study.subjects.edit_name)
                    .desired_width(f32::INFINITY),
            );

            ui.space_sm();
            ui.strong_label("Học kỳ");
            ui.add(
                TextEdit::singleline(&mut state.study.subjects.edit_semester)
                    .hint_text("VD: Học kỳ 2")
                    .desired_width(f32::INFINITY),
            );

            ui.space_sm();
            ui.strong_label("Biểu tượng");
            ui.horizontal_wrapped(|ui| {
                for (key, label) in SUBJECT_ICON_PRESETS {
                    let sel = state.study.subjects.edit_icon == *key;
                    let txt = format!("{} {}", subject_icon_glyph(key), label);
                    if ui.selectable_label(sel, txt).clicked() {
                        state.study.subjects.edit_icon = (*key).to_string();
                    }
                }
            });

            ui.space_sm();
            ui.strong_label("Màu sắc");
            render_color_swatches(ui, &mut state.study.subjects.edit_color, p.text_strong);
        });

    if !open {
        state.study.subjects.editing_id = None;
        return;
    }

    if save_clicked {
        let new_name = state.study.subjects.edit_name.trim().to_string();
        if new_name.is_empty() {
            state.toasts.warning("Tên môn học không được để trống");
            return;
        }
        if let Some(subj) = state
            .workspace
            .subjects
            .iter_mut()
            .find(|s| s.id == edit_id)
        {
            subj.name = new_name;
            let sem = state.study.subjects.edit_semester.trim();
            subj.semester = if sem.is_empty() {
                None
            } else {
                Some(sem.to_string())
            };
            subj.color = state.study.subjects.edit_color.clone();
            subj.icon = state.study.subjects.edit_icon.clone();
            subj.updated_at = now_ms();
        }
        state.workspace.revisions.subjects = state.workspace.revisions.subjects.wrapping_add(1);
        match state.workspace.save_subjects() {
            Ok(()) => {
                state.study.subjects.editing_id = None;
                state.toasts.success("Đã cập nhật môn học");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Không thể lưu subjects.json", Some(err.to_string()));
            }
        }
    }
}

fn render_delete_subject_modal(ctx: &egui::Context, state: &mut AppState, p: &Palette) {
    let Some(del_id) = state.study.subjects.delete_confirm_id.clone() else {
        return;
    };

    let subj_name = state
        .workspace
        .subjects
        .iter()
        .find(|s| s.id == del_id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "môn học này".to_string());

    let mut open = true;
    let mut confirmed = false;

    Modal::new("delete_subject_modal", &mut open)
        .heading("Xác nhận xóa môn học")
        .subtitle("Các tệp vật lý trong Library/ vẫn được giữ an toàn trên ổ đĩa")
        .footer(|ui| {
            let del_btn = egui::Button::new(
                RichText::new(format!("{} Xóa khỏi danh sách", icons::TRASH))
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(p.danger);
            if ui.add(del_btn).clicked() {
                confirmed = true;
            }
        })
        .show(ctx, |ui| {
            ui.label(format!(
                "Bạn có chắc muốn xóa môn \"{subj_name}\" khỏi danh sách quản lý?"
            ));
            ui.space_xs();
            ui.muted_label(
                "Mọi tệp PDF/Word trong thư mục Library của môn học sẽ KHÔNG bị xóa khỏi ổ cứng.",
            );
        });

    if !open {
        state.study.subjects.delete_confirm_id = None;
        return;
    }

    if confirmed {
        state.workspace.subjects.retain(|s| s.id != del_id);
        if state.selected_subject_id.as_deref() == Some(del_id.as_str()) {
            state.selected_subject_id = None;
        }
        state.workspace.revisions.subjects = state.workspace.revisions.subjects.wrapping_add(1);
        match state.workspace.save_subjects() {
            Ok(()) => {
                state.toasts.info(format!("Đã xóa môn \"{subj_name}\""));
            }
            Err(err) => {
                state
                    .toasts
                    .error("Lỗi lưu subjects.json", Some(err.to_string()));
            }
        }
        state.study.subjects.delete_confirm_id = None;
    }
}
