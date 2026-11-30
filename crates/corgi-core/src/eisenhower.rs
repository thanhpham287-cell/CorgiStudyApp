use std::cmp::Ordering;

use crate::models::{EisenhowerQuadrant, Task};

/// Default threshold before deadline when a Q2 task is suggested for promotion to Q1 (48 hours).
pub const DEFAULT_URGENCY_THRESHOLD_MS: i64 = 48 * 60 * 60 * 1000;

/// Filter criteria for the Eisenhower 2x2 matrix.
#[derive(Debug, Clone, Default)]
pub struct TaskFilter {
    pub subject_id: Option<String>,
    pub include_completed: bool,
    pub search_query: Option<String>,
}

impl TaskFilter {
    pub fn all() -> Self {
        Self {
            subject_id: None,
            include_completed: true,
            search_query: None,
        }
    }

    pub fn active_only() -> Self {
        Self {
            subject_id: None,
            include_completed: false,
            search_query: None,
        }
    }

    /// Returns true if `task` matches this filter.
    pub fn matches(&self, task: &Task) -> bool {
        if !self.include_completed && task.completed {
            return false;
        }
        if let Some(ref sid) = self.subject_id {
            if task.subject_id.as_deref() != Some(sid.as_str()) {
                return false;
            }
        }
        if let Some(ref q) = self.search_query {
            let needle = q.trim().to_lowercase();
            if !needle.is_empty() {
                let in_title = task.title.to_lowercase().contains(&needle);
                let in_desc = task.description.to_lowercase().contains(&needle);
                if !in_title && !in_desc {
                    return false;
                }
            }
        }
        true
    }
}

/// Tasks partitioned and sorted into the 4 Eisenhower quadrants.
#[derive(Debug, Clone, Default)]
pub struct EisenhowerMatrix<'a> {
    pub q1: Vec<&'a Task>,
    pub q2: Vec<&'a Task>,
    pub q3: Vec<&'a Task>,
    pub q4: Vec<&'a Task>,
}

impl<'a> EisenhowerMatrix<'a> {
    pub fn quadrant(&self, q: EisenhowerQuadrant) -> &[&'a Task] {
        match q {
            EisenhowerQuadrant::Q1 => &self.q1,
            EisenhowerQuadrant::Q2 => &self.q2,
            EisenhowerQuadrant::Q3 => &self.q3,
            EisenhowerQuadrant::Q4 => &self.q4,
        }
    }
}

/// Index-based Eisenhower partition (allows mutating tasks directly in `Workspace::tasks`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EisenhowerIndexBuckets {
    pub q1: Vec<usize>,
    pub q2: Vec<usize>,
    pub q3: Vec<usize>,
    pub q4: Vec<usize>,
}

impl EisenhowerIndexBuckets {
    pub fn quadrant(&self, q: EisenhowerQuadrant) -> &[usize] {
        match q {
            EisenhowerQuadrant::Q1 => &self.q1,
            EisenhowerQuadrant::Q2 => &self.q2,
            EisenhowerQuadrant::Q3 => &self.q3,
            EisenhowerQuadrant::Q4 => &self.q4,
        }
    }
}

/// Suggestion to promote an important Q2 task to Q1 because its deadline is approaching or overdue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrgencySuggestion {
    pub task_id: String,
    pub title: String,
    pub deadline: i64,
    pub remaining_ms: i64,
    pub overdue: bool,
}

/// Ordering comparator inside each quadrant:
/// 1. Incomplete tasks before completed tasks (completed pushed to bottom).
/// 2. Incomplete: earliest deadline first (`Some` before `None`), then `created_at` ascending, then `title`.
/// 3. Completed: most recently completed first (`completed_at` descending), then `title`.
pub fn compare_tasks_in_quadrant(a: &Task, b: &Task) -> Ordering {
    match a.completed.cmp(&b.completed) {
        Ordering::Equal => {}
        non_eq => return non_eq,
    }

    if !a.completed {
        match (a.deadline, b.deadline) {
            (Some(da), Some(db)) => match da.cmp(&db) {
                Ordering::Equal => {}
                non_eq => return non_eq,
            },
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => {}
        }
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.title.cmp(&b.title))
    } else {
        b.completed_at
            .unwrap_or(0)
            .cmp(&a.completed_at.unwrap_or(0))
            .then_with(|| a.title.cmp(&b.title))
    }
}

/// Filters and sorts tasks into the 4 Eisenhower quadrants.
pub fn partition_tasks<'a>(tasks: &'a [Task], filter: &TaskFilter) -> EisenhowerMatrix<'a> {
    let mut matrix = EisenhowerMatrix::default();
    for task in tasks {
        if !filter.matches(task) {
            continue;
        }
        match task.eisenhower_quadrant {
            EisenhowerQuadrant::Q1 => matrix.q1.push(task),
            EisenhowerQuadrant::Q2 => matrix.q2.push(task),
            EisenhowerQuadrant::Q3 => matrix.q3.push(task),
            EisenhowerQuadrant::Q4 => matrix.q4.push(task),
        }
    }
    matrix.q1.sort_by(|a, b| compare_tasks_in_quadrant(a, b));
    matrix.q2.sort_by(|a, b| compare_tasks_in_quadrant(a, b));
    matrix.q3.sort_by(|a, b| compare_tasks_in_quadrant(a, b));
    matrix.q4.sort_by(|a, b| compare_tasks_in_quadrant(a, b));
    matrix
}

/// Filters and sorts task indices into the 4 Eisenhower quadrants.
pub fn partition_task_indices(tasks: &[Task], filter: &TaskFilter) -> EisenhowerIndexBuckets {
    let mut buckets = EisenhowerIndexBuckets::default();
    for (idx, task) in tasks.iter().enumerate() {
        if !filter.matches(task) {
            continue;
        }
        match task.eisenhower_quadrant {
            EisenhowerQuadrant::Q1 => buckets.q1.push(idx),
            EisenhowerQuadrant::Q2 => buckets.q2.push(idx),
            EisenhowerQuadrant::Q3 => buckets.q3.push(idx),
            EisenhowerQuadrant::Q4 => buckets.q4.push(idx),
        }
    }
    for list in [
        &mut buckets.q1,
        &mut buckets.q2,
        &mut buckets.q3,
        &mut buckets.q4,
    ] {
        list.sort_by(|&ia, &ib| compare_tasks_in_quadrant(&tasks[ia], &tasks[ib]));
    }
    buckets
}

/// Detects incomplete Q2 tasks whose deadline is within `threshold_ms` (or already overdue).
pub fn detect_q2_promotion_suggestions(
    tasks: &[Task],
    now_ms: i64,
    threshold_ms: i64,
) -> Vec<UrgencySuggestion> {
    let mut suggestions: Vec<UrgencySuggestion> = tasks
        .iter()
        .filter(|t| !t.completed && t.eisenhower_quadrant == EisenhowerQuadrant::Q2)
        .filter_map(|t| {
            let dl = t.deadline?;
            let remaining = dl - now_ms;
            if remaining <= threshold_ms {
                Some(UrgencySuggestion {
                    task_id: t.id.clone(),
                    title: t.title.clone(),
                    deadline: dl,
                    remaining_ms: remaining,
                    overdue: remaining < 0,
                })
            } else {
                None
            }
        })
        .collect();

    suggestions.sort_by_key(|s| s.deadline);
    suggestions
}

/// Moves a task to a quadrant by numeric shortcut (`1..=4`). Returns `false` if invalid key.
pub fn move_task_to_quadrant_number(task: &mut Task, number: u8, now_ms: i64) -> bool {
    if let Some(q) = EisenhowerQuadrant::from_number(number) {
        task.set_quadrant(q, now_ms);
        true
    } else {
        false
    }
}

/// Promotes the specified task IDs from Q2 to Q1. Returns the number of promoted tasks.
pub fn promote_tasks_to_q1(tasks: &mut [Task], task_ids: &[String], now_ms: i64) -> usize {
    let mut count = 0usize;
    for task in tasks.iter_mut() {
        if task_ids.iter().any(|id| id == &task.id)
            && task.eisenhower_quadrant != EisenhowerQuadrant::Q1
        {
            task.set_quadrant(EisenhowerQuadrant::Q1, now_ms);
            count += 1;
        }
    }
    count
}
