//! Settings & Maintenance view: Workspace folder configuration, Theme & Font scale,
//! SRS algorithm, Local Lo-fi folder scanner + Audio cache cleaner, and `.zip` Backup/Restore.

use std::path::PathBuf;

use corgi_core::backup::{create_backup, list_backups, restore_backup};
use corgi_core::{default_workspace_root, SrsAlgorithm, ThemeMode as CoreThemeMode, Workspace};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, Modal, Palette, UiExt, UiMetrics,
};
use egui::{Color32, RichText, Slider, Stroke, TextEdit, Ui};

use crate::state::AppState;
use crate::views::study_state::{
    expand_tilde, file_manager_label, format_bytes, format_timestamp_vi, open_path_in_os,
    reveal_path_in_file_manager,
};

#[derive(Clone)]
enum BackupRowAction {
    RevealInFinder(PathBuf),
    AskRestore(PathBuf),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());

    ensure_settings_view_initialized(state);

    ui.horizontal(|ui| {
        ui.section_title("Cài đặt Hệ thống & Sao lưu Dữ liệu");
    });
    ui.space_sm();

    egui::ScrollArea::vertical()
        .id_salt("settings_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // ── 1. WORKSPACE PATH ────────────────────────────────────────────
            Card::new()
                .heading("1. Thư mục Không gian làm việc (Workspace)")
                .subtitle(
                    "Toàn bộ dữ liệu JSON, Markdown, Tài liệu và Backups nằm gọn trong một thư mục duy nhất.",
                )
                .accent_bar(p.primary)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.muted_label("Đang hoạt động:");
                        ui.add(
                            Badge::new(&state.workspace.root.to_string_lossy())
                                .tone(BadgeTone::Primary)
                                .icon(icons::FOLDER_OPEN),
                        );

                        if ui
                            .small_button(format!(
                                "{} Mở trong {}",
                                icons::EXTERNAL_LINK,
                                file_manager_label()
                            ))
                            .clicked()
                        {
                            let _ = open_path_in_os(&state.workspace.root);
                        }
                    });

                    ui.space_xs();
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut state.study.settings.workspace_path_input)
                                .hint_text("/Users/thanhpc/CorgiStudy")
                                .desired_width((ui.available_width() - 280.0).max(200.0)),
                        );

                        let switch_btn = egui::Button::new(
                            RichText::new(format!("{} Áp dụng thư mục", icons::CHECK))
                                .color(p.on_primary)
                                .strong(),
                        )
                        .fill(p.primary);
                        if ui.add(switch_btn).clicked() {
                            let target = expand_tilde(&state.study.settings.workspace_path_input);
                            switch_workspace_root(ui.ctx(), state, target);
                        }

                        if ui.button("Mặc định (~/CorgiStudy)").clicked() {
                            let def_root = default_workspace_root();
                            state.study.settings.workspace_path_input =
                                def_root.to_string_lossy().to_string();
                            switch_workspace_root(ui.ctx(), state, def_root);
                        }
                    });
                });

            ui.space_md();

            // ── 2. THEME, FONT SCALE & SRS ───────────────────────────────────
            Card::new()
                .heading("2. Giao diện, Cỡ chữ & Thuật toán Ôn tập")
                .subtitle("Tùy chỉnh màu sắc dịu mắt cho các phiên học dài và tỉ lệ hiển thị tiếng Việt.")
                .accent_bar(p.secondary)
                .show(ui, |ui| {
                    ui.strong_label("Chế độ màu sắc (Theme)");
                    ui.horizontal_wrapped(|ui| {
                        let cur_theme = state.workspace.settings.theme;
                        for (mode, label, desc) in [
                            (
                                CoreThemeMode::Light,
                                "Sáng (Warm Paper & Matcha)",
                                "Giấy kem ấm & xanh trà Matcha ban ngày",
                            ),
                            (
                                CoreThemeMode::Dark,
                                "Tối (Midnight Café)",
                                "Nâu cà phê trầm dịu mắt ban đêm",
                            ),
                            (
                                CoreThemeMode::Auto,
                                "Tự động (18h–6h)",
                                "Tự chuyển sang Midnight Café từ 18:00 đến 06:00",
                            ),
                        ] {
                            let selected = cur_theme == mode;
                            if ui
                                .selectable_label(selected, label)
                                .on_hover_text(desc)
                                .clicked()
                                && !selected
                            {
                                state.workspace.settings.theme = mode;
                                save_settings_and_sync_theme(ui.ctx(), state);
                            }
                        }
                    });

                    ui.space_sm();
                    ui.strong_label("Tỉ lệ cỡ chữ (Font Scale)");
                    ui.horizontal(|ui| {
                        let mut font_scale =
                            (state.workspace.settings.font_size / 14.0).clamp(0.75, 1.60);
                        let slider = Slider::new(&mut font_scale, 0.80..=1.45)
                            .step_by(0.05)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0));

                        if ui.add(slider).changed() {
                            state.workspace.settings.font_size = (14.0 * font_scale * 10.0).round() / 10.0;
                            save_settings_and_sync_theme(ui.ctx(), state);
                        }

                        ui.muted_label(format!(
                            "({:.1} pt)",
                            state.workspace.settings.font_size
                        ));

                        if ui.small_button("Mặc định 100%").clicked() {
                            state.workspace.settings.font_size = 14.0;
                            save_settings_and_sync_theme(ui.ctx(), state);
                        }
                    });

                    ui.space_sm();
                    ui.strong_label("Thuật toán Lặp lại Ngắt quãng (Flashcards SRS)");
                    ui.horizontal_wrapped(|ui| {
                        let cur_srs = state.workspace.settings.srs_algorithm;
                        if ui
                            .selectable_label(
                                cur_srs == SrsAlgorithm::Sm2,
                                "SM-2 (SuperMemo-2 chuẩn)",
                            )
                            .clicked()
                            && cur_srs != SrsAlgorithm::Sm2
                        {
                            state.workspace.settings.srs_algorithm = SrsAlgorithm::Sm2;
                            save_settings_only(state);
                            state.toasts.info("Đã chọn thuật toán SM-2");
                        }
                        if ui
                            .selectable_label(
                                cur_srs == SrsAlgorithm::Fsrs,
                                "FSRS (Free Spaced Repetition Scheduler)",
                            )
                            .clicked()
                            && cur_srs != SrsAlgorithm::Fsrs
                        {
                            state.workspace.settings.srs_algorithm = SrsAlgorithm::Fsrs;
                            save_settings_only(state);
                            state.toasts.info("Đã chọn thuật toán FSRS");
                        }
                    });
                });

            ui.space_md();

            // ── 3. LOCAL LO-FI FOLDER & AUDIO CACHE ──────────────────────────
            let audio_snap = state.audio.state();
            Card::new()
                .heading("3. Nhạc Lo-fi Offline & Bộ nhớ đệm Âm thanh")
                .subtitle("Quét thư mục nhạc MP3/WAV/OGG/FLAC trên máy và kiểm soát dung lượng Cache/audio/.")
                .accent_bar(p.info)
                .show(ui, |ui| {
                    ui.strong_label("Thư mục nhạc Lo-fi nội bộ");
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut state.study.settings.lofi_folder_input)
                                .hint_text("VD: ~/Music/LofiStudy...")
                                .desired_width((ui.available_width() - 175.0).max(180.0)),
                        );

                        let scan_btn = egui::Button::new(
                            RichText::new(format!("{} Quét nhạc", icons::REFRESH))
                                .color(p.on_primary)
                                .strong(),
                        )
                        .fill(p.primary);

                        if ui.add(scan_btn).clicked() {
                            scan_lofi_folder(state);
                        }
                    });

                    ui.space_xs();
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            Badge::new(&format!(
                                "Danh sách phát hiện tại: {} bài",
                                audio_snap.playlist_len
                            ))
                            .tone(BadgeTone::Info),
                        );
                        if let Some(ref track) = audio_snap.current_track_name {
                            ui.add(
                                Badge::new(&format!("Đang chọn: {track}"))
                                    .tone(BadgeTone::Success),
                            );
                        }

                        if ui
                            .checkbox(
                                &mut state
                                    .workspace
                                    .settings
                                    .audio_presets
                                    .fade_out_on_pomodoro_end,
                                "Tự động nhỏ dần nhạc Lo-fi khi hết phiên Pomodoro",
                            )
                            .changed()
                        {
                            save_settings_only(state);
                        }
                    });

                    ui.space_sm();
                    ui.separator();
                    ui.space_xs();

                    let cache_bytes = state.audio.cache_size_bytes();
                    let cache_text = format!(
                        "{} / giới hạn {}",
                        format_bytes(cache_bytes),
                        format_bytes(audio_snap.max_cache_bytes)
                    );

                    ui.horizontal_wrapped(|ui| {
                        ui.strong_label("Bộ nhớ đệm nhạc (Cache/audio):");
                        ui.add(Badge::new(&cache_text).tone(if cache_bytes > 0 {
                            BadgeTone::Warning
                        } else {
                            BadgeTone::Success
                        }));

                        let clean_btn = egui::Button::new(
                            RichText::new(format!("{} Dọn cache nhạc", icons::TRASH)).strong(),
                        );
                        if ui.add(clean_btn).clicked() {
                            match state.audio.clear_cache() {
                                Ok(()) => {
                                    let extra_freed =
                                        state.workspace.clear_audio_cache().unwrap_or(0);
                                    let total_freed = cache_bytes.saturating_add(extra_freed);
                                    state.toasts.success(format!(
                                        "Đã dọn sạch cache nhạc ({})",
                                        format_bytes(total_freed)
                                    ));
                                }
                                Err(err) => {
                                    state.toasts.error(
                                        "Không thể dọn cache nhạc",
                                        Some(err.to_string()),
                                    );
                                }
                            }
                        }
                    });
                });

            ui.space_md();

            // ── 4. ZIP BACKUP & RESTORE ──────────────────────────────────────
            Card::new()
                .heading("4. Sao lưu & Khôi phục dữ liệu (.zip)")
                .subtitle(
                    "Nén toàn bộ AppData, Notes, Library và Trash thành tệp .zip chuẩn Deflate an toàn.",
                )
                .accent_bar(p.success)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let create_btn = egui::Button::new(
                            RichText::new(format!(
                                "{} Tạo bản sao lưu (.zip) ngay",
                                icons::DOWNLOAD
                            ))
                            .color(p.on_primary)
                            .strong(),
                        )
                        .fill(p.primary);

                        if ui.add(create_btn).clicked() {
                            let _ = state.workspace.save_all();
                            match create_backup(&state.workspace.root, None) {
                                Ok(zip_path) => {
                                    refresh_backups_list(state);
                                    let fname = zip_path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("backup.zip");
                                    state
                                        .toasts
                                        .success(format!("Đã tạo bản sao lưu: {fname}"));
                                }
                                Err(err) => {
                                    state.toasts.error(
                                        "Không thể tạo bản sao lưu",
                                        Some(err.to_string()),
                                    );
                                }
                            }
                        }

                        if ui
                            .button(format!("{} Làm mới danh sách", icons::REFRESH))
                            .clicked()
                        {
                            refresh_backups_list(state);
                        }

                        if ui
                            .button(format!("{} Mở thư mục Backups", icons::FOLDER_OPEN))
                            .clicked()
                        {
                            let _ = open_path_in_os(&state.workspace.backups_dir());
                        }
                    });

                    ui.space_sm();

                    // Manual external zip restore input
                    ui.horizontal_wrapped(|ui| {
                        ui.muted_label("Khôi phục từ tệp .zip bất kỳ:");
                        ui.add(
                            TextEdit::singleline(
                                &mut state.study.settings.manual_restore_zip_input,
                            )
                            .hint_text("Nhập đường dẫn tệp .zip bên ngoài...")
                            .desired_width((ui.available_width() - 280.0).max(160.0)),
                        );
                        if ui
                            .button(format!("{} Khôi phục tệp này", icons::UPLOAD))
                            .clicked()
                        {
                            let raw = state.study.settings.manual_restore_zip_input.trim();
                            if raw.is_empty() {
                                state.toasts.warning("Vui lòng nhập đường dẫn tệp .zip");
                            } else {
                                let path = expand_tilde(raw);
                                if !path.is_file() {
                                    state.toasts.error(
                                        "Không tìm thấy tệp .zip",
                                        Some(path.to_string_lossy().to_string()),
                                    );
                                } else {
                                    state.study.settings.pending_restore_zip = Some(path);
                                }
                            }
                        }
                    });

                    ui.space_sm();
                    ui.muted_label(format!(
                        "Các bản sao lưu trong Backups/ ({})",
                        state.study.settings.backups.len()
                    ));
                    ui.space_xs();

                    if state.study.settings.backups.is_empty() {
                        ui.muted_label(
                            "Chưa có tệp sao lưu .zip nào. Hãy nhấn \"Tạo bản sao lưu (.zip) ngay\" để bảo vệ dữ liệu học tập!",
                        );
                    } else {
                        let mut row_action: Option<BackupRowAction> = None;

                        for info in &state.study.settings.backups {
                            egui::Frame::none()
                                .fill(p.surface)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .rounding(egui::Rounding::same(m.radius_sm))
                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.strong_label(&info.file_name);
                                            ui.muted_label(format!(
                                                "Dung lượng: {}  •  Tạo lúc: {}",
                                                format_bytes(info.size_bytes),
                                                format_timestamp_vi(info.modified_ms)
                                            ));
                                        });

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(format!(
                                                        "{} Khôi phục",
                                                        icons::UPLOAD
                                                    ))
                                                    .clicked()
                                                {
                                                    row_action = Some(BackupRowAction::AskRestore(
                                                        info.path.clone(),
                                                    ));
                                                }
                                                if ui
                                                    .small_button(format!(
                                                        "{} Finder",
                                                        icons::FOLDER_OPEN
                                                    ))
                                                    .clicked()
                                                {
                                                    row_action =
                                                        Some(BackupRowAction::RevealInFinder(
                                                            info.path.clone(),
                                                        ));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }

                        if let Some(act) = row_action {
                            match act {
                                BackupRowAction::RevealInFinder(path) => {
                                    let _ = reveal_path_in_file_manager(&path);
                                }
                                BackupRowAction::AskRestore(path) => {
                                    state.study.settings.pending_restore_zip = Some(path);
                                }
                            }
                        }
                    }
                });

            ui.space_lg();
        });

    render_restore_confirm_modal(ui.ctx(), state, &p);
}

fn ensure_settings_view_initialized(state: &mut AppState) {
    let root_changed = state.study.settings.initialized_root.as_ref() != Some(&state.workspace.root);
    if root_changed {
        state.study.settings.initialized_root = Some(state.workspace.root.clone());
        state.study.settings.workspace_path_input =
            state.workspace.root.to_string_lossy().to_string();
        state.study.settings.lofi_folder_input = state
            .workspace
            .settings
            .audio_presets
            .lofi_folder
            .clone()
            .unwrap_or_default();
        state.study.settings.backups_loaded = false;
    }

    if !state.study.settings.backups_loaded {
        refresh_backups_list(state);
    }
}

fn refresh_backups_list(state: &mut AppState) {
    match list_backups(&state.workspace.root) {
        Ok(list) => {
            state.study.settings.backups = list;
            state.study.settings.backups_loaded = true;
        }
        Err(_) => {
            state.study.settings.backups.clear();
            state.study.settings.backups_loaded = true;
        }
    }
}

fn switch_workspace_root(ctx: &egui::Context, state: &mut AppState, new_root: PathBuf) {
    if new_root.as_os_str().is_empty() {
        state.toasts.warning("Đường dẫn Workspace không hợp lệ");
        return;
    }

    let _ = state.workspace.save_all();
    state.study.notes.unload_buffer();

    match Workspace::load(&new_root) {
        Ok(mut loaded) => {
            loaded.settings.workspace_path = Some(new_root.to_string_lossy().to_string());
            let _ = loaded.save_settings();
            state.workspace = loaded;
            state.selected_subject_id = None;
            state.study.grades.cached_summary = None;
            state.study.settings.initialized_root = None;
            state.sync_theme(ctx);
            state.toasts.success(format!(
                "Đã chuyển sang Workspace: {}",
                new_root.to_string_lossy()
            ));
        }
        Err(err) => {
            state
                .toasts
                .error("Không thể mở thư mục Workspace", Some(err.to_string()));
        }
    }
}

fn save_settings_and_sync_theme(ctx: &egui::Context, state: &mut AppState) {
    save_settings_only(state);
    state.sync_theme(ctx);
}

fn save_settings_only(state: &mut AppState) {
    state.workspace.revisions.settings = state.workspace.revisions.settings.wrapping_add(1);
    if let Err(err) = state.workspace.save_settings() {
        state
            .toasts
            .error("Không thể lưu settings.json", Some(err.to_string()));
    }
}

fn scan_lofi_folder(state: &mut AppState) {
    let raw = state.study.settings.lofi_folder_input.trim();
    if raw.is_empty() {
        state.workspace.settings.audio_presets.lofi_folder = None;
        save_settings_only(state);
        state.toasts.info("Đã xóa cấu hình thư mục nhạc Lo-fi");
        return;
    }

    let dir = expand_tilde(raw);
    if !dir.is_dir() {
        state.toasts.error(
            "Thư mục không tồn tại",
            Some(dir.to_string_lossy().to_string()),
        );
        return;
    }

    match state.audio.scan_local_folder(&dir) {
        Ok(count) => {
            state.workspace.settings.audio_presets.lofi_folder =
                Some(dir.to_string_lossy().to_string());
            save_settings_only(state);
            if count > 0 {
                state
                    .toasts
                    .success(format!("Đã quét thấy {count} bản nhạc Lo-fi!"));
            } else {
                state.toasts.warning(
                    "Không tìm thấy tệp âm thanh (.mp3, .wav, .ogg, .flac) trong thư mục này",
                );
            }
        }
        Err(err) => {
            state
                .toasts
                .error("Lỗi quét thư mục nhạc", Some(err.to_string()));
        }
    }
}

fn render_restore_confirm_modal(ctx: &egui::Context, state: &mut AppState, p: &Palette) {
    let Some(zip_path) = state.study.settings.pending_restore_zip.clone() else {
        return;
    };

    let zip_name = zip_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("backup.zip")
        .to_string();

    let mut open = true;
    let mut confirmed = false;

    Modal::new("confirm_restore_backup_modal", &mut open)
        .heading("Xác nhận khôi phục dữ liệu từ bản sao lưu")
        .subtitle("Dữ liệu hiện tại trong Workspace sẽ được ghi đè bởi nội dung tệp .zip")
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Khôi phục ngay", icons::UPLOAD))
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(p.warning);
            if ui.add(btn).clicked() {
                confirmed = true;
            }
        })
        .show(ctx, |ui| {
            ui.strong_label(format!("Tệp sao lưu: {zip_name}"));
            ui.space_xs();
            ui.muted_label(format!(
                "Đích khôi phục: {}",
                state.workspace.root.to_string_lossy()
            ));
        });

    if !open {
        state.study.settings.pending_restore_zip = None;
        return;
    }

    if confirmed {
        state.study.settings.pending_restore_zip = None;
        state.study.notes.unload_buffer();

        match restore_backup(&zip_path, &state.workspace.root) {
            Ok(report) => match Workspace::load(&state.workspace.root) {
                Ok(reloaded) => {
                    state.workspace = reloaded;
                    state.study.grades.cached_summary = None;
                    state.study.settings.initialized_root = None;
                    state.sync_theme(ctx);
                    refresh_backups_list(state);
                    state.toasts.success(format!(
                        "Đã khôi phục {} tệp ({}) thành công!",
                        report.files_restored,
                        format_bytes(report.bytes_written)
                    ));
                }
                Err(err) => {
                    state.toasts.error(
                        "Đã giải nén nhưng gặp lỗi khi nạp lại Workspace",
                        Some(err.to_string()),
                    );
                }
            },
            Err(err) => {
                state
                    .toasts
                    .error("Khôi phục bản sao lưu thất bại", Some(err.to_string()));
            }
        }
    }
}
