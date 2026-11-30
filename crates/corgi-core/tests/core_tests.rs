use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use corgi_core::{
    calculate_cumulative_gpa, calculate_semester_gpa, calculate_subject_average, create_backup,
    detect_q2_promotion_suggestions, due_cards, list_backups, move_task_to_quadrant_number,
    partition_tasks, preview_intervals, promote_tasks_to_q1, restore_backup, review_card,
    sanitize_relative_path, score_10_to_4, score_10_to_letter, slugify, summarize_due,
    CoreError, EisenhowerQuadrant, Flashcard, GradeItem, GradeSemester, PomodoroSession,
    PomodoroSessionKind, ReviewRating, SrsAlgorithm, SubjectGrades, Task, TaskFilter, ThemeMode,
    Workspace, DEFAULT_URGENCY_THRESHOLD_MS, MS_PER_DAY, STANDARD_LIBRARY_SUBFOLDERS,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "corgi_core_test_{}_{}",
            std::process::id(),
            seq
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const REAL_CORGI_STUDY_DIR: &str = "/Users/thanhpc/app ho\u{0323}c ta\u{0323}\u{0302}p/CorgiStudy";

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

#[test]
fn real_corgi_study_copy_load_and_roundtrip() {
    let source = Path::new(REAL_CORGI_STUDY_DIR);
    assert!(
        source.exists(),
        "expected sample workspace at {}",
        source.display()
    );

    let tmp = TempDir::new().unwrap();
    let copy_root = tmp.path().join("CorgiStudy");
    copy_dir_recursive(source, &copy_root).unwrap();

    let mut ws = Workspace::load(&copy_root).unwrap();

    // Verify subjects.json
    assert_eq!(ws.subjects.len(), 1);
    assert_eq!(ws.subjects[0].name, "hệ thống thông tin");
    assert_eq!(ws.subjects[0].slug, "he-thong-thong-tin");
    assert_eq!(ws.subjects[0].semester.as_deref(), Some("Học kỳ 2"));

    // Verify tasks.json
    assert_eq!(ws.tasks.len(), 1);
    assert_eq!(ws.tasks[0].title, "ngủ");
    assert_eq!(ws.tasks[0].eisenhower_quadrant, EisenhowerQuadrant::Q2);
    assert!(ws.tasks[0].completed);
    assert_eq!(ws.tasks[0].status, "done");

    // Verify notes-index.json + lazy markdown loading
    assert_eq!(ws.notes_index.len(), 2);
    let daily_body = ws.load_note_content(&ws.notes_index[0]).unwrap();
    assert!(daily_body.contains("Daily Note: 17/06/2026"));
    let subj_body = ws.load_note_content(&ws.notes_index[1]).unwrap();
    assert!(subj_body.contains("méo con"));

    // Verify files.json
    assert_eq!(ws.files.len(), 2);
    assert_eq!(ws.files[0].status, "chua-xem");

    // Verify flashcards.json
    assert_eq!(ws.flashcards.len(), 1);
    assert_eq!(ws.flashcards[0].interval, 1);
    assert!((ws.flashcards[0].ease_factor - 1.96).abs() < 1e-6);
    assert_eq!(ws.flashcards[0].repetitions, 0);

    // Verify grades.json
    assert_eq!(ws.grades.len(), 1);
    assert_eq!(ws.grades[0].name, "Học kỳ 2");
    assert_eq!(ws.grades[0].subjects[0].credits, 2.0);
    assert!(ws.grades[0].subjects[0].include_in_gpa);

    // Verify settings.json ({} defaults cleanly)
    assert_eq!(ws.settings.theme, ThemeMode::Auto);
    assert_eq!(ws.settings.srs_algorithm, SrsAlgorithm::Sm2);

    // Add extra field to verify preservation across round-trip
    ws.settings.extra.insert(
        "legacyCustomFlag".to_string(),
        serde_json::Value::Bool(true),
    );
    ws.save_all().unwrap();

    let reloaded = Workspace::load(&copy_root).unwrap();
    assert_eq!(reloaded.subjects, ws.subjects);
    assert_eq!(reloaded.tasks, ws.tasks);
    assert_eq!(reloaded.notes_index, ws.notes_index);
    assert_eq!(reloaded.files, ws.files);
    assert_eq!(reloaded.flashcards, ws.flashcards);
    assert_eq!(reloaded.grades, ws.grades);
    assert_eq!(reloaded.settings, ws.settings);
    assert_eq!(
        reloaded.settings.extra.get("legacyCustomFlag"),
        Some(&serde_json::Value::Bool(true))
    );

    // Verify restoring the legacy backup zip into a clean temp dir
    let legacy_zip = copy_root
        .join("Backups")
        .join("CorgiBackup_2026-06-17T04-17-24-019Z.zip");
    assert!(legacy_zip.exists());
    let restore_dir = TempDir::new().unwrap();
    let report = restore_backup(&legacy_zip, restore_dir.path()).unwrap();
    assert!(report.files_restored >= 6);
    let restored_ws = Workspace::load(restore_dir.path()).unwrap();
    assert_eq!(restored_ws.subjects.len(), 1);
    assert_eq!(restored_ws.grades.len(), 1);
}

#[test]
fn workspace_subject_notes_library_trash_and_cache() {
    let tmp = TempDir::new().unwrap();
    let mut ws = Workspace::load(tmp.path()).unwrap();
    let init_subj_rev = ws.revisions.subjects;

    // Slugify Vietnamese + create subject with 7 standard subfolders
    assert_eq!(slugify("hệ thống thông tin"), "he-thong-thong-tin");
    assert_eq!(slugify("Cơ sở dữ liệu & Giải thuật"), "co-so-du-lieu-giai-thuat");

    let s1 = ws
        .create_subject("Cơ sở dữ liệu", "#3B82F6", Some("HK1".to_string()))
        .unwrap();
    assert_eq!(s1.slug, "co-so-du-lieu");
    assert_eq!(ws.revisions.subjects, init_subj_rev + 1);
    for sub in STANDARD_LIBRARY_SUBFOLDERS {
        assert!(tmp.path().join("Library").join(&s1.slug).join(sub).is_dir());
    }

    let s2 = ws.create_subject("Cơ sở dữ liệu", "#10B981", None).unwrap();
    assert_eq!(s2.slug, "co-so-du-lieu-2");

    // Daily note lazy create & atomic save
    let (daily, initial_body) = ws.get_or_create_daily_note("2026-11-30").unwrap();
    assert!(initial_body.contains("30/11/2026"));
    ws.save_note_content(&daily.id, "# Updated daily\n\n- Review Rust")
        .unwrap();
    let loaded = ws.load_note_content(&daily).unwrap();
    assert_eq!(loaded, "# Updated daily\n\n- Review Rust");

    // Subject note + trash
    let subj_note = ws
        .create_subject_note(Some(&s1.id), "Chương 1", "# Chương 1\nNội dung")
        .unwrap();
    let note_file = tmp.path().join(&subj_note.relative_path);
    assert!(note_file.exists());
    let trashed_note = ws.move_note_to_trash(&subj_note.id).unwrap();
    assert!(trashed_note.is_some());
    assert!(!note_file.exists());
    assert!(trashed_note.unwrap().exists());

    // Import file (copy into Library) and move to Trash
    let external_src_dir = TempDir::new().unwrap();
    let src_file = external_src_dir.path().join("slide_ch1.pdf");
    fs::write(&src_file, b"PDF-CONTENT-12345").unwrap();

    let imported = ws
        .import_file(&src_file, Some(&s1.id), "01_Tai_lieu", true)
        .unwrap();
    let lib_file_path = tmp.path().join(&imported.relative_path);
    assert!(lib_file_path.exists());
    let trashed_file = ws.move_file_to_trash(&imported.id).unwrap();
    assert!(trashed_file.is_some());
    assert!(!lib_file_path.exists());
    assert!(trashed_file.unwrap().exists());

    // Linked external file should NOT be deleted when removed
    let linked = ws
        .import_file(&src_file, Some(&s1.id), "01_Tai_lieu", false)
        .unwrap();
    let trashed_linked = ws.move_file_to_trash(&linked.id).unwrap();
    assert!(trashed_linked.is_none());
    assert!(src_file.exists());

    // Audio cache clear
    let audio_cache = ws.audio_cache_dir();
    fs::write(audio_cache.join("track1.mp3"), vec![1u8; 1024]).unwrap();
    let freed = ws.clear_audio_cache().unwrap();
    assert_eq!(freed, 1024);
    assert_eq!(fs::read_dir(&audio_cache).unwrap().count(), 0);

    // Path traversal rejection
    assert!(matches!(
        sanitize_relative_path("../etc/passwd"),
        Err(CoreError::InvalidPath { .. })
    ));

    // Pomodoro stats recording
    ws.pomodoro.record_session(PomodoroSession {
        id: "p1".to_string(),
        kind: PomodoroSessionKind::Work,
        started_at: 1000,
        ended_at: 1000 + 25 * 60 * 1000,
        duration_minutes: 25,
        completed: true,
        task_id: None,
        subject_id: Some(s1.id),
        extra: Default::default(),
    });
    assert_eq!(ws.pomodoro.total_sessions, 1);
    assert_eq!(ws.pomodoro.total_focus_minutes, 25);
}

#[test]
fn eisenhower_matrix_sorting_and_auto_urgency() {
    let now = 1_700_000_000_000i64;
    let hour = 3_600_000i64;

    let mut t_q2_soon = Task::new("Ôn thi giữa kỳ", EisenhowerQuadrant::Q2);
    t_q2_soon.deadline = Some(now + 12 * hour);
    t_q2_soon.subject_id = Some("sub-1".to_string());

    let mut t_q2_later = Task::new("Đọc sách tham khảo", EisenhowerQuadrant::Q2);
    t_q2_later.deadline = Some(now + 10 * 24 * hour);

    let mut t_q2_done = Task::new("Bài tập tuần 1", EisenhowerQuadrant::Q2);
    t_q2_done.deadline = Some(now + 2 * hour);
    t_q2_done.set_completed(true, now - 1000);

    let mut t_q1 = Task::new("Nộp lab hôm nay", EisenhowerQuadrant::Q1);
    t_q1.deadline = Some(now + 3 * hour);

    let mut tasks = vec![t_q2_done.clone(), t_q2_later.clone(), t_q2_soon.clone(), t_q1];

    let matrix = partition_tasks(&tasks, &TaskFilter::all());
    assert_eq!(matrix.q1.len(), 1);
    assert_eq!(matrix.q2.len(), 3);
    // Active tasks sorted by deadline ascending, completed task pushed to bottom
    assert_eq!(matrix.q2[0].id, t_q2_soon.id);
    assert_eq!(matrix.q2[1].id, t_q2_later.id);
    assert_eq!(matrix.q2[2].id, t_q2_done.id);

    // Filter by subject
    let subj_filter = TaskFilter {
        subject_id: Some("sub-1".to_string()),
        include_completed: false,
        search_query: None,
    };
    let filtered = partition_tasks(&tasks, &subj_filter);
    assert_eq!(filtered.q2.len(), 1);
    assert_eq!(filtered.q2[0].id, t_q2_soon.id);

    // Auto-urgency detection (48h threshold)
    let suggestions = detect_q2_promotion_suggestions(&tasks, now, DEFAULT_URGENCY_THRESHOLD_MS);
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0].task_id, t_q2_soon.id);
    assert!(!suggestions[0].overdue);

    // Promote Q2 -> Q1 and verify flags synced
    let promoted = promote_tasks_to_q1(&mut tasks, &[t_q2_soon.id.clone()], now);
    assert_eq!(promoted, 1);
    assert_eq!(tasks[2].eisenhower_quadrant, EisenhowerQuadrant::Q1);
    assert!(tasks[2].is_important && tasks[2].is_urgent);

    // Quick quadrant transition by key 1..=4
    assert!(move_task_to_quadrant_number(&mut tasks[1], 4, now));
    assert_eq!(tasks[1].eisenhower_quadrant, EisenhowerQuadrant::Q4);
    assert!(!tasks[1].is_important && !tasks[1].is_urgent);
    assert!(!move_task_to_quadrant_number(&mut tasks[1], 9, now));
}

#[test]
fn srs_sm2_and_fsrs_schedulers_and_due_filtering() {
    let now = 1_700_000_000_000i64;

    // SM-2 lifecycle
    let mut card = Flashcard::new("CAP theorem là gì?", Some("Consistency, Availability, Partition tolerance".into()), None);
    card.next_review_date = now - 1000;

    let preview = preview_intervals(&card, SrsAlgorithm::Sm2, now);
    assert_eq!(preview, [1, 1, 1, 4]);

    let r1 = review_card(&mut card, ReviewRating::Good, SrsAlgorithm::Sm2, now);
    assert_eq!(r1.interval_days, 1);
    assert_eq!(r1.repetitions, 1);

    let t2 = now + MS_PER_DAY;
    let r2 = review_card(&mut card, ReviewRating::Good, SrsAlgorithm::Sm2, t2);
    assert_eq!(r2.interval_days, 6);
    assert_eq!(r2.repetitions, 2);

    let t3 = t2 + 6 * MS_PER_DAY;
    let r3 = review_card(&mut card, ReviewRating::Easy, SrsAlgorithm::Sm2, t3);
    assert!(r3.interval_days > 6);
    assert!(r3.ease_factor > 2.5);

    let t4 = t3 + i64::from(r3.interval_days) * MS_PER_DAY;
    let r4 = review_card(&mut card, ReviewRating::Again, SrsAlgorithm::Sm2, t4);
    assert_eq!(r4.interval_days, 1);
    assert_eq!(r4.repetitions, 0);

    // FSRS lifecycle
    let mut fsrs_card = Flashcard::new("ACID là gì?", None, None);
    fsrs_card.next_review_date = now;
    let f1 = review_card(&mut fsrs_card, ReviewRating::Good, SrsAlgorithm::Fsrs, now);
    assert!(f1.interval_days >= 2);
    assert!(fsrs_card.fsrs_state.is_some());

    let t_f2 = now + i64::from(f1.interval_days) * MS_PER_DAY;
    let f2 = review_card(&mut fsrs_card, ReviewRating::Good, SrsAlgorithm::Fsrs, t_f2);
    assert!(f2.interval_days > f1.interval_days);

    // Due filter & summary
    let future_card = Flashcard {
        next_review_date: now + 5 * MS_PER_DAY,
        ..Flashcard::new("Future", None, None)
    };
    let mut due_old = Flashcard::new("Due old", None, None);
    due_old.next_review_date = now - 5000;
    let mut due_new = Flashcard::new("Due new", None, None);
    due_new.next_review_date = now - 1000;

    let deck = vec![future_card, due_new.clone(), due_old.clone()];
    let due = due_cards(&deck, now);
    assert_eq!(due.len(), 2);
    assert_eq!(due[0].id, due_old.id);
    assert_eq!(due[1].id, due_new.id);

    let summary = summarize_due(&deck, now);
    assert_eq!(summary.total, 3);
    assert_eq!(summary.due_now, 2);
    assert_eq!(summary.new_cards, 2);
}

#[test]
fn gpa_subject_semester_and_cumulative_calculations() {
    assert_eq!(score_10_to_4(8.7), 4.0);
    assert_eq!(score_10_to_letter(8.7), "A");
    assert_eq!(score_10_to_4(8.1), 3.5);
    assert_eq!(score_10_to_letter(8.1), "B+");
    assert_eq!(score_10_to_4(3.9), 0.0);
    assert_eq!(score_10_to_letter(3.9), "F");

    let subj_a = SubjectGrades {
        id: "sg1".to_string(),
        name: "HTTT".to_string(),
        linked_subject_id: None,
        credits: 3.0,
        include_in_gpa: true,
        is_starred: false,
        columns: vec![
            GradeItem {
                id: "c1".into(),
                name: "CC".into(),
                weight: 0.1,
                score: Some(9.0),
                max_score: None,
                extra: Default::default(),
            },
            GradeItem {
                id: "c2".into(),
                name: "GK".into(),
                weight: 0.3,
                score: Some(8.0),
                max_score: None,
                extra: Default::default(),
            },
            GradeItem {
                id: "c3".into(),
                name: "CK".into(),
                weight: 0.6,
                score: Some(9.0),
                max_score: None,
                extra: Default::default(),
            },
        ],
        extra: Default::default(),
    };
    let avg_a = calculate_subject_average(&subj_a);
    // 0.1*9 + 0.3*8 + 0.6*9 = 0.9 + 2.4 + 5.4 = 8.7 -> 4.0 (A)
    assert_eq!(avg_a.score_10, Some(8.7));
    assert_eq!(avg_a.score_4, Some(4.0));
    assert_eq!(avg_a.letter, Some("A"));
    assert!(avg_a.is_complete);

    // Percentage weights (10, 40, 50)
    let subj_b = SubjectGrades {
        id: "sg2".to_string(),
        name: "CSDL".to_string(),
        linked_subject_id: None,
        credits: 2.0,
        include_in_gpa: true,
        is_starred: false,
        columns: vec![
            GradeItem {
                id: "c4".into(),
                name: "GK".into(),
                weight: 40.0,
                score: Some(7.0),
                max_score: None,
                extra: Default::default(),
            },
            GradeItem {
                id: "c5".into(),
                name: "CK".into(),
                weight: 60.0,
                score: Some(8.0),
                max_score: None,
                extra: Default::default(),
            },
        ],
        extra: Default::default(),
    };
    let avg_b = calculate_subject_average(&subj_b);
    // (40*7 + 60*8) / 100 = 7.6 -> 3.0 (B)
    assert_eq!(avg_b.score_10, Some(7.6));
    assert_eq!(avg_b.score_4, Some(3.0));

    let subj_excluded = SubjectGrades {
        id: "sg3".to_string(),
        name: "GDTC".to_string(),
        linked_subject_id: None,
        credits: 2.0,
        include_in_gpa: false,
        is_starred: false,
        columns: vec![GradeItem {
            id: "c6".into(),
            name: "CK".into(),
            weight: 1.0,
            score: Some(5.0),
            max_score: None,
            extra: Default::default(),
        }],
        extra: Default::default(),
    };

    let sem = GradeSemester {
        id: "sem1".into(),
        name: "HK1".into(),
        semester_type: "manual".into(),
        linked_semester: None,
        subjects: vec![subj_a, subj_b, subj_excluded],
        created_at: 0,
        updated_at: 0,
        extra: Default::default(),
    };

    let sem_summary = calculate_semester_gpa(&sem);
    assert_eq!(sem_summary.total_credits, 7.0);
    assert_eq!(sem_summary.counted_credits, 5.0);
    // (8.7*3 + 7.6*2) / 5 = (26.1 + 15.2) / 5 = 8.26
    assert_eq!(sem_summary.gpa_10, Some(8.26));
    // (4.0*3 + 3.0*2) / 5 = 18 / 5 = 3.6
    assert_eq!(sem_summary.gpa_4, Some(3.6));

    let cum = calculate_cumulative_gpa(&[sem]);
    assert_eq!(cum.gpa_10, Some(8.26));
    assert_eq!(cum.gpa_4, Some(3.6));
}

#[test]
fn backup_create_list_and_restore_roundtrip() {
    let src = TempDir::new().unwrap();
    let mut ws = Workspace::load(src.path()).unwrap();
    let subj = ws.create_subject("Mạng máy tính", "#EF4444", None).unwrap();
    ws.tasks.push(Task::new("Làm lab TCP", EisenhowerQuadrant::Q1));
    ws.save_tasks().unwrap();
    ws.create_subject_note(Some(&subj.id), "Week 1", "# TCP/IP\nSYN/ACK")
        .unwrap();

    // Cache/audio should NOT be included in backup
    fs::write(ws.audio_cache_dir().join("cached.mp3"), b"cache-bytes").unwrap();

    let zip_path = create_backup(src.path(), None).unwrap();
    assert!(zip_path.exists());

    let listed = list_backups(src.path()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, zip_path);

    let dst = TempDir::new().unwrap();
    let report = restore_backup(&zip_path, dst.path()).unwrap();
    assert!(report.files_restored >= 3);
    assert!(!dst.path().join("Cache/audio/cached.mp3").exists());

    let restored = Workspace::load(dst.path()).unwrap();
    assert_eq!(restored.subjects.len(), 1);
    assert_eq!(restored.subjects[0].slug, "mang-may-tinh");
    assert_eq!(restored.tasks.len(), 1);
    assert_eq!(restored.tasks[0].title, "Làm lab TCP");
    assert_eq!(restored.notes_index.len(), 1);
    let note_text = restored.load_note_content(&restored.notes_index[0]).unwrap();
    assert_eq!(note_text, "# TCP/IP\nSYN/ACK");
}

#[test]
fn theme_auto_mode_hours() {
    assert!(ThemeMode::Dark.is_dark_at_hour(12));
    assert!(!ThemeMode::Light.is_dark_at_hour(22));
    assert!(ThemeMode::Auto.is_dark_at_hour(18));
    assert!(ThemeMode::Auto.is_dark_at_hour(23));
    assert!(ThemeMode::Auto.is_dark_at_hour(0));
    assert!(ThemeMode::Auto.is_dark_at_hour(5));
    assert!(!ThemeMode::Auto.is_dark_at_hour(6));
    assert!(!ThemeMode::Auto.is_dark_at_hour(12));
    assert!(!ThemeMode::Auto.is_dark_at_hour(17));
}
