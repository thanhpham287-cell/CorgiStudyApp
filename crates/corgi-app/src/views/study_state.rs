//! Temporary UI buffers, filters, and revision-cached state for the 7 study views.

use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{Local, NaiveDate};
use corgi_core::{BackupInfo, CumulativeGpaSummary};
use egui::Color32;

/// Preset palette colors for subjects and timetable slots.
pub const SUBJECT_COLOR_PRESETS: &[(&str, &str)] = &[
    ("Matcha", "#4A7C59"),
    ("Hổ phách", "#F5A623"),
    ("Đất nung", "#C85A44"),
    ("Đại dương", "#4A7694"),
    ("Oải hương", "#8B6BB7"),
    ("Hồng trà", "#C95B7A"),
    ("Ngọc lam", "#3A8E88"),
    ("Đá xám", "#64748B"),
];

/// Preset icon identifiers stored in `Subject.icon`.
pub const SUBJECT_ICON_PRESETS: &[(&str, &str)] = &[
    ("folder", "Thư mục"),
    ("book", "Sách / Giáo trình"),
    ("code", "Lập trình"),
    ("math", "Toán / Logic"),
    ("lab", "Thí nghiệm"),
    ("globe", "Ngoại ngữ / Xã hội"),
];

/// Maps `Subject.icon` string to a `corgi_ui::icons` glyph.
pub fn subject_icon_glyph(icon_key: &str) -> &'static str {
    match icon_key {
        "book" => corgi_ui::icons::FILE_TEXT,
        "code" => corgi_ui::icons::TERMINAL,
        "math" => corgi_ui::icons::NETWORK,
        "lab" => corgi_ui::icons::KEY,
        "globe" => corgi_ui::icons::EXTERNAL_LINK,
        _ => corgi_ui::icons::FOLDER,
    }
}

/// Parses a `#RRGGBB` or `RRGGBB` hex string into [`Color32`], returning `fallback` on failure.
pub fn parse_hex_color(hex: &str, fallback: Color32) -> Color32 {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    fallback
}

/// Formats byte count into human-readable `B` / `KB` / `MB` / `GB`.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a UTC millisecond timestamp as `DD/MM/YYYY HH:MM` in local time.
pub fn format_timestamp_vi(ts_ms: i64) -> String {
    if ts_ms <= 0 {
        return "—".to_string();
    }
    chrono::DateTime::from_timestamp_millis(ts_ms)
        .map(|dt| dt.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// Human-friendly Vietnamese label for the 7 standard library subfolders.
pub fn subfolder_display_name(folder: &str) -> &str {
    match folder {
        "01_Tai_lieu" => "01 · Tài liệu",
        "02_Bai_tap" => "02 · Bài tập",
        "03_De_thi" => "03 · Đề thi",
        "04_Hinh_anh" => "04 · Hình ảnh",
        "05_Media" => "05 · Media",
        "06_Ghi_chu" => "06 · Ghi chú",
        "99_Khac" => "99 · Khác",
        other => other,
    }
}

/// Expands leading `~/` or `~\` to `$HOME` / `%USERPROFILE%` across macOS, Linux, and Windows.
pub fn expand_tilde(input: &str) -> PathBuf {
    let trimmed = input.trim();
    let home_opt = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Ok(home) = home_opt {
            return PathBuf::from(home).join(rest);
        }
    } else if trimmed == "~" {
        if let Ok(home) = home_opt {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(trimmed)
}

/// Platform-native file manager display label (`Finder` / `Explorer` / `Thư mục`).
pub const fn file_manager_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Finder"
    }
    #[cfg(target_os = "windows")]
    {
        "Explorer"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Thư mục"
    }
}

/// Opens a file or folder with the OS default handler (`open` / `explorer` / `xdg-open`).
pub fn open_path_in_os(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn().map(|_| ())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer").arg(path).spawn().map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Command::new("xdg-open").arg(path).spawn().map(|_| ())
    }
}

/// Reveals a file (or opens its parent directory) in the OS file manager.
pub fn reveal_path_in_file_manager(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg("-R").arg(path).spawn().map(|_| ())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        Command::new("xdg-open").arg(dir).spawn().map(|_| ())
    }
}

// ── 1. Daily & Subject Notes State ───────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotesSubTab {
    #[default]
    Daily,
    SubjectNotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoteEditorLayout {
    EditorOnly,
    #[default]
    Split,
    PreviewOnly,
}

#[derive(Debug, Clone)]
pub struct NotesViewState {
    pub tab: NotesSubTab,
    pub layout: NoteEditorLayout,
    pub selected_date: NaiveDate,
    pub visible_month: NaiveDate,
    pub cached_notes_rev: u64,
    pub marked_dates: Vec<NaiveDate>,
    pub search_query: String,
    pub new_subject_note_title: String,
    pub open_note_id: Option<String>,
    pub editor_buffer: String,
    pub dirty: bool,
    pub last_selected_excerpt: String,
    pub flashcard_modal_open: bool,
    pub fc_front: String,
    pub fc_back: String,
    pub fc_subject_id: Option<String>,
    pub fc_deck: String,
}

impl Default for NotesViewState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            tab: NotesSubTab::Daily,
            layout: NoteEditorLayout::Split,
            selected_date: today,
            visible_month: today,
            cached_notes_rev: 0,
            marked_dates: Vec::new(),
            search_query: String::new(),
            new_subject_note_title: String::new(),
            open_note_id: None,
            editor_buffer: String::new(),
            dirty: false,
            last_selected_excerpt: String::new(),
            flashcard_modal_open: false,
            fc_front: String::new(),
            fc_back: String::new(),
            fc_subject_id: None,
            fc_deck: String::new(),
        }
    }
}

impl NotesViewState {
    /// Releases the in-memory markdown string buffer when switching/closing notes.
    pub fn unload_buffer(&mut self) {
        self.open_note_id = None;
        self.dirty = false;
        self.editor_buffer.clear();
        self.editor_buffer.shrink_to_fit();
        self.last_selected_excerpt.clear();
        self.last_selected_excerpt.shrink_to_fit();
    }
}

// ── 2. Subjects State ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct SubjectsViewState {
    pub new_name: String,
    pub new_semester: String,
    pub new_color: String,
    pub new_icon: String,
    pub search_query: String,
    pub semester_filter: Option<String>,
    pub editing_id: Option<String>,
    pub edit_name: String,
    pub edit_semester: String,
    pub edit_color: String,
    pub edit_icon: String,
    pub delete_confirm_id: Option<String>,
}

impl Default for SubjectsViewState {
    fn default() -> Self {
        Self {
            new_name: String::new(),
            new_semester: String::new(),
            new_color: "#4A7C59".to_string(),
            new_icon: "folder".to_string(),
            search_query: String::new(),
            semester_filter: None,
            editing_id: None,
            edit_name: String::new(),
            edit_semester: String::new(),
            edit_color: "#4A7C59".to_string(),
            edit_icon: "folder".to_string(),
            delete_confirm_id: None,
        }
    }
}

// ── 3. Files Manager State ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FilesViewState {
    pub selected_subfolder: Option<String>,
    pub import_subfolder: String,
    pub copy_into_library: bool,
    pub manual_path_input: String,
    pub search_query: String,
    pub status_filter: Option<String>,
    pub editing_note_file_id: Option<String>,
    pub edit_note_buf: String,
}

impl Default for FilesViewState {
    fn default() -> Self {
        Self {
            selected_subfolder: None,
            import_subfolder: "01_Tai_lieu".to_string(),
            copy_into_library: true,
            manual_path_input: String::new(),
            search_query: String::new(),
            status_filter: None,
            editing_note_file_id: None,
            edit_note_buf: String::new(),
        }
    }
}

// ── 4. Timetable State ───────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TimetableViewState {
    pub filter_subject_id: Option<String>,
    pub modal_open: bool,
    pub editing_slot_id: Option<String>,
    pub day_of_week: u8,
    pub start_time_str: String,
    pub end_time_str: String,
    pub title: String,
    pub subject_id: Option<String>,
    pub room: String,
    pub lecturer: String,
    pub color: String,
    pub note: String,
}

impl Default for TimetableViewState {
    fn default() -> Self {
        Self {
            filter_subject_id: None,
            modal_open: false,
            editing_slot_id: None,
            day_of_week: 1,
            start_time_str: "07:30".to_string(),
            end_time_str: "09:30".to_string(),
            title: String::new(),
            subject_id: None,
            room: String::new(),
            lecturer: String::new(),
            color: String::new(),
            note: String::new(),
        }
    }
}

// ── 5. Flashcards & SRS State ────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlashcardViewMode {
    #[default]
    Study,
    Manage,
}

#[derive(Debug, Clone, Default)]
pub struct FlashcardsViewState {
    pub mode: FlashcardViewMode,
    pub filter_subject_id: Option<String>,
    pub filter_deck: Option<String>,
    pub search_query: String,
    pub study_flipped: bool,
    pub session_reviewed: u32,
    pub modal_open: bool,
    pub editing_card_id: Option<String>,
    pub form_front: String,
    pub form_back: String,
    pub form_subject_id: Option<String>,
    pub form_deck: String,
    pub form_source: String,
}

// ── 6. Grades & GPA State ────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct GradesViewState {
    pub selected_semester_id: Option<String>,
    pub new_semester_name: String,
    pub new_subject_name: String,
    pub new_subject_credits: f64,
    pub new_subject_linked_id: Option<String>,
    pub cached_grades_rev: u64,
    pub cached_summary: Option<CumulativeGpaSummary>,
}

impl Default for GradesViewState {
    fn default() -> Self {
        Self {
            selected_semester_id: None,
            new_semester_name: String::new(),
            new_subject_name: String::new(),
            new_subject_credits: 3.0,
            new_subject_linked_id: None,
            cached_grades_rev: 0,
            cached_summary: None,
        }
    }
}

// ── 7. Settings & Backup State ───────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct SettingsViewState {
    pub initialized_root: Option<PathBuf>,
    pub workspace_path_input: String,
    pub lofi_folder_input: String,
    pub manual_restore_zip_input: String,
    pub backups_loaded: bool,
    pub backups: Vec<BackupInfo>,
    pub pending_restore_zip: Option<PathBuf>,
}

// ── Root StudyViewsState ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct StudyViewsState {
    pub notes: NotesViewState,
    pub subjects: SubjectsViewState,
    pub files: FilesViewState,
    pub timetable: TimetableViewState,
    pub flashcards: FlashcardsViewState,
    pub grades: GradesViewState,
    pub settings: SettingsViewState,
}
