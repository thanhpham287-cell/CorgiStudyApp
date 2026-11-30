use crate::models::{GradeSemester, SubjectGrades};

/// Computed grade summary for a single subject.
#[derive(Debug, Clone, PartialEq)]
pub struct SubjectAverage {
    pub subject_id: String,
    pub name: String,
    pub credits: f64,
    pub include_in_gpa: bool,
    pub score_10: Option<f64>,
    pub score_4: Option<f64>,
    pub letter: Option<&'static str>,
    pub total_weight: f64,
    pub scored_weight: f64,
    pub is_complete: bool,
}

/// Computed GPA summary for a single semester.
#[derive(Debug, Clone, PartialEq)]
pub struct SemesterGpaSummary {
    pub semester_id: String,
    pub name: String,
    pub gpa_10: Option<f64>,
    pub gpa_4: Option<f64>,
    pub total_credits: f64,
    pub counted_credits: f64,
    pub subjects: Vec<SubjectAverage>,
}

/// Computed cumulative GPA summary across all semesters.
#[derive(Debug, Clone, PartialEq)]
pub struct CumulativeGpaSummary {
    pub gpa_10: Option<f64>,
    pub gpa_4: Option<f64>,
    pub total_credits: f64,
    pub counted_credits: f64,
    pub semesters: Vec<SemesterGpaSummary>,
}

/// Converts a 10-point scale score (`0.0..=10.0`) to standard Vietnamese 4-point scale.
pub fn score_10_to_4(score_10: f64) -> f64 {
    let s = round2(score_10.clamp(0.0, 10.0));
    if s >= 8.5 {
        4.0
    } else if s >= 8.0 {
        3.5
    } else if s >= 7.0 {
        3.0
    } else if s >= 6.5 {
        2.5
    } else if s >= 5.5 {
        2.0
    } else if s >= 5.0 {
        1.5
    } else if s >= 4.0 {
        1.0
    } else {
        0.0
    }
}

/// Converts a 10-point scale score (`0.0..=10.0`) to a letter grade (`A`, `B+`, ..., `F`).
pub fn score_10_to_letter(score_10: f64) -> &'static str {
    let s = round2(score_10.clamp(0.0, 10.0));
    if s >= 8.5 {
        "A"
    } else if s >= 8.0 {
        "B+"
    } else if s >= 7.0 {
        "B"
    } else if s >= 6.5 {
        "C+"
    } else if s >= 5.5 {
        "C"
    } else if s >= 5.0 {
        "D+"
    } else if s >= 4.0 {
        "D"
    } else {
        "F"
    }
}

/// Calculates weighted average on scale 10 and scale 4 for one subject's grade columns.
///
/// Works identically whether column weights are normalized fractions (`0.1`, `0.3`, `0.6`)
/// or percentages (`10`, `30`, `60`).
pub fn calculate_subject_average(subject: &SubjectGrades) -> SubjectAverage {
    let mut total_weight = 0.0;
    let mut scored_weight = 0.0;
    let mut weighted_sum = 0.0;
    let mut all_weighted_scored = true;

    for col in &subject.columns {
        let w = col.weight.max(0.0);
        total_weight += w;
        if let Some(raw_score) = col.score {
            if w > 0.0 {
                let max_score = col.max_score.unwrap_or(10.0);
                let normalized_10 = if max_score > 0.0 {
                    (raw_score / max_score) * 10.0
                } else {
                    0.0
                };
                weighted_sum += normalized_10 * w;
                scored_weight += w;
            }
        } else if w > 0.0 {
            all_weighted_scored = false;
        }
    }

    let score_10 = if scored_weight > 0.0 {
        Some(round2(weighted_sum / scored_weight))
    } else {
        None
    };

    SubjectAverage {
        subject_id: subject.id.clone(),
        name: subject.name.clone(),
        credits: subject.credits,
        include_in_gpa: subject.include_in_gpa,
        score_10,
        score_4: score_10.map(score_10_to_4),
        letter: score_10.map(score_10_to_letter),
        total_weight,
        scored_weight,
        is_complete: scored_weight > 0.0 && all_weighted_scored,
    }
}

/// Calculates credit-weighted semester GPA (scale 10 and scale 4).
pub fn calculate_semester_gpa(semester: &GradeSemester) -> SemesterGpaSummary {
    let subjects: Vec<SubjectAverage> = semester
        .subjects
        .iter()
        .map(calculate_subject_average)
        .collect();

    let (gpa_10, gpa_4, total_credits, counted_credits) = aggregate_gpa(subjects.iter());

    SemesterGpaSummary {
        semester_id: semester.id.clone(),
        name: semester.name.clone(),
        gpa_10,
        gpa_4,
        total_credits,
        counted_credits,
        subjects,
    }
}

/// Calculates credit-weighted cumulative GPA (scale 10 and scale 4) across all semesters.
pub fn calculate_cumulative_gpa(semesters: &[GradeSemester]) -> CumulativeGpaSummary {
    let semester_summaries: Vec<SemesterGpaSummary> =
        semesters.iter().map(calculate_semester_gpa).collect();

    let (gpa_10, gpa_4, total_credits, counted_credits) =
        aggregate_gpa(semester_summaries.iter().flat_map(|s| s.subjects.iter()));

    CumulativeGpaSummary {
        gpa_10,
        gpa_4,
        total_credits,
        counted_credits,
        semesters: semester_summaries,
    }
}

fn aggregate_gpa<'a>(
    subjects: impl Iterator<Item = &'a SubjectAverage>,
) -> (Option<f64>, Option<f64>, f64, f64) {
    let mut total_credits = 0.0;
    let mut counted_credits = 0.0;
    let mut sum_10 = 0.0;
    let mut sum_4 = 0.0;

    for subj in subjects {
        let credits = subj.credits.max(0.0);
        total_credits += credits;
        if subj.include_in_gpa && credits > 0.0 {
            if let (Some(s10), Some(s4)) = (subj.score_10, subj.score_4) {
                counted_credits += credits;
                sum_10 += s10 * credits;
                sum_4 += s4 * credits;
            }
        }
    }

    if counted_credits > 0.0 {
        (
            Some(round2(sum_10 / counted_credits)),
            Some(round2(sum_4 / counted_credits)),
            total_credits,
            counted_credits,
        )
    } else {
        (None, None, total_credits, 0.0)
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
