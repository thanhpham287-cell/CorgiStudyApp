//! Library file manager per subject & subfolder with OS drag-and-drop import,
//! manual path import, macOS `open` / Finder `open -R`, and safe move to `Trash/`.

use std::path::Path;

use corgi_core::{now_ms, STANDARD_LIBRARY_SUBFOLDERS};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, Modal, Palette, Tag, UiExt, UiMetrics,
};
use egui::{RichText, ScrollArea, Stroke, TextEdit, Ui};

use crate::state::AppState;
use crate::views::study_state::{
    expand_tilde, file_manager_label, format_timestamp_vi, open_path_in_os, parse_hex_color,
    reveal_path_in_file_manager, subfolder_display_name,
};

#[derive(Clone)]
enum FileRowAction {
    OpenExternal(String),
    RevealInFinder(String),
    EditNote(String),
    SetStatus { file_id: String, status: String },
    MoveToTrash(String),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    // Handle OS drag-and-drop files anywhere on this view
    handle_dropped_files(ui.ctx(), state);
    let hovering_files = !ui.ctx().input(|i| i.raw.hovered_files.is_empty());

    // Header + search
    ui.horizontal(|ui| {
        ui.section_title("Thư viện Tài liệu & Học liệu");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                TextEdit::singleline(&mut state.study.files.search_query)
                    .hint_text(format!("{} Tìm tên tệp, ghi chú...", icons::SEARCH))
                    .desired_width(240.0),
            );
        });
    });
    ui.space_sm();

    // Subject & Subfolder filter bar
    Card::new()
        .padding(egui::Margin::symmetric(14.0, 10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.muted_label("Môn học:");
                let current_subj_text = state
                    .selected_subject_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Tất cả môn học".to_string());

                egui::ComboBox::from_id_salt("files_subject_selector")
                    .selected_text(current_subj_text)
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.selected_subject_id.is_none(), "Tất cả môn học")
                            .clicked()
                        {
                            state.selected_subject_id = None;
                        }
                        for subj in &state.workspace.subjects {
                            let sel =
                                state.selected_subject_id.as_deref() == Some(subj.id.as_str());
                            if ui.selectable_label(sel, &subj.name).clicked() {
                                state.selected_subject_id = Some(subj.id.clone());
                            }
                        }
                    });

                ui.separator();
                ui.muted_label("Trạng thái:");
                for (code, label) in [
                    (None, "Tất cả"),
                    (Some("chua-xem"), "Chưa xem"),
                    (Some("dang-hoc"), "Đang học"),
                    (Some("da-xong"), "Đã xong"),
                ] {
                    let sel = state.study.files.status_filter.as_deref() == code;
                    if ui.selectable_label(sel, label).clicked() {
                        state.study.files.status_filter = code.map(ToOwned::to_owned);
                    }
                }
            });

            ui.space_xs();
            ui.horizontal_wrapped(|ui| {
                ui.muted_label("Thư mục con:");
                let all_sub = state.study.files.selected_subfolder.is_none();
                if Tag::new("Tất cả")
                    .selected(all_sub)
                    .show(ui)
                    .response
                    .clicked()
                {
                    state.study.files.selected_subfolder = None;
                }
                for sub in STANDARD_LIBRARY_SUBFOLDERS {
                    let sel = state.study.files.selected_subfolder.as_deref() == Some(sub);
                    if Tag::new(subfolder_display_name(sub))
                        .selected(sel)
                        .color(p.primary)
                        .show(ui)
                        .response
                        .clicked()
                    {
                        state.study.files.selected_subfolder = if sel {
                            None
                        } else {
                            Some(sub.to_string())
                        };
                        state.study.files.import_subfolder = sub.to_string();
                    }
                }
            });
        });

    ui.space_sm();

    // Drag & Drop Zone + Manual Path Import Card
    let drop_border = if hovering_files { p.primary } else { p.border };
    let drop_fill = if hovering_files {
        corgi_ui::with_alpha(p.primary, if p.is_dark { 38 } else { 22 })
    } else {
        p.card
    };

    Card::new()
        .fill(drop_fill)
        .border_color(drop_border)
        .padding(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::icon_label(ui, icons::UPLOAD, m.font_lg, p.primary);
                if hovering_files {
                    ui.strong_label("Thả tệp vào đây để nhập ngay vào thư viện môn học!");
                } else {
                    ui.strong_label("Kéo & thả tệp từ Finder vào cửa sổ hoặc nhập đường dẫn bên dưới");
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(
                        &mut state.study.files.copy_into_library,
                        "Sao chép vào Library/ (khuyên dùng)",
                    );

                    egui::ComboBox::from_id_salt("files_import_subfolder")
                        .selected_text(subfolder_display_name(&state.study.files.import_subfolder))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for sub in STANDARD_LIBRARY_SUBFOLDERS {
                                let sel = state.study.files.import_subfolder == sub;
                                if ui
                                    .selectable_label(sel, subfolder_display_name(sub))
                                    .clicked()
                                {
                                    state.study.files.import_subfolder = sub.to_string();
                                }
                            }
                        });
                    ui.muted_label("Đích:");
                });
            });

            ui.space_xs();
            ui.horizontal(|ui| {
                let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let input_resp = ui.add(
                    TextEdit::singleline(&mut state.study.files.manual_path_input)
                        .hint_text("Nhập đường dẫn tệp (VD: ~/Downloads/Bai_giang_chuong_1.pdf)...")
                        .desired_width((ui.available_width() - 125.0).max(160.0)),
                );

                let import_btn = egui::Button::new(
                    RichText::new(format!("{} Nhập tệp", icons::PLUS))
                        .color(p.on_primary)
                        .strong(),
                )
                .fill(p.primary);

                if ui.add(import_btn).clicked() || (input_resp.lost_focus() && enter_pressed) {
                    import_manual_path(state);
                }
            });
        });

    ui.space_sm();

    // Filter file indices
    let query = state.study.files.search_query.trim().to_lowercase();
    let subj_filter = state.selected_subject_id.as_deref();
    let sub_filter = state.study.files.selected_subfolder.as_deref();
    let status_filter = state.study.files.status_filter.as_deref();

    let mut filtered_indices: Vec<usize> = state
        .workspace
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| match subj_filter {
            Some(sid) => f.subject_id.as_deref() == Some(sid),
            None => true,
        })
        .filter(|(_, f)| match sub_filter {
            Some(sf) => f.relative_path.contains(sf),
            None => true,
        })
        .filter(|(_, f)| match status_filter {
            Some(st) => f.status == st,
            None => true,
        })
        .filter(|(_, f)| {
            query.is_empty()
                || f.name.to_lowercase().contains(&query)
                || f.note.to_lowercase().contains(&query)
                || f.relative_path.to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect();

    filtered_indices.sort_by(|&a, &b| {
        state.workspace.files[b]
            .created_at
            .cmp(&state.workspace.files[a].created_at)
    });

    ui.horizontal(|ui| {
        ui.muted_label(format!("Hiển thị {} tệp tài liệu", filtered_indices.len()));
    });
    ui.space_xs();

    if filtered_indices.is_empty() {
        Card::new().elevated(false).show(ui, |ui| {
            ui.muted_label(
                "Chưa có tài liệu nào trong mục này. Hãy kéo-thả tệp PDF, DOCX, hình ảnh từ Finder vào cửa sổ!",
            );
        });
    } else {
        let mut action: Option<FileRowAction> = None;
        let row_height = 66.0;

        ScrollArea::vertical()
            .id_salt("files_virtual_list")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, filtered_indices.len(), |ui, range| {
                for row_i in range {
                    let idx = filtered_indices[row_i];
                    let file = &state.workspace.files[idx];
                    let subj = file
                        .subject_id
                        .as_deref()
                        .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid));
                    let file_icon = icon_for_filename(&file.name);

                    egui::Frame::none()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .rounding(egui::Rounding::same(m.radius_md))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                icons::icon_label(ui, file_icon, m.font_lg, p.primary);

                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong_label(&file.name);
                                        if let Some(s) = subj {
                                            let c = parse_hex_color(&s.color, p.secondary);
                                            ui.add(Badge::new(&s.name).color(c));
                                        }
                                        let (st_label, st_tone) = status_badge_meta(&file.status);
                                        ui.add(Badge::new(st_label).tone(st_tone));
                                    });

                                    let subtitle = if file.note.trim().is_empty() {
                                        format!(
                                            "{}  •  {}",
                                            file.relative_path,
                                            format_timestamp_vi(file.created_at)
                                        )
                                    } else {
                                        format!("Ghi chú: {}  •  {}", file.note, file.relative_path)
                                    };
                                    ui.label(
                                        RichText::new(subtitle)
                                            .size(m.font_xs)
                                            .color(p.text_muted),
                                    );
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icons::icon_button(
                                            ui,
                                            icons::TRASH,
                                            "Chuyển vào Thùng rác (Trash/)",
                                        )
                                        .clicked()
                                        {
                                            action = Some(FileRowAction::MoveToTrash(
                                                file.id.clone(),
                                            ));
                                        }

                                        if icons::icon_button(
                                            ui,
                                            icons::EDIT,
                                            "Ghi chú ngắn cho tệp",
                                        )
                                        .clicked()
                                        {
                                            action =
                                                Some(FileRowAction::EditNote(file.id.clone()));
                                        }

                                        if ui
                                            .small_button(format!(
                                                "{} {}",
                                                icons::FOLDER_OPEN,
                                                file_manager_label()
                                            ))
                                            .on_hover_text(
                                                "Hiển thị vị trí tệp trong trình quản lý tệp của hệ điều hành",
                                            )
                                            .clicked()
                                        {
                                            action = Some(FileRowAction::RevealInFinder(
                                                file.relative_path.clone(),
                                            ));
                                        }

                                        if ui
                                            .small_button(format!("{} Mở", icons::EXTERNAL_LINK))
                                            .on_hover_text(
                                                "Mở bằng ứng dụng mặc định của hệ điều hành",
                                            )
                                            .clicked()
                                        {
                                            action = Some(FileRowAction::OpenExternal(
                                                file.relative_path.clone(),
                                            ));
                                        }

                                        // Quick status cycle
                                        let next_status = next_file_status(&file.status);
                                        if ui
                                            .small_button("Đổi TT")
                                            .on_hover_text("Chuyển trạng thái: Chưa xem -> Đang học -> Đã xong")
                                            .clicked()
                                        {
                                            action = Some(FileRowAction::SetStatus {
                                                file_id: file.id.clone(),
                                                status: next_status.to_string(),
                                            });
                                        }
                                    },
                                );
                            });
                        });
                }
            });

        if let Some(act) = action {
            execute_file_action(state, act);
        }
    }

    render_file_note_modal(ui.ctx(), state, &p);
}

fn handle_dropped_files(ctx: &egui::Context, state: &mut AppState) {
    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    if dropped.is_empty() {
        return;
    }

    let subject_id = state.selected_subject_id.clone();
    let subfolder = state.study.files.import_subfolder.clone();
    let copy_into_lib = state.study.files.copy_into_library;

    let mut imported_count = 0usize;
    for df in dropped {
        if let Some(path) = df.path {
            match state.workspace.import_file(
                &path,
                subject_id.as_deref(),
                &subfolder,
                copy_into_lib,
            ) {
                Ok(_) => {
                    imported_count += 1;
                }
                Err(err) => {
                    state
                        .toasts
                        .error("Không thể nhập tệp kéo-thả", Some(err.to_string()));
                }
            }
        }
    }

    if imported_count > 0 {
        state
            .toasts
            .success(format!("Đã nhập {imported_count} tệp vào thư viện!"));
    }
}

fn import_manual_path(state: &mut AppState) {
    let raw = state.study.files.manual_path_input.trim();
    if raw.is_empty() {
        state.toasts.warning("Vui lòng nhập đường dẫn tệp cần thêm");
        return;
    }
    let path = expand_tilde(raw);
    let subject_id = state.selected_subject_id.clone();
    let subfolder = state.study.files.import_subfolder.clone();
    let copy_into_lib = state.study.files.copy_into_library;

    match state
        .workspace
        .import_file(&path, subject_id.as_deref(), &subfolder, copy_into_lib)
    {
        Ok(entry) => {
            state.study.files.manual_path_input.clear();
            state
                .toasts
                .success(format!("Đã nhập tệp \"{}\"", entry.name));
        }
        Err(err) => {
            state
                .toasts
                .error("Không tìm thấy hoặc không đọc được tệp", Some(err.to_string()));
        }
    }
}

fn execute_file_action(state: &mut AppState, action: FileRowAction) {
    match action {
        FileRowAction::OpenExternal(stored_path) => match state.workspace.resolve_stored_path(&stored_path) {
            Ok(full) => {
                if !full.exists() {
                    state.toasts.error(
                        "Tệp không tồn tại trên ổ đĩa",
                        Some(full.to_string_lossy().to_string()),
                    );
                    return;
                }
                if let Err(err) = open_path_in_os(&full) {
                    state
                        .toasts
                        .error("Không thể mở tệp ngoài", Some(err.to_string()));
                }
            }
            Err(err) => {
                state
                    .toasts
                    .error("Đường dẫn tệp không hợp lệ", Some(err.to_string()));
            }
        },
        FileRowAction::RevealInFinder(stored_path) => {
            match state.workspace.resolve_stored_path(&stored_path) {
                Ok(full) => {
                    if !full.exists() {
                        state.toasts.error(
                            "Không tìm thấy tệp trên ổ đĩa",
                            Some(full.to_string_lossy().to_string()),
                        );
                        return;
                    }
                    if let Err(err) = reveal_path_in_file_manager(&full) {
                        state
                            .toasts
                            .error("Không thể mở trình quản lý tệp", Some(err.to_string()));
                    }
                }
                Err(err) => {
                    state
                        .toasts
                        .error("Đường dẫn tệp không hợp lệ", Some(err.to_string()));
                }
            }
        }
        FileRowAction::EditNote(file_id) => {
            if let Some(f) = state.workspace.files.iter().find(|f| f.id == file_id) {
                state.study.files.editing_note_file_id = Some(f.id.clone());
                state.study.files.edit_note_buf = f.note.clone();
            }
        }
        FileRowAction::SetStatus { file_id, status } => {
            if let Some(f) = state.workspace.files.iter_mut().find(|f| f.id == file_id) {
                f.status = status;
                f.updated_at = now_ms();
            }
            state.workspace.revisions.files = state.workspace.revisions.files.wrapping_add(1);
            let _ = state.workspace.save_files();
        }
        FileRowAction::MoveToTrash(file_id) => match state.workspace.move_file_to_trash(&file_id) {
            Ok(Some(_)) => {
                state
                    .toasts
                    .info("Đã chuyển tệp vào thư mục Trash/ của Workspace");
            }
            Ok(None) => {
                state
                    .toasts
                    .info("Đã gỡ liên kết tệp ngoài (giữ nguyên tệp gốc)");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Không thể chuyển tệp vào Trash", Some(err.to_string()));
            }
        },
    }
}

fn render_file_note_modal(ctx: &egui::Context, state: &mut AppState, p: &Palette) {
    let Some(fid) = state.study.files.editing_note_file_id.clone() else {
        return;
    };

    let mut open = true;
    let mut save_clicked = false;

    Modal::new("edit_file_note_modal", &mut open)
        .heading("Ghi chú cho tệp tài liệu")
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Lưu ghi chú", icons::SAVE))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(btn).clicked() {
                save_clicked = true;
            }
        })
        .show(ctx, |ui| {
            ui.add(
                TextEdit::multiline(&mut state.study.files.edit_note_buf)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("VD: Đọc kỹ chương 2 & chương 4 cho kỳ thi giữa kỳ..."),
            );
        });

    if !open {
        state.study.files.editing_note_file_id = None;
        return;
    }

    if save_clicked {
        if let Some(f) = state.workspace.files.iter_mut().find(|f| f.id == fid) {
            f.note = state.study.files.edit_note_buf.trim().to_string();
            f.updated_at = now_ms();
        }
        state.workspace.revisions.files = state.workspace.revisions.files.wrapping_add(1);
        let _ = state.workspace.save_files();
        state.study.files.editing_note_file_id = None;
        state.toasts.success("Đã cập nhật ghi chú tài liệu");
    }
}

fn icon_for_filename(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => icons::FILE_IMAGE,
        "md" | "txt" | "pdf" | "doc" | "docx" | "ppt" | "pptx" => icons::FILE_TEXT,
        _ => icons::FILE,
    }
}

fn status_badge_meta(status: &str) -> (&'static str, BadgeTone) {
    match status {
        "dang-hoc" => ("Đang học", BadgeTone::Warning),
        "da-xong" => ("Đã xong", BadgeTone::Success),
        _ => ("Chưa xem", BadgeTone::Neutral),
    }
}

fn next_file_status(current: &str) -> &'static str {
    match current {
        "chua-xem" => "dang-hoc",
        "dang-hoc" => "da-xong",
        _ => "chua-xem",
    }
}
