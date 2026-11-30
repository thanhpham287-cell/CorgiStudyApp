use std::time::{Duration, Instant};

use corgi_audio::{AmbientChannel, AudioEngine, DEFAULT_MAX_CACHE_BYTES};
use corgi_core::{
    default_workspace_root, new_id, now_ms, partition_task_indices, EisenhowerIndexBuckets,
    EisenhowerQuadrant, PomodoroSession, PomodoroSessionKind, TaskFilter, ThemeMode as CoreThemeMode,
    Workspace,
};
use corgi_ui::{icons, ThemeMode as UiThemeMode, ToastManager};

use crate::views::study_state::StudyViewsState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Dashboard,
    Eisenhower,
    Pomodoro,
    DailyNotes,
    Subjects,
    Files,
    Timetable,
    Flashcards,
    Grades,
    Settings,
}

impl AppTab {
    pub const ALL: [AppTab; 10] = [
        AppTab::Dashboard,
        AppTab::Eisenhower,
        AppTab::Pomodoro,
        AppTab::DailyNotes,
        AppTab::Subjects,
        AppTab::Files,
        AppTab::Timetable,
        AppTab::Flashcards,
        AppTab::Grades,
        AppTab::Settings,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            AppTab::Dashboard => "Tổng quan",
            AppTab::Eisenhower => "Ma trận Eisenhower",
            AppTab::Pomodoro => "Pomodoro",
            AppTab::DailyNotes => "Ghi chú",
            AppTab::Subjects => "Môn học",
            AppTab::Files => "Tài liệu",
            AppTab::Timetable => "Thời khóa biểu",
            AppTab::Flashcards => "Flashcards",
            AppTab::Grades => "Điểm số & GPA",
            AppTab::Settings => "Cài đặt",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            AppTab::Dashboard => icons::HOME,
            AppTab::Eisenhower => icons::CHECK_CIRCLE,
            AppTab::Pomodoro => icons::PLAY,
            AppTab::DailyNotes => icons::FILE_TEXT,
            AppTab::Subjects => icons::FOLDER_OPEN,
            AppTab::Files => icons::FILE,
            AppTab::Timetable => icons::MENU,
            AppTab::Flashcards => icons::COPY,
            AppTab::Grades => icons::INFO,
            AppTab::Settings => icons::SETTINGS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PomodoroState {
    pub mode: PomodoroSessionKind,
    pub total_secs: u32,
    pub remaining_secs: u32,
    pub running: bool,
    pub last_tick: Option<Instant>,
    pub started_at_ms: Option<i64>,
    pub linked_task_id: Option<String>,
    pub completed_work_cycles: u32,
    pub completion_modal_open: bool,
    pub completed_task_id: Option<String>,
    pub fade_until: Option<Instant>,
}

impl PomodoroState {
    pub fn from_settings(settings: &corgi_core::Settings) -> Self {
        let work_secs = settings.pomodoro_work_minutes.max(1) * 60;
        Self {
            mode: PomodoroSessionKind::Work,
            total_secs: work_secs,
            remaining_secs: work_secs,
            running: false,
            last_tick: None,
            started_at_ms: None,
            linked_task_id: None,
            completed_work_cycles: 0,
            completion_modal_open: false,
            completed_task_id: None,
            fade_until: None,
        }
    }

    pub fn duration_for_mode(settings: &corgi_core::Settings, mode: PomodoroSessionKind) -> u32 {
        let mins = match mode {
            PomodoroSessionKind::Work => settings.pomodoro_work_minutes.max(1),
            PomodoroSessionKind::ShortBreak => settings.pomodoro_short_break_minutes.max(1),
            PomodoroSessionKind::LongBreak => settings.pomodoro_long_break_minutes.max(1),
        };
        mins * 60
    }

    pub fn set_mode(&mut self, settings: &corgi_core::Settings, mode: PomodoroSessionKind) {
        self.mode = mode;
        let secs = Self::duration_for_mode(settings, mode);
        self.total_secs = secs;
        self.remaining_secs = secs;
        self.running = false;
        self.last_tick = None;
        self.started_at_ms = None;
    }

    pub fn progress(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        let elapsed = self.total_secs.saturating_sub(self.remaining_secs);
        (elapsed as f32 / self.total_secs as f32).clamp(0.0, 1.0)
    }

    pub fn formatted_remaining(&self) -> String {
        let mins = self.remaining_secs / 60;
        let secs = self.remaining_secs % 60;
        format!("{mins:02}:{secs:02}")
    }

    pub const fn mode_label(&self) -> &'static str {
        match self.mode {
            PomodoroSessionKind::Work => "Tập trung",
            PomodoroSessionKind::ShortBreak => "Nghỉ ngắn",
            PomodoroSessionKind::LongBreak => "Nghỉ dài",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EisenhowerViewState {
    pub cached_revision: u64,
    pub cached_subject_filter: Option<String>,
    pub cached_search: String,
    pub cached_show_completed: bool,
    pub buckets: EisenhowerIndexBuckets,
    pub selected_task_id: Option<String>,
    pub dragged_task_id: Option<String>,
    pub collapse_q3_q4: bool,
    pub filter_subject_id: Option<String>,
    pub search_query: String,
    pub show_completed: bool,
    pub editing_task_id: Option<String>,
    pub edit_title: String,
    pub edit_description: String,
    pub edit_deadline_str: String,
    pub edit_est_pomodoros: u32,
    pub edit_subject_id: Option<String>,
    pub urgency_banner_dismissed_rev: u64,
}

impl Default for EisenhowerViewState {
    fn default() -> Self {
        Self {
            cached_revision: 0,
            cached_subject_filter: None,
            cached_search: String::new(),
            cached_show_completed: true,
            buckets: EisenhowerIndexBuckets::default(),
            selected_task_id: None,
            dragged_task_id: None,
            collapse_q3_q4: false,
            filter_subject_id: None,
            search_query: String::new(),
            show_completed: true,
            editing_task_id: None,
            edit_title: String::new(),
            edit_description: String::new(),
            edit_deadline_str: String::new(),
            edit_est_pomodoros: 1,
            edit_subject_id: None,
            urgency_banner_dismissed_rev: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuickAddState {
    pub open: bool,
    pub title: String,
    pub description: String,
    pub quadrant: EisenhowerQuadrant,
    pub subject_id: Option<String>,
    pub deadline_str: String,
    pub est_pomodoros: u32,
    pub focus_requested: bool,
}

impl Default for QuickAddState {
    fn default() -> Self {
        Self {
            open: false,
            title: String::new(),
            description: String::new(),
            quadrant: EisenhowerQuadrant::Q1,
            subject_id: None,
            deadline_str: String::new(),
            est_pomodoros: 1,
            focus_requested: false,
        }
    }
}

pub struct AppState {
    pub workspace: Workspace,
    pub audio: AudioEngine,
    pub toasts: ToastManager,
    pub active_tab: AppTab,
    pub zen_mode: bool,
    pub selected_subject_id: Option<String>,
    pub study: StudyViewsState,

    pub pomodoro: PomodoroState,
    pub eisenhower: EisenhowerViewState,
    pub quick_add: QuickAddState,
    pub sticky_draft_title: String,
    pub sticky_draft_content: String,
    pub sticky_draft_color: String,
    pub editing_sticky_id: Option<String>,
    pub ambient_popover_open: bool,
    pub theme_refresh_requested: bool,
}

impl AppState {
    pub fn new() -> Self {
        let root = default_workspace_root();
        let workspace = Workspace::load(&root).unwrap_or_else(|_| {
            Workspace::load(std::env::temp_dir().join("CorgiStudy"))
                .expect("fallback workspace initialization")
        });

        let audio = AudioEngine::new(workspace.audio_cache_dir(), DEFAULT_MAX_CACHE_BYTES);
        audio.set_lofi_volume(workspace.settings.audio_presets.lofi_volume);
        if let Some(ref folder) = workspace.settings.audio_presets.lofi_folder {
            let path = std::path::Path::new(folder);
            if path.is_dir() {
                let _ = audio.scan_local_folder(path);
            }
        }
        for (key, ch) in [
            ("rain", AmbientChannel::Rain),
            ("cafe", AmbientChannel::Cafe),
            ("fireplace", AmbientChannel::Fireplace),
            ("forest", AmbientChannel::Forest),
        ] {
            if let Some(preset) = workspace.settings.audio_presets.ambient.get(key) {
                if let Some(ref custom) = preset.custom_file {
                    let _ = audio.set_ambient_file(ch, std::path::PathBuf::from(custom));
                }
                if preset.enabled {
                    let _ = audio.set_ambient(ch, true, preset.volume);
                }
            }
        }

        let pomodoro = PomodoroState::from_settings(&workspace.settings);

        Self {
            workspace,
            audio,
            toasts: ToastManager::new(),
            active_tab: AppTab::Dashboard,
            zen_mode: false,
            selected_subject_id: None,
            study: StudyViewsState::default(),
            pomodoro,
            eisenhower: EisenhowerViewState::default(),
            quick_add: QuickAddState::default(),
            sticky_draft_title: String::new(),
            sticky_draft_content: String::new(),
            sticky_draft_color: "#FEF08A".to_string(),
            editing_sticky_id: None,
            ambient_popover_open: false,
            theme_refresh_requested: true,
        }
    }

    /// Starts a Pomodoro Work session linked to the specified task ID.
    pub fn start_pomodoro_for_task(&mut self, task_id: String) {
        let task_title = self
            .workspace
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| t.title.clone());

        self.pomodoro.set_mode(&self.workspace.settings, PomodoroSessionKind::Work);
        self.pomodoro.linked_task_id = Some(task_id);
        self.pomodoro.running = true;
        self.pomodoro.last_tick = Some(Instant::now());
        self.pomodoro.started_at_ms = Some(now_ms());
        self.pomodoro.completion_modal_open = false;

        if let Some(title) = task_title {
            self.toasts.info(format!("Bắt đầu Pomodoro: {title}"));
        } else {
            self.toasts.info("Bắt đầu phiên Pomodoro mới");
        }
    }

    /// Signals that the UI theme/font scale should be re-applied on the next frame.
    pub fn request_theme_refresh(&mut self) {
        self.theme_refresh_requested = true;
    }

    /// Applies the workspace's theme mode and font size to `egui::Context`.
    pub fn sync_theme(&mut self, ctx: &egui::Context) {
        let ui_mode = core_to_ui_theme(self.workspace.settings.theme);
        let font_scale = (self.workspace.settings.font_size / 14.0).clamp(0.75, 1.60);
        corgi_ui::apply_theme(ctx, ui_mode, font_scale);
        self.theme_refresh_requested = false;
    }

    /// Ensures Eisenhower index buckets are up to date with `workspace.revisions.tasks`
    /// and current filters (zero per-frame task cloning).
    pub fn ensure_eisenhower_cache(&mut self) {
        let rev = self.workspace.revisions.tasks;
        let cache_valid = self.eisenhower.cached_revision == rev
            && self.eisenhower.cached_subject_filter == self.eisenhower.filter_subject_id
            && self.eisenhower.cached_search == self.eisenhower.search_query
            && self.eisenhower.cached_show_completed == self.eisenhower.show_completed;

        if cache_valid {
            return;
        }

        let filter = TaskFilter {
            subject_id: self.eisenhower.filter_subject_id.clone(),
            include_completed: self.eisenhower.show_completed,
            search_query: if self.eisenhower.search_query.trim().is_empty() {
                None
            } else {
                Some(self.eisenhower.search_query.clone())
            },
        };
        self.eisenhower.buckets = partition_task_indices(&self.workspace.tasks, &filter);
        self.eisenhower.cached_revision = rev;
        self.eisenhower.cached_subject_filter = self.eisenhower.filter_subject_id.clone();
        self.eisenhower.cached_search = self.eisenhower.search_query.clone();
        self.eisenhower.cached_show_completed = self.eisenhower.show_completed;
    }

    /// Starts or resumes the Pomodoro timer.
    pub fn start_or_resume_pomodoro(&mut self) {
        if self.pomodoro.remaining_secs == 0 {
            let secs = PomodoroState::duration_for_mode(&self.workspace.settings, self.pomodoro.mode);
            self.pomodoro.total_secs = secs;
            self.pomodoro.remaining_secs = secs;
        }
        self.pomodoro.running = true;
        self.pomodoro.last_tick = Some(Instant::now());
        if self.pomodoro.started_at_ms.is_none() {
            self.pomodoro.started_at_ms = Some(now_ms());
        }
    }

    /// Pauses the Pomodoro timer.
    pub fn pause_pomodoro(&mut self) {
        self.pomodoro.running = false;
        self.pomodoro.last_tick = None;
    }

    /// Resets the current Pomodoro mode timer.
    pub fn reset_pomodoro(&mut self) {
        let mode = self.pomodoro.mode;
        self.pomodoro.set_mode(&self.workspace.settings, mode);
    }

    /// Skips the current Pomodoro phase cleanly without recording a completed work session.
    pub fn skip_pomodoro(&mut self) {
        let next_mode = match self.pomodoro.mode {
            PomodoroSessionKind::Work => PomodoroSessionKind::ShortBreak,
            PomodoroSessionKind::ShortBreak | PomodoroSessionKind::LongBreak => {
                PomodoroSessionKind::Work
            }
        };
        self.pomodoro.set_mode(&self.workspace.settings, next_mode);
    }

    /// Advances the Pomodoro timer using wall-clock `Instant` delta.
    pub fn tick_pomodoro(&mut self) {
        if let Some(until) = self.pomodoro.fade_until {
            if Instant::now() >= until {
                self.pomodoro.fade_until = None;
            }
        }

        if !self.pomodoro.running {
            return;
        }

        let now = Instant::now();
        let last = match self.pomodoro.last_tick {
            Some(t) => t,
            None => {
                self.pomodoro.last_tick = Some(now);
                return;
            }
        };

        let elapsed_secs = now.duration_since(last).as_secs();
        if elapsed_secs == 0 {
            return;
        }

        self.pomodoro.last_tick = Some(last + Duration::from_secs(elapsed_secs));
        let dec = elapsed_secs.min(u64::from(self.pomodoro.remaining_secs)) as u32;
        self.pomodoro.remaining_secs = self.pomodoro.remaining_secs.saturating_sub(dec);

        if self.pomodoro.remaining_secs == 0 {
            self.on_pomodoro_finished();
        }
    }

    fn on_pomodoro_finished(&mut self) {
        self.pomodoro.running = false;
        self.pomodoro.last_tick = None;

        let ended = now_ms();
        let started = self.pomodoro.started_at_ms.take().unwrap_or(ended);
        let duration_minutes = (self.pomodoro.total_secs / 60).max(1);
        let finished_mode = self.pomodoro.mode;

        let linked_subject = self.pomodoro.linked_task_id.as_ref().and_then(|tid| {
            self.workspace
                .tasks
                .iter()
                .find(|t| &t.id == tid)
                .and_then(|t| t.subject_id.clone())
        });

        let session = PomodoroSession {
            id: new_id(),
            kind: finished_mode,
            started_at: started,
            ended_at: ended,
            duration_minutes,
            completed: true,
            task_id: self.pomodoro.linked_task_id.clone(),
            subject_id: linked_subject,
            extra: Default::default(),
        };
        self.workspace.pomodoro.record_session(session);
        self.workspace.revisions.pomodoro = self.workspace.revisions.pomodoro.wrapping_add(1);
        let _ = self.workspace.save_pomodoro();

        if finished_mode == PomodoroSessionKind::Work {
            self.pomodoro.completed_work_cycles =
                self.pomodoro.completed_work_cycles.saturating_add(1);

            if let Some(ref tid) = self.pomodoro.linked_task_id {
                if let Some(task) = self.workspace.tasks.iter_mut().find(|t| &t.id == tid) {
                    task.pomodoros_spent = task.pomodoros_spent.saturating_add(1);
                    task.updated_at = Some(ended);
                    self.workspace.revisions.tasks = self.workspace.revisions.tasks.wrapping_add(1);
                    let _ = self.workspace.save_tasks();
                }
                self.pomodoro.completed_task_id = Some(tid.clone());
                self.pomodoro.completion_modal_open = true;
            } else {
                self.toasts
                    .success("Hoàn thành phiên tập trung! Hãy nghỉ ngơi một chút.");
                let cycles_target = self
                    .workspace
                    .settings
                    .pomodoro_cycles_before_long_break
                    .max(1);
                #[allow(clippy::manual_is_multiple_of)]
                let next_mode = if self.pomodoro.completed_work_cycles % cycles_target == 0 {
                    PomodoroSessionKind::LongBreak
                } else {
                    PomodoroSessionKind::ShortBreak
                };
                self.pomodoro.set_mode(&self.workspace.settings, next_mode);
            }

            if self.workspace.settings.audio_presets.fade_out_on_pomodoro_end {
                let fade = Duration::from_secs(3);
                self.audio.fade_out_lofi(fade);
                self.pomodoro.fade_until = Some(Instant::now() + fade + Duration::from_millis(200));
            }
        } else {
            self.toasts.info("Hết giờ nghỉ! Sẵn sàng cho phiên tập trung tiếp theo.");
            self.pomodoro
                .set_mode(&self.workspace.settings, PomodoroSessionKind::Work);
        }
    }

    /// Returns true ONLY when background 1Hz ticking is genuinely needed
    /// (Pomodoro running, audio fade/playback/fetch active) so idle CPU stays at ~0%.
    pub fn needs_1hz_repaint(&self) -> bool {
        if self.pomodoro.running || self.pomodoro.fade_until.is_some() {
            return true;
        }
        let audio_state = self.audio.state();
        audio_state.lofi_playing || audio_state.is_fetching_remote
    }

    /// Cycles theme mode: Light -> Dark -> Auto -> Light, saves settings, and triggers refresh.
    pub fn cycle_theme_mode(&mut self) {
        self.workspace.settings.theme = match self.workspace.settings.theme {
            CoreThemeMode::Light => CoreThemeMode::Dark,
            CoreThemeMode::Dark => CoreThemeMode::Auto,
            CoreThemeMode::Auto => CoreThemeMode::Light,
        };
        self.workspace.revisions.settings = self.workspace.revisions.settings.wrapping_add(1);
        let _ = self.workspace.save_settings();
        self.request_theme_refresh();
        let label = match self.workspace.settings.theme {
            CoreThemeMode::Light => "Sáng (Warm Paper & Matcha)",
            CoreThemeMode::Dark => "Tối (Midnight Café)",
            CoreThemeMode::Auto => "Tự động (18h–6h)",
        };
        self.toasts.info(format!("Giao diện: {label}"));
    }

    /// Helper to parse optional `YYYY-MM-DD` deadline string into end-of-day UTC ms.
    pub fn parse_deadline_input(input: &str) -> Option<i64> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let date = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()?;
        let dt = date.and_hms_opt(23, 59, 0)?;
        let local = *chrono::Local::now().offset();
        use chrono::TimeZone;
        local
            .from_local_datetime(&dt)
            .single()
            .map(|d| d.timestamp_millis())
    }

    /// Helper to format a UTC ms deadline into `YYYY-MM-DD` for editing.
    pub fn format_deadline_input(deadline_ms: Option<i64>) -> String {
        let Some(ms) = deadline_ms else {
            return String::new();
        };
        chrono::DateTime::from_timestamp_millis(ms)
            .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
            .unwrap_or_default()
    }
}

pub fn core_to_ui_theme(mode: CoreThemeMode) -> UiThemeMode {
    match mode {
        CoreThemeMode::Light => UiThemeMode::Light,
        CoreThemeMode::Dark => UiThemeMode::Dark,
        CoreThemeMode::Auto => UiThemeMode::Auto,
    }
}
