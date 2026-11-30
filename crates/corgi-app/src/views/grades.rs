//! Academic Grades & GPA view: Semester selector, subject grade items CRUD (weight, score 0..10),
//! automatic subject averages, semester GPA & cumulative GPA (scale 10, scale 4, letter grade).

use corgi_core::gpa::{
    calculate_cumulative_gpa, calculate_subject_average, score_10_to_letter,
};
use corgi_core::{new_id, now_ms, GradeItem, GradeSemester, SubjectGrades};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, Palette, StatCard, Tag, UiExt, UiMetrics,
};
use egui::{DragValue, RichText, ScrollArea, TextEdit, Ui};

use crate::state::AppState;
use crate::views::study_state::parse_hex_color;

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    ensure_gpa_cache(state);
    ensure_selected_semester(state);

    ui.horizontal(|ui| {
        ui.section_title("Bảng điểm & Tính GPA Tích lũy");
    });
    ui.space_sm();

    // Extract KPI numbers from revision-cached summary
    let (cum_10, cum_4, cum_letter, counted_cred, total_cred, sem_10, sem_4) = {
        let summary = state
            .study
            .grades
            .cached_summary
            .as_ref()
            .expect("cached_summary initialized");
        let sel_sem = state
            .study
            .grades
            .selected_semester_id
            .as_deref()
            .and_then(|id| summary.semesters.iter().find(|s| s.semester_id == id));

        (
            summary.gpa_10,
            summary.gpa_4,
            summary.gpa_10.map(score_10_to_letter),
            summary.counted_credits,
            summary.total_credits,
            sel_sem.and_then(|s| s.gpa_10),
            sel_sem.and_then(|s| s.gpa_4),
        )
    };

    let cum_10_str = cum_10
        .map(|v| format!("{v:.2} / 10"))
        .unwrap_or_else(|| "—".to_string());
    let cum_letter_sub = cum_letter
        .map(|l| format!("Xếp loại quy đổi: {l}"))
        .unwrap_or_else(|| "Chưa có cột điểm".to_string());
    let cum_4_str = cum_4
        .map(|v| format!("{v:.2} / 4.0"))
        .unwrap_or_else(|| "—".to_string());
    let sem_gpa_str = match (sem_10, sem_4) {
        (Some(s10), Some(s4)) => format!("{s10:.2}  ({s4:.2})"),
        _ => "—".to_string(),
    };
    let sem_sub = sem_10
        .map(|s10| format!("Điểm chữ HK: {}", score_10_to_letter(s10)))
        .unwrap_or_else(|| "Học kỳ đang chọn".to_string());
    let credits_str = format!("{counted_cred:.0} / {total_cred:.0} TC");

    ui.horizontal_wrapped(|ui| {
        ui.add(
            StatCard::new("GPA Tích lũy (Hệ 10)", &cum_10_str)
                .subtitle(&cum_letter_sub)
                .icon(icons::CHECK_CIRCLE)
                .accent(p.primary)
                .width(195.0),
        );
        ui.add(
            StatCard::new("GPA Tích lũy (Hệ 4)", &cum_4_str)
                .subtitle("Thang chuẩn đại học VN")
                .icon(icons::INFO)
                .accent(p.secondary)
                .width(195.0),
        );
        ui.add(
            StatCard::new("GPA Học kỳ này", &sem_gpa_str)
                .subtitle(&sem_sub)
                .icon(icons::PLAY)
                .accent(p.success)
                .width(195.0),
        );
        ui.add(
            StatCard::new("Tín chỉ tích lũy", &credits_str)
                .subtitle("Đã có điểm / Tổng đăng ký")
                .icon(icons::FOLDER_OPEN)
                .accent(p.info)
                .width(190.0),
        );
    });

    ui.space_md();

    // Semester Selector + Add Semester Card
    Card::new()
        .padding(egui::Margin::symmetric(14.0, 10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.muted_label("Học kỳ:");
                let mut select_id: Option<String> = None;
                for sem in &state.workspace.grades {
                    let is_sel = state.study.grades.selected_semester_id.as_deref()
                        == Some(sem.id.as_str());
                    if Tag::new(&sem.name)
                        .selected(is_sel)
                        .color(p.primary)
                        .show(ui)
                        .response
                        .clicked()
                    {
                        select_id = Some(sem.id.clone());
                    }
                }
                if let Some(id) = select_id {
                    state.study.grades.selected_semester_id = Some(id);
                }

                ui.separator();
                ui.add(
                    TextEdit::singleline(&mut state.study.grades.new_semester_name)
                        .hint_text("Tên học kỳ mới (VD: Học kỳ 1 - Năm 3)...")
                        .desired_width(210.0),
                );
                if ui
                    .button(format!("{} Thêm học kỳ", icons::PLUS))
                    .clicked()
                {
                    create_semester(state);
                }
            });
        });

    ui.space_sm();

    let Some(sem_idx) = state
        .study
        .grades
        .selected_semester_id
        .as_deref()
        .and_then(|sid| state.workspace.grades.iter().position(|g| g.id == sid))
    else {
        Card::new().elevated(false).show(ui, |ui| {
            ui.muted_label("Chưa có học kỳ nào. Hãy nhập tên học kỳ mới ở trên để bắt đầu theo dõi GPA!");
        });
        return;
    };

    // Add Subject to Selected Semester toolbar
    Card::new()
        .padding(egui::Margin::symmetric(14.0, 10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong_label(format!(
                    "Thêm môn vào \"{}\":",
                    state.workspace.grades[sem_idx].name
                ));

                // Quick pick from Workspace Subjects
                let linked_label = state
                    .study
                    .grades
                    .new_subject_linked_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Chọn từ danh sách môn...".to_string());

                egui::ComboBox::from_id_salt("grades_pick_ws_subject")
                    .selected_text(linked_label)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                state.study.grades.new_subject_linked_id.is_none(),
                                "Nhập tên tự do",
                            )
                            .clicked()
                        {
                            state.study.grades.new_subject_linked_id = None;
                        }
                        for ws_subj in &state.workspace.subjects {
                            let sel = state.study.grades.new_subject_linked_id.as_deref()
                                == Some(ws_subj.id.as_str());
                            if ui.selectable_label(sel, &ws_subj.name).clicked() {
                                state.study.grades.new_subject_linked_id =
                                    Some(ws_subj.id.clone());
                                state.study.grades.new_subject_name = ws_subj.name.clone();
                            }
                        }
                    });

                ui.add(
                    TextEdit::singleline(&mut state.study.grades.new_subject_name)
                        .hint_text("Tên môn học...")
                        .desired_width(180.0),
                );

                ui.muted_label("Tín chỉ:");
                ui.add(
                    DragValue::new(&mut state.study.grades.new_subject_credits)
                        .range(0.0..=15.0)
                        .speed(0.5),
                );

                let add_subj_btn = egui::Button::new(
                    RichText::new(format!("{} Thêm môn", icons::PLUS))
                        .color(p.on_primary)
                        .strong(),
                )
                .fill(p.primary);
                if ui.add(add_subj_btn).clicked() {
                    add_subject_to_semester(state, sem_idx);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_button(ui, icons::TRASH, "Xóa học kỳ hiện tại").clicked() {
                        let removed_name = state.workspace.grades[sem_idx].name.clone();
                        state.workspace.grades.remove(sem_idx);
                        state.study.grades.selected_semester_id =
                            state.workspace.grades.first().map(|s| s.id.clone());
                        persist_grades(state);
                        state.toasts.info(format!("Đã xóa \"{removed_name}\""));
                    }
                });
            });
        });

    if sem_idx >= state.workspace.grades.len() {
        return;
    }

    ui.space_sm();

    // Render Subject Grade Sheets inside the active semester
    let mut grades_mutated = false;
    let mut delete_subj_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("grades_subjects_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let subj_len = state.workspace.grades[sem_idx].subjects.len();
            if subj_len == 0 {
                Card::new().elevated(false).show(ui, |ui| {
                    ui.muted_label("Học kỳ này chưa có môn học nào. Hãy thêm môn ở thanh công cụ phía trên.");
                });
                return;
            }

            for s_idx in 0..subj_len {
                let avg = calculate_subject_average(&state.workspace.grades[sem_idx].subjects[s_idx]);
                let linked_color = state.workspace.grades[sem_idx].subjects[s_idx]
                    .linked_subject_id
                    .as_deref()
                    .and_then(|lid| state.workspace.subjects.iter().find(|ws| ws.id == lid))
                    .map(|ws| parse_hex_color(&ws.color, p.primary))
                    .unwrap_or(p.primary);

                let is_highlighted = state.selected_subject_id.is_some()
                    && state.workspace.grades[sem_idx].subjects[s_idx].linked_subject_id
                        == state.selected_subject_id;

                Card::new()
                    .accent_bar(linked_color)
                    .border_color(if is_highlighted { linked_color } else { p.border })
                    .show(ui, |ui| {
                        let subj = &mut state.workspace.grades[sem_idx].subjects[s_idx];

                        // Top header row for SubjectGrades
                        ui.horizontal_wrapped(|ui| {
                            ui.card_title(&subj.name);

                            if let (Some(s10), Some(s4), Some(letter)) =
                                (avg.score_10, avg.score_4, avg.letter)
                            {
                                let tone = letter_badge_tone(letter);
                                ui.add(
                                    Badge::new(&format!("TB: {s10:.2} • Hệ 4: {s4:.1} • {letter}"))
                                        .tone(tone),
                                );
                            } else {
                                ui.add(Badge::new("Chưa có điểm").tone(BadgeTone::Neutral));
                            }

                            if avg.total_weight > 0.0
                                && !is_standard_weight_sum(avg.total_weight)
                            {
                                ui.add(
                                    Badge::new(&format!("Tổng TS: {:.2}", avg.total_weight))
                                        .tone(BadgeTone::Warning),
                                );
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icons::icon_button(ui, icons::TRASH, "Xóa môn khỏi học kỳ")
                                        .clicked()
                                    {
                                        delete_subj_idx = Some(s_idx);
                                    }

                                    if ui
                                        .checkbox(&mut subj.include_in_gpa, "Tính GPA")
                                        .changed()
                                    {
                                        grades_mutated = true;
                                    }

                                    if ui
                                        .add(
                                            DragValue::new(&mut subj.credits)
                                                .range(0.0..=15.0)
                                                .speed(0.5)
                                                .suffix(" TC"),
                                        )
                                        .changed()
                                    {
                                        grades_mutated = true;
                                    }
                                },
                            );
                        });

                        ui.space_xs();

                        // Grade columns table
                        let mut remove_col_idx: Option<usize> = None;

                        if !subj.columns.is_empty() {
                            egui::Grid::new(ui.id().with(("grade_cols", &subj.id)))
                                .striped(true)
                                .spacing([14.0, 6.0])
                                .show(ui, |ui| {
                                    ui.muted_label("Thành phần điểm");
                                    ui.muted_label("Trọng số (% hoặc hệ số)");
                                    ui.muted_label("Điểm (0..10)");
                                    ui.muted_label("Trạng thái");
                                    ui.muted_label("");
                                    ui.end_row();

                                    for (c_idx, col) in subj.columns.iter_mut().enumerate() {
                                        if ui
                                            .add(
                                                TextEdit::singleline(&mut col.name)
                                                    .desired_width(165.0),
                                            )
                                            .changed()
                                        {
                                            grades_mutated = true;
                                        }

                                        if ui
                                            .add(
                                                DragValue::new(&mut col.weight)
                                                    .range(0.0..=100.0)
                                                    .speed(1.0),
                                            )
                                            .changed()
                                        {
                                            grades_mutated = true;
                                        }

                                        let mut has_score = col.score.is_some();
                                        let mut score_val = col.score.unwrap_or(8.0).clamp(0.0, 10.0);

                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut has_score, "").changed() {
                                                col.score =
                                                    if has_score { Some(score_val) } else { None };
                                                grades_mutated = true;
                                            }
                                            if has_score {
                                                if ui
                                                    .add(
                                                        DragValue::new(&mut score_val)
                                                            .range(0.0..=10.0)
                                                            .speed(0.1)
                                                            .fixed_decimals(2),
                                                    )
                                                    .changed()
                                                {
                                                    col.score = Some(score_val.clamp(0.0, 10.0));
                                                    col.max_score = Some(10.0);
                                                    grades_mutated = true;
                                                }
                                            } else {
                                                ui.muted_label("Chưa nhập");
                                            }
                                        });

                                        if let Some(sc) = col.score {
                                            ui.label(
                                                RichText::new(score_10_to_letter(sc))
                                                    .size(m.font_sm)
                                                    .color(p.primary)
                                                    .strong(),
                                            );
                                        } else {
                                            ui.muted_label("—");
                                        }

                                        if ui
                                            .small_button(icons::CLOSE)
                                            .on_hover_text("Xóa cột điểm này")
                                            .clicked()
                                        {
                                            remove_col_idx = Some(c_idx);
                                        }
                                        ui.end_row();
                                    }
                                });
                        }

                        if let Some(rm) = remove_col_idx {
                            subj.columns.remove(rm);
                            grades_mutated = true;
                        }

                        ui.space_xs();

                        // Quick add column controls
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("+ Thêm cột điểm").clicked() {
                                subj.columns.push(GradeItem {
                                    id: new_id(),
                                    name: format!("Cột {}", subj.columns.len() + 1),
                                    weight: 20.0,
                                    score: None,
                                    max_score: Some(10.0),
                                    extra: Default::default(),
                                });
                                grades_mutated = true;
                            }

                            if subj.columns.is_empty()
                                && ui
                                    .small_button("+ Bộ chuẩn (10% CC - 30% GK - 60% CK)")
                                    .clicked()
                            {
                                for (col_name, w) in
                                    [("Chuyên cần", 10.0), ("Giữa kỳ", 30.0), ("Cuối kỳ", 60.0)]
                                {
                                    subj.columns.push(GradeItem {
                                        id: new_id(),
                                        name: col_name.to_string(),
                                        weight: w,
                                        score: None,
                                        max_score: Some(10.0),
                                        extra: Default::default(),
                                    });
                                }
                                grades_mutated = true;
                            }
                        });
                    });

                ui.space_sm();
            }
        });

    if let Some(del_i) = delete_subj_idx {
        state.workspace.grades[sem_idx].subjects.remove(del_i);
        grades_mutated = true;
    }

    if grades_mutated {
        state.workspace.grades[sem_idx].updated_at = now_ms();
        persist_grades(state);
    }
}

fn ensure_gpa_cache(state: &mut AppState) {
    let rev = state.workspace.revisions.grades;
    if state.study.grades.cached_summary.is_none() || state.study.grades.cached_grades_rev != rev {
        let summary = calculate_cumulative_gpa(&state.workspace.grades);
        state.study.grades.cached_summary = Some(summary);
        state.study.grades.cached_grades_rev = rev;
    }
}

fn ensure_selected_semester(state: &mut AppState) {
    // If user jumped here with `selected_subject_id`, pick the semester containing that subject if current doesn't
    if let Some(ref target_sid) = state.selected_subject_id {
        let current_has_it = state
            .study
            .grades
            .selected_semester_id
            .as_deref()
            .and_then(|sem_id| state.workspace.grades.iter().find(|s| s.id == sem_id))
            .is_some_and(|sem| {
                sem.subjects
                    .iter()
                    .any(|sub| sub.linked_subject_id.as_deref() == Some(target_sid.as_str()))
            });

        if !current_has_it {
            if let Some(matching_sem) = state.workspace.grades.iter().find(|sem| {
                sem.subjects
                    .iter()
                    .any(|sub| sub.linked_subject_id.as_deref() == Some(target_sid.as_str()))
            }) {
                state.study.grades.selected_semester_id = Some(matching_sem.id.clone());
                return;
            }
        }
    }

    let valid = state
        .study
        .grades
        .selected_semester_id
        .as_deref()
        .is_some_and(|id| state.workspace.grades.iter().any(|s| s.id == id));

    if !valid {
        state.study.grades.selected_semester_id =
            state.workspace.grades.first().map(|s| s.id.clone());
    }
}

fn create_semester(state: &mut AppState) {
    let name = state.study.grades.new_semester_name.trim().to_string();
    if name.is_empty() {
        state.toasts.warning("Vui lòng nhập tên học kỳ");
        return;
    }
    let ts = now_ms();
    let sem = GradeSemester {
        id: new_id(),
        name: name.clone(),
        semester_type: "manual".to_string(),
        linked_semester: Some(name),
        subjects: Vec::new(),
        created_at: ts,
        updated_at: ts,
        extra: Default::default(),
    };
    let id = sem.id.clone();
    state.workspace.grades.push(sem);
    state.study.grades.new_semester_name.clear();
    state.study.grades.selected_semester_id = Some(id);
    persist_grades(state);
    state.toasts.success("Đã tạo học kỳ mới");
}

fn add_subject_to_semester(state: &mut AppState, sem_idx: usize) {
    let name = state.study.grades.new_subject_name.trim().to_string();
    if name.is_empty() {
        state.toasts.warning("Vui lòng nhập hoặc chọn tên môn học");
        return;
    }

    let entry = SubjectGrades {
        id: new_id(),
        name,
        linked_subject_id: state.study.grades.new_subject_linked_id.clone(),
        credits: state.study.grades.new_subject_credits.max(0.0),
        include_in_gpa: true,
        is_starred: false,
        columns: vec![
            GradeItem {
                id: new_id(),
                name: "Chuyên cần".to_string(),
                weight: 10.0,
                score: None,
                max_score: Some(10.0),
                extra: Default::default(),
            },
            GradeItem {
                id: new_id(),
                name: "Giữa kỳ".to_string(),
                weight: 30.0,
                score: None,
                max_score: Some(10.0),
                extra: Default::default(),
            },
            GradeItem {
                id: new_id(),
                name: "Cuối kỳ".to_string(),
                weight: 60.0,
                score: None,
                max_score: Some(10.0),
                extra: Default::default(),
            },
        ],
        extra: Default::default(),
    };

    state.workspace.grades[sem_idx].subjects.push(entry);
    state.workspace.grades[sem_idx].updated_at = now_ms();
    state.study.grades.new_subject_name.clear();
    state.study.grades.new_subject_linked_id = None;
    persist_grades(state);
    state.toasts.success("Đã thêm môn vào bảng điểm học kỳ");
}

fn persist_grades(state: &mut AppState) {
    state.workspace.revisions.grades = state.workspace.revisions.grades.wrapping_add(1);
    let summary = calculate_cumulative_gpa(&state.workspace.grades);
    state.study.grades.cached_summary = Some(summary);
    state.study.grades.cached_grades_rev = state.workspace.revisions.grades;

    if let Err(err) = state.workspace.save_grades() {
        state
            .toasts
            .error("Không thể lưu grades.json", Some(err.to_string()));
    }
}

fn is_standard_weight_sum(total: f64) -> bool {
    (total - 100.0).abs() < 0.05 || (total - 1.0).abs() < 0.01
}

fn letter_badge_tone(letter: &str) -> BadgeTone {
    match letter {
        "A" | "B+" => BadgeTone::Success,
        "B" | "C+" => BadgeTone::Info,
        "C" | "D+" | "D" => BadgeTone::Warning,
        _ => BadgeTone::Danger,
    }
}
