//! Daily Notes & Subject Notes view with lazy `.md` loading, live GFM split preview,
//! and 1-click "Tạo nhanh Flashcard" from selected or entered excerpts.

use chrono::{Local, NaiveDate};
use corgi_core::{Flashcard, NoteIndexItem};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, DateBadge, MarkdownViewer, MiniCalendar, Modal, Palette, UiExt,
    UiMetrics,
};
use egui::{FontFamily, RichText, ScrollArea, TextEdit, Ui};

use crate::state::AppState;
use crate::views::study_state::{
    format_timestamp_vi, parse_hex_color, NoteEditorLayout, NotesSubTab,
};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let today = Local::now().date_naive();

    refresh_marked_dates_if_needed(state);

    // Top Header Bar
    ui.horizontal(|ui| {
        ui.section_title("Ghi chú & Sổ tay Markdown");
        ui.space_sm();

        let is_daily = state.study.notes.tab == NotesSubTab::Daily;
        if ui
            .selectable_label(is_daily, format!("{} Nhật ký hằng ngày", icons::FILE_TEXT))
            .clicked()
            && !is_daily
        {
            switch_notes_tab(state, NotesSubTab::Daily);
        }
        if ui
            .selectable_label(!is_daily, format!("{} Ghi chú môn học", icons::FOLDER_OPEN))
            .clicked()
            && is_daily
        {
            switch_notes_tab(state, NotesSubTab::SubjectNotes);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Layout mode selector
            for (layout_mode, label) in [
                (NoteEditorLayout::PreviewOnly, "Xem trước"),
                (NoteEditorLayout::Split, "Song song"),
                (NoteEditorLayout::EditorOnly, "Soạn thảo"),
            ] {
                if ui
                    .selectable_label(state.study.notes.layout == layout_mode, label)
                    .clicked()
                {
                    state.study.notes.layout = layout_mode;
                }
            }
            ui.muted_label("Chế độ khung:");
        });
    });

    ui.space_sm();

    // Two-pane layout: Left sidebar (Calendar / Note list) + Right editor/preview
    let total_width = ui.available_width();
    let left_width = 276.0_f32.min((total_width * 0.34).max(230.0));
    let avail_height = ui.available_height().max(320.0);

    ui.horizontal(|ui| {
        ui.set_min_height(avail_height);

        // ── LEFT SIDEBAR ─────────────────────────────────────────────────────
        ui.vertical(|ui| {
            ui.set_width(left_width);
            ui.set_min_height(avail_height);

            match state.study.notes.tab {
                NotesSubTab::Daily => render_daily_sidebar(ui, state, today, &p, &m),
                NotesSubTab::SubjectNotes => render_subject_notes_sidebar(ui, state, &p, &m),
            }
        });

        ui.separator();

        // ── RIGHT EDITOR + LIVE PREVIEW ──────────────────────────────────────
        ui.vertical(|ui| {
            ui.set_min_width((ui.available_width()).max(200.0));
            ui.set_min_height(avail_height);
            render_note_workspace(ui, state, &p, &m);
        });
    });

    render_quick_flashcard_modal(ui.ctx(), state, &p, &m);
}

fn refresh_marked_dates_if_needed(state: &mut AppState) {
    let rev = state.workspace.revisions.notes;
    if state.study.notes.cached_notes_rev == rev {
        return;
    }
    let mut dates: Vec<NaiveDate> = state
        .workspace
        .notes_index
        .iter()
        .filter_map(|n| n.date.as_deref())
        .filter_map(|iso| NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok())
        .collect();
    dates.sort_unstable();
    dates.dedup();
    state.study.notes.marked_dates = dates;
    state.study.notes.cached_notes_rev = rev;
}

fn switch_notes_tab(state: &mut AppState, next_tab: NotesSubTab) {
    save_if_dirty(state);
    state.study.notes.unload_buffer();
    state.study.notes.tab = next_tab;
}

fn save_if_dirty(state: &mut AppState) {
    if !state.study.notes.dirty {
        return;
    }
    if let Some(note_id) = state.study.notes.open_note_id.clone() {
        let content = state.study.notes.editor_buffer.clone();
        match state.workspace.save_note_content(&note_id, &content) {
            Ok(()) => {
                state.study.notes.dirty = false;
            }
            Err(err) => {
                state
                    .toasts
                    .error("Không thể lưu ghi chú", Some(err.to_string()));
            }
        }
    }
}

fn open_existing_note(state: &mut AppState, item: &NoteIndexItem) {
    if state.study.notes.open_note_id.as_deref() == Some(item.id.as_str()) {
        return;
    }
    save_if_dirty(state);
    state.study.notes.unload_buffer();

    match state.workspace.load_note_content(item) {
        Ok(body) => {
            state.study.notes.open_note_id = Some(item.id.clone());
            state.study.notes.editor_buffer = body;
            state.study.notes.dirty = false;
            if let Some(ref date_iso) = item.date {
                if let Ok(d) = NaiveDate::parse_from_str(date_iso, "%Y-%m-%d") {
                    state.study.notes.selected_date = d;
                    state.study.notes.visible_month = d;
                }
            }
        }
        Err(err) => {
            state
                .toasts
                .error("Không thể đọc tệp Markdown", Some(err.to_string()));
        }
    }
}

fn open_or_create_daily(state: &mut AppState, date: NaiveDate) {
    save_if_dirty(state);
    state.study.notes.unload_buffer();
    state.study.notes.selected_date = date;
    state.study.notes.visible_month = date;

    let iso = date.format("%Y-%m-%d").to_string();
    match state.workspace.get_or_create_daily_note(&iso) {
        Ok((item, body)) => {
            state.study.notes.open_note_id = Some(item.id);
            state.study.notes.editor_buffer = body;
            state.study.notes.dirty = false;
        }
        Err(err) => {
            state
                .toasts
                .error("Lỗi tạo/mở Daily Note", Some(err.to_string()));
        }
    }
}

fn render_daily_sidebar(
    ui: &mut Ui,
    state: &mut AppState,
    today: NaiveDate,
    p: &Palette,
    m: &UiMetrics,
) {
    ui.horizontal(|ui| {
        ui.add(
            DateBadge::new(state.study.notes.selected_date)
                .today(state.study.notes.selected_date == today)
                .selected(true),
        );
        ui.vertical(|ui| {
            ui.strong_label(
                state
                    .study
                    .notes
                    .selected_date
                    .format("Ngày %d/%m/%Y")
                    .to_string(),
            );
            ui.horizontal(|ui| {
                if ui.small_button("Hôm nay").clicked() {
                    open_or_create_daily(state, today);
                }
                if ui.small_button("Mở / Tạo ngày này").clicked() {
                    let d = state.study.notes.selected_date;
                    open_or_create_daily(state, d);
                }
            });
        });
    });

    ui.space_sm();

    let marked_snapshot = state.study.notes.marked_dates.clone();
    let selected_date = state.study.notes.selected_date;
    let clicked_day = MiniCalendar::new(&mut state.study.notes.visible_month, selected_date)
        .today(today)
        .marked_dates(&marked_snapshot)
        .show(ui);

    if let Some(day) = clicked_day {
        open_or_create_daily(state, day);
    }

    ui.space_sm();
    ui.add(
        TextEdit::singleline(&mut state.study.notes.search_query)
            .hint_text(format!("{} Tìm nhật ký...", icons::SEARCH))
            .desired_width(f32::INFINITY),
    );
    ui.space_xs();

    let query = state.study.notes.search_query.trim().to_lowercase();
    let mut daily_indices: Vec<usize> = state
        .workspace
        .notes_index
        .iter()
        .enumerate()
        .filter(|(_, n)| n.date.is_some())
        .filter(|(_, n)| {
            query.is_empty()
                || n.title.to_lowercase().contains(&query)
                || n.date
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect();

    daily_indices.sort_by(|&a, &b| {
        let da = state.workspace.notes_index[a].date.as_deref().unwrap_or("");
        let db = state.workspace.notes_index[b].date.as_deref().unwrap_or("");
        db.cmp(da)
    });

    ui.muted_label(format!("Nhật ký đã lưu ({})", daily_indices.len()));
    ui.space_xs();

    let mut to_open: Option<NoteIndexItem> = None;
    let row_h = 46.0;
    ScrollArea::vertical()
        .id_salt("daily_notes_list")
        .auto_shrink([false, false])
        .show_rows(ui, row_h, daily_indices.len(), |ui, row_range| {
            for row_idx in row_range {
                let idx = daily_indices[row_idx];
                let note = &state.workspace.notes_index[idx];
                let is_open = state.study.notes.open_note_id.as_deref() == Some(note.id.as_str());
                let fill = if is_open {
                    corgi_ui::with_alpha(p.primary, if p.is_dark { 42 } else { 26 })
                } else {
                    p.card
                };
                let border = if is_open { p.primary } else { p.border };

                let resp = egui::Frame::none()
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0_f32, border))
                    .rounding(egui::Rounding::same(m.radius_sm))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&note.title)
                                    .size(m.font_sm)
                                    .color(if is_open { p.primary } else { p.text_strong })
                                    .strong(),
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "Cập nhật: {}",
                                format_timestamp_vi(note.updated_at)
                            ))
                            .size(m.font_xs)
                            .color(p.text_muted),
                        );
                    })
                    .response
                    .interact(egui::Sense::click());

                if resp.clicked() {
                    to_open = Some(note.clone());
                }
            }
        });

    if let Some(item) = to_open {
        open_existing_note(state, &item);
    }
}

fn render_subject_notes_sidebar(
    ui: &mut Ui,
    state: &mut AppState,
    p: &Palette,
    m: &UiMetrics,
) {
    // Subject selector synced with `state.selected_subject_id`
    Card::new()
        .padding(egui::Margin::same(10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.muted_label("Lọc theo môn học");
            let current_subj_label = state
                .selected_subject_id
                .as_deref()
                .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Tất cả môn học".to_string());

            egui::ComboBox::from_id_salt("notes_subject_filter")
                .selected_text(current_subj_label)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(state.selected_subject_id.is_none(), "Tất cả môn học")
                        .clicked()
                    {
                        state.selected_subject_id = None;
                    }
                    for subj in &state.workspace.subjects {
                        let selected =
                            state.selected_subject_id.as_deref() == Some(subj.id.as_str());
                        if ui.selectable_label(selected, &subj.name).clicked() {
                            state.selected_subject_id = Some(subj.id.clone());
                        }
                    }
                });

            ui.space_xs();
            ui.muted_label("Tạo ghi chú môn học mới");
            let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let title_resp = ui.add(
                TextEdit::singleline(&mut state.study.notes.new_subject_note_title)
                    .hint_text("Tiêu đề ghi chú mới...")
                    .desired_width(f32::INFINITY),
            );
            let create_clicked = ui
                .add_sized(
                    [ui.available_width(), m.control_height],
                    egui::Button::new(format!("{} Tạo ghi chú Markdown", icons::PLUS)),
                )
                .clicked()
                || (title_resp.lost_focus() && enter_pressed);

            if create_clicked {
                let title = state.study.notes.new_subject_note_title.trim().to_string();
                if title.is_empty() {
                    state.toasts.warning("Vui lòng nhập tiêu đề ghi chú");
                } else {
                    save_if_dirty(state);
                    state.study.notes.unload_buffer();
                    let sid = state.selected_subject_id.clone();
                    match state
                        .workspace
                        .create_subject_note(sid.as_deref(), title, "")
                    {
                        Ok(created) => {
                            state.study.notes.new_subject_note_title.clear();
                            if let Ok(body) = state.workspace.load_note_content(&created) {
                                state.study.notes.open_note_id = Some(created.id);
                                state.study.notes.editor_buffer = body;
                            }
                            state.toasts.success("Đã tạo ghi chú môn học mới");
                        }
                        Err(err) => {
                            state
                                .toasts
                                .error("Lỗi tạo ghi chú", Some(err.to_string()));
                        }
                    }
                }
            }
        });

    ui.space_sm();
    ui.add(
        TextEdit::singleline(&mut state.study.notes.search_query)
            .hint_text(format!("{} Tìm tiêu đề ghi chú...", icons::SEARCH))
            .desired_width(f32::INFINITY),
    );
    ui.space_xs();

    let query = state.study.notes.search_query.trim().to_lowercase();
    let subj_filter = state.selected_subject_id.as_deref();
    let mut note_indices: Vec<usize> = state
        .workspace
        .notes_index
        .iter()
        .enumerate()
        .filter(|(_, n)| n.date.is_none())
        .filter(|(_, n)| match subj_filter {
            Some(sid) => n.subject_id.as_deref() == Some(sid),
            None => true,
        })
        .filter(|(_, n)| query.is_empty() || n.title.to_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect();

    note_indices.sort_by(|&a, &b| {
        state.workspace.notes_index[b]
            .updated_at
            .cmp(&state.workspace.notes_index[a].updated_at)
    });

    ui.muted_label(format!("Danh sách ghi chú ({})", note_indices.len()));
    ui.space_xs();

    let mut to_open: Option<NoteIndexItem> = None;
    let row_h = 54.0;
    ScrollArea::vertical()
        .id_salt("subject_notes_list")
        .auto_shrink([false, false])
        .show_rows(ui, row_h, note_indices.len(), |ui, row_range| {
            for row_idx in row_range {
                let idx = note_indices[row_idx];
                let note = &state.workspace.notes_index[idx];
                let is_open = state.study.notes.open_note_id.as_deref() == Some(note.id.as_str());
                let subj_info = note
                    .subject_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid));

                let fill = if is_open {
                    corgi_ui::with_alpha(p.primary, if p.is_dark { 42 } else { 26 })
                } else {
                    p.card
                };
                let border = if is_open { p.primary } else { p.border };

                let resp = egui::Frame::none()
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0_f32, border))
                    .rounding(egui::Rounding::same(m.radius_sm))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(&note.title)
                                .size(m.font_sm)
                                .color(if is_open { p.primary } else { p.text_strong })
                                .strong(),
                        );
                        ui.horizontal(|ui| {
                            if let Some(subj) = subj_info {
                                let c = parse_hex_color(&subj.color, p.secondary);
                                ui.add(Badge::new(&subj.name).color(c));
                            } else {
                                ui.add(Badge::new("Chung").tone(BadgeTone::Neutral));
                            }
                            ui.label(
                                RichText::new(format_timestamp_vi(note.updated_at))
                                    .size(m.font_xs)
                                    .color(p.text_muted),
                            );
                        });
                    })
                    .response
                    .interact(egui::Sense::click());

                if resp.clicked() {
                    to_open = Some(note.clone());
                }
            }
        });

    if let Some(item) = to_open {
        open_existing_note(state, &item);
    }
}

fn render_note_workspace(ui: &mut Ui, state: &mut AppState, p: &Palette, m: &UiMetrics) {
    let Some(open_id) = state.study.notes.open_note_id.clone() else {
        Card::new()
            .heading("Chưa mở ghi chú nào")
            .subtitle("Tiết kiệm RAM: Nội dung tệp .md chỉ được nạp vào bộ nhớ khi bạn mở ghi chú.")
            .show(ui, |ui| {
                ui.space_sm();
                ui.muted_label(
                    "• Chọn một ngày trên lịch nhỏ bên trái để mở nhanh Daily Note hôm đó.\n\
                     • Hoặc chuyển sang tab \"Ghi chú môn học\" để ghi chép bài giảng bằng Markdown.\n\
                     • Bôi đen bất kỳ đoạn văn bản nào và bấm \"Tạo nhanh Flashcard\" để đưa ngay vào bộ thẻ SRS.",
                );
                ui.space_md();
                if ui
                    .button(format!("{} Mở Daily Note hôm nay", icons::FILE_TEXT))
                    .clicked()
                {
                    let today = Local::now().date_naive();
                    state.study.notes.tab = NotesSubTab::Daily;
                    open_or_create_daily(state, today);
                }
            });
        return;
    };

    let note_meta = state
        .workspace
        .notes_index
        .iter()
        .find(|n| n.id == open_id)
        .cloned();

    let Some(meta) = note_meta else {
        state.study.notes.unload_buffer();
        return;
    };

    // Action toolbar for the open note
    let mut trigger_save = false;
    let mut trigger_close = false;
    let mut trigger_trash = false;
    let mut trigger_flashcard = false;

    // Support Cmd+S / Ctrl+S while editing
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
        trigger_save = true;
    }

    Card::new()
        .padding(egui::Margin::symmetric(12.0, 10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.card_title(&meta.title);
                if state.study.notes.dirty {
                    ui.add(Badge::new("Chưa lưu *").tone(BadgeTone::Warning));
                } else {
                    ui.add(Badge::new("Đã lưu").tone(BadgeTone::Success));
                }
                if let Some(sid) = meta.subject_id.as_deref() {
                    if let Some(subj) = state.workspace.subjects.iter().find(|s| s.id == sid) {
                        let c = parse_hex_color(&subj.color, p.primary);
                        ui.add(Badge::new(&subj.name).color(c));
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_button(ui, icons::TRASH, "Chuyển ghi chú vào Thùng rác")
                        .clicked()
                    {
                        trigger_trash = true;
                    }
                    if icons::icon_button(ui, icons::CLOSE, "Đóng ghi chú & giải phóng bộ nhớ đệm")
                        .clicked()
                    {
                        trigger_close = true;
                    }
                    if ui
                        .button(format!("{} Lưu (⌘S)", icons::SAVE))
                        .clicked()
                    {
                        trigger_save = true;
                    }

                    let fc_btn = egui::Button::new(
                        RichText::new(format!("{} Tạo nhanh Flashcard", icons::PLUS))
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary);
                    if ui
                        .add(fc_btn)
                        .on_hover_text(
                            "Biến đoạn văn bản đang bôi đen (hoặc nhập mới) thành thẻ Flashcard SRS",
                        )
                        .clicked()
                    {
                        trigger_flashcard = true;
                    }
                });
            });
        });

    if trigger_save {
        let content = state.study.notes.editor_buffer.clone();
        match state.workspace.save_note_content(&open_id, &content) {
            Ok(()) => {
                state.study.notes.dirty = false;
                state.toasts.success("Đã lưu ghi chú Markdown");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Lỗi khi lưu ghi chú", Some(err.to_string()));
            }
        }
    }

    if trigger_flashcard {
        let excerpt = if !state.study.notes.last_selected_excerpt.trim().is_empty() {
            state.study.notes.last_selected_excerpt.trim().to_string()
        } else {
            extract_fallback_excerpt(&state.study.notes.editor_buffer)
        };
        state.study.notes.fc_front = excerpt;
        state.study.notes.fc_back.clear();
        state.study.notes.fc_subject_id = meta
            .subject_id
            .clone()
            .or_else(|| state.selected_subject_id.clone());
        state.study.notes.fc_deck = meta.title.clone();
        state.study.notes.flashcard_modal_open = true;
    }

    if trigger_close {
        save_if_dirty(state);
        state.study.notes.unload_buffer();
        return;
    }

    if trigger_trash {
        match state.workspace.move_note_to_trash(&open_id) {
            Ok(_) => {
                state.study.notes.unload_buffer();
                state.toasts.info("Đã chuyển ghi chú vào Thùng rác");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Không thể xóa ghi chú", Some(err.to_string()));
            }
        }
        return;
    }

    ui.space_sm();

    // Split / Single Editor + Live MarkdownViewer
    let body_height = ui.available_height().max(240.0);
    match state.study.notes.layout {
        NoteEditorLayout::EditorOnly => {
            render_markdown_editor_pane(ui, state, ui.available_width(), body_height, p, m);
        }
        NoteEditorLayout::PreviewOnly => {
            render_markdown_preview_pane(ui, state, ui.available_width(), body_height, p, m);
        }
        NoteEditorLayout::Split => {
            let gap = m.space_md;
            let half_w = ((ui.available_width() - gap) * 0.5).max(160.0);
            ui.horizontal(|ui| {
                render_markdown_editor_pane(ui, state, half_w, body_height, p, m);
                ui.add_space(gap);
                render_markdown_preview_pane(ui, state, half_w, body_height, p, m);
            });
        }
    }
}

fn render_markdown_editor_pane(
    ui: &mut Ui,
    state: &mut AppState,
    width: f32,
    height: f32,
    p: &Palette,
    m: &UiMetrics,
) {
    egui::Frame::none()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .rounding(egui::Rounding::same(m.radius_lg))
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width((width - 24.0).max(120.0));
            ui.set_min_height((height - 24.0).max(180.0));

            ui.horizontal(|ui| {
                ui.muted_label("Markdown (Bôi đen chữ để tạo nhanh Flashcard)");
                if !state.study.notes.last_selected_excerpt.is_empty() {
                    ui.add(Badge::new("Đã chọn đoạn trích").tone(BadgeTone::Info));
                }
            });
            ui.space_xs();

            ScrollArea::vertical()
                .id_salt("note_md_editor_scroll")
                .auto_shrink([false, false])
                .max_height((height - 56.0).max(140.0))
                .show(ui, |ui| {
                    let output = TextEdit::multiline(&mut state.study.notes.editor_buffer)
                        .font(egui::FontId::new(m.font_mono, FontFamily::Monospace))
                        .desired_width(f32::INFINITY)
                        .desired_rows(22)
                        .frame(false)
                        .lock_focus(true)
                        .show(ui);

                    if output.response.changed() {
                        state.study.notes.dirty = true;
                    }

                    if let Some(range) = output.cursor_range {
                        let [start, end] = range.sorted_cursors();
                        if start.ccursor.index < end.ccursor.index {
                            let selected = slice_by_char_range(
                                &state.study.notes.editor_buffer,
                                start.ccursor.index,
                                end.ccursor.index,
                            );
                            if !selected.trim().is_empty() {
                                state.study.notes.last_selected_excerpt = selected.to_string();
                            }
                        }
                    }
                });
        });
}

fn render_markdown_preview_pane(
    ui: &mut Ui,
    state: &AppState,
    width: f32,
    height: f32,
    p: &Palette,
    m: &UiMetrics,
) {
    egui::Frame::none()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .rounding(egui::Rounding::same(m.radius_lg))
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width((width - 28.0).max(120.0));
            ui.set_min_height((height - 28.0).max(180.0));

            ui.muted_label("Xem trước trực tiếp (GFM)");
            ui.space_xs();

            ScrollArea::vertical()
                .id_salt("note_md_preview_scroll")
                .auto_shrink([false, false])
                .max_height((height - 58.0).max(140.0))
                .show(ui, |ui| {
                    MarkdownViewer::new().show(ui, &state.study.notes.editor_buffer);
                });
        });
}

fn render_quick_flashcard_modal(
    ctx: &egui::Context,
    state: &mut AppState,
    p: &Palette,
    _m: &UiMetrics,
) {
    if !state.study.notes.flashcard_modal_open {
        return;
    }

    let mut open = state.study.notes.flashcard_modal_open;
    let mut save_clicked = false;

    Modal::new("quick_flashcard_from_note", &mut open)
        .heading("Tạo nhanh Flashcard từ ghi chú")
        .subtitle("Lưu trực tiếp vào bộ thẻ ôn tập ngắt quãng (SRS)")
        .max_width(500.0)
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Lưu Flashcard", icons::CHECK))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(btn).clicked() {
                save_clicked = true;
            }
        })
        .show(ctx, |ui| {
            ui.strong_label("Mặt trước (Câu hỏi / Khái niệm trích xuất)");
            ui.add(
                TextEdit::multiline(&mut state.study.notes.fc_front)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Nhập nội dung mặt trước hoặc câu hỏi..."),
            );

            ui.space_sm();
            ui.strong_label("Mặt sau (Đáp án / Giải thích — Tùy chọn)");
            ui.add(
                TextEdit::multiline(&mut state.study.notes.fc_back)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("Nhập đáp án mặt sau (để trống nếu là thẻ ghi nhớ 1 mặt)..."),
            );

            ui.space_sm();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.muted_label("Môn học liên kết");
                    let subj_name = state
                        .study
                        .notes
                        .fc_subject_id
                        .as_deref()
                        .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "Không gắn môn".to_string());

                    egui::ComboBox::from_id_salt("quick_fc_subject")
                        .selected_text(subj_name)
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    state.study.notes.fc_subject_id.is_none(),
                                    "Không gắn môn",
                                )
                                .clicked()
                            {
                                state.study.notes.fc_subject_id = None;
                            }
                            for subj in &state.workspace.subjects {
                                let sel = state.study.notes.fc_subject_id.as_deref()
                                    == Some(subj.id.as_str());
                                if ui.selectable_label(sel, &subj.name).clicked() {
                                    state.study.notes.fc_subject_id = Some(subj.id.clone());
                                }
                            }
                        });
                });

                ui.vertical(|ui| {
                    ui.muted_label("Bộ thẻ (Deck)");
                    ui.add(
                        TextEdit::singleline(&mut state.study.notes.fc_deck)
                            .desired_width(f32::INFINITY)
                            .hint_text("Tên bộ thẻ..."),
                    );
                });
            });
        });

    state.study.notes.flashcard_modal_open = open;

    if save_clicked {
        let front = state.study.notes.fc_front.trim().to_string();
        if front.is_empty() {
            state
                .toasts
                .warning("Nội dung mặt trước Flashcard không được để trống");
            state.study.notes.flashcard_modal_open = true;
        } else {
            let back = {
                let b = state.study.notes.fc_back.trim();
                if b.is_empty() {
                    None
                } else {
                    Some(b.to_string())
                }
            };
            let source_label = state
                .study
                .notes
                .fc_subject_id
                .as_deref()
                .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                .map(|s| format!("Môn: {}", s.name))
                .or_else(|| {
                    let d = state.study.notes.fc_deck.trim();
                    if d.is_empty() {
                        None
                    } else {
                        Some(format!("Ghi chú: {d}"))
                    }
                });

            let mut card = Flashcard::new(front, back, source_label);
            card.subject_id = state.study.notes.fc_subject_id.clone();
            let deck_trimmed = state.study.notes.fc_deck.trim();
            if !deck_trimmed.is_empty() {
                card.deck = Some(deck_trimmed.to_string());
            }

            state.workspace.flashcards.push(card);
            state.workspace.revisions.flashcards =
                state.workspace.revisions.flashcards.wrapping_add(1);
            match state.workspace.save_flashcards() {
                Ok(()) => {
                    state.study.notes.flashcard_modal_open = false;
                    state.study.notes.last_selected_excerpt.clear();
                    state
                        .toasts
                        .success("Đã tạo Flashcard mới từ ghi chú!");
                }
                Err(err) => {
                    state
                        .toasts
                        .error("Không thể lưu flashcards.json", Some(err.to_string()));
                }
            }
        }
    }
}

fn slice_by_char_range(s: &str, start_char: usize, end_char: usize) -> &str {
    if start_char >= end_char {
        return "";
    }
    let mut start_byte = s.len();
    let mut end_byte = s.len();
    for (char_idx, (byte_idx, _)) in s.char_indices().enumerate() {
        if char_idx == start_char {
            start_byte = byte_idx;
        }
        if char_idx == end_char {
            end_byte = byte_idx;
            break;
        }
    }
    if start_byte <= end_byte && end_byte <= s.len() {
        &s[start_byte..end_byte]
    } else {
        ""
    }
}

fn extract_fallback_excerpt(markdown: &str) -> String {
    markdown
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_start_matches("- ").trim().to_string())
        .unwrap_or_default()
}
