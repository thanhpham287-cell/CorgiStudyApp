//! Weekly Timetable grid (Thứ 2 – Chủ nhật) with time slots, subject color badges,
//! and CRUD persistence via `workspace.save_timetable()`.

use chrono::{Datelike, Local};
use corgi_core::{new_id, TimetableSlot};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, Modal, Palette, StatCard, UiExt, UiMetrics,
};
use egui::{Color32, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};

use crate::state::AppState;
use crate::views::study_state::{parse_hex_color, SUBJECT_COLOR_PRESETS};

const WEEKDAYS_VI: [(u8, &str, &str); 7] = [
    (1, "Thứ 2", "T2"),
    (2, "Thứ 3", "T3"),
    (3, "Thứ 4", "T4"),
    (4, "Thứ 5", "T5"),
    (5, "Thứ 6", "T6"),
    (6, "Thứ 7", "T7"),
    (7, "Chủ nhật", "CN"),
];

const SHIFT_PRESETS: &[(&str, &str, &str)] = &[
    ("Ca 1 (07:00–09:30)", "07:00", "09:30"),
    ("Ca 2 (09:35–12:00)", "09:35", "12:00"),
    ("Ca 3 (13:00–15:30)", "13:00", "15:30"),
    ("Ca 4 (15:35–18:00)", "15:35", "18:00"),
    ("Ca tối (18:30–21:00)", "18:30", "21:00"),
];

#[derive(Clone)]
enum SlotAction {
    OpenAddForDay(u8),
    OpenEdit(String),
    Delete(String),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let today_dow = Local::now().weekday().number_from_monday() as u8;

    // Header
    ui.horizontal(|ui| {
        ui.section_title("Thời khóa biểu Tuần (Thứ 2 – Chủ nhật)");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_btn = egui::Button::new(
                RichText::new(format!("{} Thêm lịch học", icons::PLUS))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(add_btn).clicked() {
                open_add_slot_modal(state, today_dow);
            }

            let filter_label = state
                .study
                .timetable
                .filter_subject_id
                .as_deref()
                .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Tất cả môn học".to_string());

            egui::ComboBox::from_id_salt("timetable_subject_filter")
                .selected_text(filter_label)
                .width(190.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            state.study.timetable.filter_subject_id.is_none(),
                            "Tất cả môn học",
                        )
                        .clicked()
                    {
                        state.study.timetable.filter_subject_id = None;
                    }
                    for subj in &state.workspace.subjects {
                        let sel = state.study.timetable.filter_subject_id.as_deref()
                            == Some(subj.id.as_str());
                        if ui.selectable_label(sel, &subj.name).clicked() {
                            state.study.timetable.filter_subject_id = Some(subj.id.clone());
                        }
                    }
                });
            ui.muted_label("Lọc môn:");
        });
    });

    ui.space_sm();

    // Summary stats
    let total_slots = state.workspace.timetable.len().to_string();
    let today_slots_cnt = state
        .workspace
        .timetable
        .iter()
        .filter(|s| s.day_of_week == today_dow)
        .count()
        .to_string();
    let total_hours: f64 = state
        .workspace
        .timetable
        .iter()
        .map(|s| f64::from(s.end_minute.saturating_sub(s.start_minute)) / 60.0)
        .sum();
    let hours_str = format!("{total_hours:.1} giờ");
    let today_name = WEEKDAYS_VI
        .iter()
        .find(|(d, _, _)| *d == today_dow)
        .map(|(_, full, _)| *full)
        .unwrap_or("Hôm nay");

    ui.horizontal_wrapped(|ui| {
        ui.add(
            StatCard::new("Ca học hôm nay", &today_slots_cnt)
                .subtitle(today_name)
                .icon(icons::PLAY)
                .accent(p.primary)
                .width(185.0),
        );
        ui.add(
            StatCard::new("Tổng ca trong tuần", &total_slots)
                .subtitle("Thứ 2 – Chủ nhật")
                .icon(icons::CHECK_CIRCLE)
                .accent(p.secondary)
                .width(185.0),
        );
        ui.add(
            StatCard::new("Thời lượng trên lớp", &hours_str)
                .subtitle("Mỗi tuần")
                .icon(icons::INFO)
                .accent(p.info)
                .width(185.0),
        );
    });

    ui.space_md();

    // 7-day Horizontal + Vertical Scrollable Grid
    let mut action: Option<SlotAction> = None;
    let filter_subj = state.study.timetable.filter_subject_id.as_deref();

    ScrollArea::both()
        .id_salt("timetable_week_grid_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let gap = 8.0;
            let col_w = ((avail_w - gap * 6.0) / 7.0).max(165.0);
            let min_col_h = (ui.available_height() - 8.0).max(340.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                for (dow, day_name, _short) in WEEKDAYS_VI {
                    let is_today = dow == today_dow;

                    let mut day_indices: Vec<usize> = state
                        .workspace
                        .timetable
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.day_of_week == dow)
                        .filter(|(_, s)| match filter_subj {
                            Some(sid) => s.subject_id.as_deref() == Some(sid),
                            None => true,
                        })
                        .map(|(i, _)| i)
                        .collect();

                    day_indices.sort_by_key(|&i| state.workspace.timetable[i].start_minute);

                    let col_fill = if is_today {
                        corgi_ui::with_alpha(p.primary, if p.is_dark { 18 } else { 12 })
                    } else {
                        p.surface
                    };
                    let col_border = if is_today { p.primary } else { p.border };

                    egui::Frame::none()
                        .fill(col_fill)
                        .stroke(Stroke::new(if is_today { 1.5_f32 } else { 1.0_f32 }, col_border))
                        .rounding(egui::Rounding::same(m.radius_lg))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_width(col_w - 20.0);
                            ui.set_min_height(min_col_h - 20.0);

                            ui.vertical(|ui| {
                                // Column header
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(day_name)
                                            .size(m.font_ct)
                                            .color(if is_today { p.primary } else { p.text_strong })
                                            .strong(),
                                    );
                                    if is_today {
                                        ui.add(Badge::new("Hôm nay").tone(BadgeTone::Primary));
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button(icons::PLUS)
                                                .on_hover_text(format!(
                                                    "Thêm ca học vào {day_name}"
                                                ))
                                                .clicked()
                                            {
                                                action = Some(SlotAction::OpenAddForDay(dow));
                                            }
                                        },
                                    );
                                });

                                ui.separator();

                                if day_indices.is_empty() {
                                    ui.space_sm();
                                    ui.muted_label("Trống lịch");
                                } else {
                                    for idx in day_indices {
                                        let slot = &state.workspace.timetable[idx];
                                        let linked_subj = slot
                                            .subject_id
                                            .as_deref()
                                            .and_then(|sid| {
                                                state.workspace.subjects.iter().find(|s| s.id == sid)
                                            });

                                        let slot_color = slot
                                            .color
                                            .as_deref()
                                            .filter(|c| !c.trim().is_empty())
                                            .map(|c| parse_hex_color(c, p.primary))
                                            .or_else(|| {
                                                linked_subj.map(|s| parse_hex_color(&s.color, p.primary))
                                            })
                                            .unwrap_or(p.primary);

                                        let time_text = format!(
                                            "{} – {}",
                                            format_minutes_hhmm(slot.start_minute),
                                            format_minutes_hhmm(slot.end_minute)
                                        );

                                        Card::new()
                                            .padding(egui::Margin::same(9.0))
                                            .accent_bar(slot_color)
                                            .elevated(false)
                                            .show(ui, |ui| {
                                                ui.set_min_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.add(Badge::new(&time_text).color(slot_color));
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .add(
                                                                    egui::Button::new(
                                                                        RichText::new(icons::TRASH)
                                                                            .size(m.font_xs)
                                                                            .color(p.text_muted),
                                                                    )
                                                                    .frame(false),
                                                                )
                                                                .on_hover_text("Xóa ca học")
                                                                .clicked()
                                                            {
                                                                action = Some(SlotAction::Delete(
                                                                    slot.id.clone(),
                                                                ));
                                                            }
                                                            if ui
                                                                .add(
                                                                    egui::Button::new(
                                                                        RichText::new(icons::EDIT)
                                                                            .size(m.font_xs)
                                                                            .color(p.text_muted),
                                                                    )
                                                                    .frame(false),
                                                                )
                                                                .on_hover_text("Sửa ca học")
                                                                .clicked()
                                                            {
                                                                action = Some(SlotAction::OpenEdit(
                                                                    slot.id.clone(),
                                                                ));
                                                            }
                                                        },
                                                    );
                                                });

                                                ui.add_space(3.0);
                                                ui.label(
                                                    RichText::new(&slot.title)
                                                        .size(m.font_sm)
                                                        .color(p.text_strong)
                                                        .strong(),
                                                );

                                                if let Some(subj) = linked_subj {
                                                    ui.add(Badge::new(&subj.name).color(slot_color));
                                                }

                                                if let Some(ref room) = slot.room {
                                                    if !room.trim().is_empty() {
                                                        ui.label(
                                                            RichText::new(format!("Phòng: {room}"))
                                                                .size(m.font_xs)
                                                                .color(p.text_muted),
                                                        );
                                                    }
                                                }
                                                if let Some(ref lec) = slot.lecturer {
                                                    if !lec.trim().is_empty() {
                                                        ui.label(
                                                            RichText::new(format!("GV: {lec}"))
                                                                .size(m.font_xs)
                                                                .color(p.text_muted),
                                                        );
                                                    }
                                                }
                                                if let Some(ref note) = slot.note {
                                                    if !note.trim().is_empty() {
                                                        ui.label(
                                                            RichText::new(note)
                                                                .size(m.font_xs)
                                                                .color(p.text_faint),
                                                        );
                                                    }
                                                }
                                            });
                                        ui.add_space(6.0);
                                    }
                                }
                            });
                        });
                }
            });
        });

    if let Some(act) = action {
        match act {
            SlotAction::OpenAddForDay(dow) => open_add_slot_modal(state, dow),
            SlotAction::OpenEdit(id) => open_edit_slot_modal(state, &id),
            SlotAction::Delete(id) => {
                state.workspace.timetable.retain(|s| s.id != id);
                state.workspace.revisions.timetable =
                    state.workspace.revisions.timetable.wrapping_add(1);
                if let Err(err) = state.workspace.save_timetable() {
                    state
                        .toasts
                        .error("Lỗi lưu timetable.json", Some(err.to_string()));
                } else {
                    state.toasts.info("Đã xóa ca học khỏi thời khóa biểu");
                }
            }
        }
    }

    render_slot_modal(ui.ctx(), state, &p);
}

fn open_add_slot_modal(state: &mut AppState, day_of_week: u8) {
    let tt = &mut state.study.timetable;
    tt.editing_slot_id = None;
    tt.day_of_week = day_of_week.clamp(1, 7);
    tt.start_time_str = "07:30".to_string();
    tt.end_time_str = "09:30".to_string();
    tt.subject_id = state.selected_subject_id.clone();
    tt.title = tt
        .subject_id
        .as_deref()
        .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
        .map(|s| s.name.clone())
        .unwrap_or_default();
    tt.room.clear();
    tt.lecturer.clear();
    tt.color.clear();
    tt.note.clear();
    tt.modal_open = true;
}

fn open_edit_slot_modal(state: &mut AppState, slot_id: &str) {
    let Some(slot) = state
        .workspace
        .timetable
        .iter()
        .find(|s| s.id == slot_id)
        .cloned()
    else {
        return;
    };
    let tt = &mut state.study.timetable;
    tt.editing_slot_id = Some(slot.id);
    tt.day_of_week = slot.day_of_week.clamp(1, 7);
    tt.start_time_str = format_minutes_hhmm(slot.start_minute);
    tt.end_time_str = format_minutes_hhmm(slot.end_minute);
    tt.title = slot.title;
    tt.subject_id = slot.subject_id;
    tt.room = slot.room.unwrap_or_default();
    tt.lecturer = slot.lecturer.unwrap_or_default();
    tt.color = slot.color.unwrap_or_default();
    tt.note = slot.note.unwrap_or_default();
    tt.modal_open = true;
}

fn render_slot_modal(ctx: &egui::Context, state: &mut AppState, p: &Palette) {
    if !state.study.timetable.modal_open {
        return;
    }

    let is_editing = state.study.timetable.editing_slot_id.is_some();
    let heading = if is_editing {
        "Chỉnh sửa ca học"
    } else {
        "Thêm ca học vào Thời khóa biểu"
    };

    let mut open = state.study.timetable.modal_open;
    let mut save_clicked = false;

    Modal::new("timetable_slot_modal", &mut open)
        .heading(heading)
        .max_width(500.0)
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Lưu lịch học", icons::SAVE))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(btn).clicked() {
                save_clicked = true;
            }
        })
        .show(ctx, |ui| {
            ui.strong_label("Môn học liên kết");
            let selected_subj_name = state
                .study
                .timetable
                .subject_id
                .as_deref()
                .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Tự nhập tiêu đề riêng".to_string());

            egui::ComboBox::from_id_salt("tt_modal_subject")
                .selected_text(selected_subj_name)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            state.study.timetable.subject_id.is_none(),
                            "Tự nhập tiêu đề riêng",
                        )
                        .clicked()
                    {
                        state.study.timetable.subject_id = None;
                    }
                    for subj in &state.workspace.subjects {
                        let sel = state.study.timetable.subject_id.as_deref()
                            == Some(subj.id.as_str());
                        if ui.selectable_label(sel, &subj.name).clicked() {
                            state.study.timetable.subject_id = Some(subj.id.clone());
                            if state.study.timetable.title.trim().is_empty() {
                                state.study.timetable.title = subj.name.clone();
                            }
                        }
                    }
                });

            ui.space_xs();
            ui.strong_label("Tên buổi học / Tiêu đề *");
            ui.add(
                TextEdit::singleline(&mut state.study.timetable.title)
                    .hint_text("VD: Hệ thống thông tin (Lý thuyết)...")
                    .desired_width(f32::INFINITY),
            );

            ui.space_xs();
            ui.strong_label("Thứ trong tuần");
            ui.horizontal_wrapped(|ui| {
                for (dow, full, _) in WEEKDAYS_VI {
                    if ui
                        .selectable_label(state.study.timetable.day_of_week == dow, full)
                        .clicked()
                    {
                        state.study.timetable.day_of_week = dow;
                    }
                }
            });

            ui.space_xs();
            ui.strong_label("Khung giờ (HH:MM)");
            ui.horizontal(|ui| {
                ui.muted_label("Bắt đầu:");
                ui.add(
                    TextEdit::singleline(&mut state.study.timetable.start_time_str)
                        .desired_width(72.0)
                        .hint_text("07:30"),
                );
                ui.muted_label("Kết thúc:");
                ui.add(
                    TextEdit::singleline(&mut state.study.timetable.end_time_str)
                        .desired_width(72.0)
                        .hint_text("09:30"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.muted_label("Chọn nhanh:");
                for (label, s, e) in SHIFT_PRESETS {
                    if ui.small_button(*label).clicked() {
                        state.study.timetable.start_time_str = (*s).to_string();
                        state.study.timetable.end_time_str = (*e).to_string();
                    }
                }
            });

            ui.space_xs();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.muted_label("Phòng học");
                    ui.add(
                        TextEdit::singleline(&mut state.study.timetable.room)
                            .hint_text("VD: B1-302")
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.vertical(|ui| {
                    ui.muted_label("Giảng viên");
                    ui.add(
                        TextEdit::singleline(&mut state.study.timetable.lecturer)
                            .hint_text("VD: TS. Nguyễn Văn A")
                            .desired_width(f32::INFINITY),
                    );
                });
            });

            ui.space_xs();
            ui.muted_label("Màu thẻ (để trống để lấy tự động theo môn học)");
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(state.study.timetable.color.is_empty(), "Theo môn")
                    .clicked()
                {
                    state.study.timetable.color.clear();
                }
                for (name, hex) in SUBJECT_COLOR_PRESETS {
                    let c = parse_hex_color(hex, Color32::GRAY);
                    let sel = state.study.timetable.color.eq_ignore_ascii_case(hex);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 7.5, c);
                    if sel {
                        ui.painter().circle_stroke(
                            rect.center(),
                            8.5,
                            Stroke::new(2.0_f32, p.text_strong),
                        );
                    }
                    if resp.on_hover_text(*name).clicked() {
                        state.study.timetable.color = (*hex).to_string();
                    }
                }
            });

            ui.space_xs();
            ui.muted_label("Ghi chú thêm");
            ui.add(
                TextEdit::singleline(&mut state.study.timetable.note)
                    .hint_text("VD: Mang laptop thực hành...")
                    .desired_width(f32::INFINITY),
            );
        });

    state.study.timetable.modal_open = open;

    if save_clicked {
        let title = state.study.timetable.title.trim().to_string();
        if title.is_empty() {
            state.toasts.warning("Vui lòng nhập tên buổi học");
            state.study.timetable.modal_open = true;
            return;
        }
        let Some(start_min) = parse_hhmm_minutes(&state.study.timetable.start_time_str) else {
            state
                .toasts
                .warning("Giờ bắt đầu không hợp lệ (định dạng HH:MM, VD: 07:30)");
            state.study.timetable.modal_open = true;
            return;
        };
        let Some(end_min) = parse_hhmm_minutes(&state.study.timetable.end_time_str) else {
            state
                .toasts
                .warning("Giờ kết thúc không hợp lệ (định dạng HH:MM, VD: 09:30)");
            state.study.timetable.modal_open = true;
            return;
        };
        if end_min <= start_min {
            state
                .toasts
                .warning("Giờ kết thúc phải sau giờ bắt đầu");
            state.study.timetable.modal_open = true;
            return;
        }

        let opt_non_empty = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };

        let room = opt_non_empty(&state.study.timetable.room);
        let lecturer = opt_non_empty(&state.study.timetable.lecturer);
        let color = opt_non_empty(&state.study.timetable.color);
        let note = opt_non_empty(&state.study.timetable.note);
        let dow = state.study.timetable.day_of_week.clamp(1, 7);
        let subject_id = state.study.timetable.subject_id.clone();

        if let Some(edit_id) = state.study.timetable.editing_slot_id.clone() {
            if let Some(slot) = state
                .workspace
                .timetable
                .iter_mut()
                .find(|s| s.id == edit_id)
            {
                slot.day_of_week = dow;
                slot.start_minute = start_min;
                slot.end_minute = end_min;
                slot.title = title;
                slot.subject_id = subject_id;
                slot.room = room;
                slot.lecturer = lecturer;
                slot.color = color;
                slot.note = note;
            }
        } else {
            state.workspace.timetable.push(TimetableSlot {
                id: new_id(),
                day_of_week: dow,
                start_minute: start_min,
                end_minute: end_min,
                title,
                subject_id,
                room,
                lecturer,
                color,
                note,
                extra: Default::default(),
            });
        }

        state.workspace.revisions.timetable =
            state.workspace.revisions.timetable.wrapping_add(1);
        match state.workspace.save_timetable() {
            Ok(()) => {
                state.study.timetable.modal_open = false;
                state.toasts.success("Đã lưu lịch học");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Lỗi lưu timetable.json", Some(err.to_string()));
            }
        }
    }
}

fn format_minutes_hhmm(mins: u16) -> String {
    let clamped = mins.min(1439);
    format!("{:02}:{:02}", clamped / 60, clamped % 60)
}

fn parse_hhmm_minutes(s: &str) -> Option<u16> {
    let trimmed = s.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    let h: u16 = h_str.trim().parse().ok()?;
    let m: u16 = m_str.trim().parse().ok()?;
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}
