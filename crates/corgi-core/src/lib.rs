pub mod backup;
pub mod eisenhower;
pub mod error;
pub mod gpa;
pub mod models;
pub mod srs;
pub mod workspace;

pub use backup::{create_backup, list_backups, restore_backup, BackupInfo, RestoreReport};
pub use eisenhower::{
    compare_tasks_in_quadrant, detect_q2_promotion_suggestions, move_task_to_quadrant_number,
    partition_task_indices, partition_tasks, promote_tasks_to_q1, EisenhowerIndexBuckets,
    EisenhowerMatrix, TaskFilter, UrgencySuggestion, DEFAULT_URGENCY_THRESHOLD_MS,
};
pub use error::{CoreError, Result};
pub use gpa::{
    calculate_cumulative_gpa, calculate_semester_gpa, calculate_subject_average, score_10_to_4,
    score_10_to_letter, CumulativeGpaSummary, SemesterGpaSummary, SubjectAverage,
};
pub use models::{
    default_workspace_root, new_id, now_ms, slugify, AmbientPreset, AudioPresets,
    EisenhowerQuadrant, Flashcard, FsrsCardState, FsrsStateKind, GradeItem, GradeSemester,
    LibraryFile, NoteIndexItem, PomodoroSession, PomodoroSessionKind, PomodoroStats, Settings,
    SrsAlgorithm, StickyNote, Subject, SubjectGrades, Task, ThemeMode, TimetableSlot,
    STANDARD_LIBRARY_SUBFOLDERS,
};
pub use srs::{
    due_card_indices, due_cards, is_card_due, preview_intervals, review_card, review_fsrs,
    review_sm2, summarize_due, DueSummary, ReviewOutcome, ReviewRating, MS_PER_DAY,
};
pub use workspace::{
    atomic_write_bytes, atomic_write_json, sanitize_relative_path, Workspace, WorkspaceRevisions,
};
