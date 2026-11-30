use crate::models::{Flashcard, FsrsCardState, FsrsStateKind, SrsAlgorithm};

pub const MS_PER_DAY: i64 = 86_400_000;

/// User recall rating during flashcard review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewRating {
    Again,
    Hard,
    Good,
    Easy,
}

impl ReviewRating {
    /// SM-2 quality grade (`0..=5`).
    pub fn sm2_quality(self) -> u8 {
        match self {
            Self::Again => 1,
            Self::Hard => 3,
            Self::Good => 4,
            Self::Easy => 5,
        }
    }

    /// FSRS grade (`1..=4`).
    pub fn fsrs_grade(self) -> u8 {
        match self {
            Self::Again => 1,
            Self::Hard => 2,
            Self::Good => 3,
            Self::Easy => 4,
        }
    }
}

/// Result returned after reviewing a flashcard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReviewOutcome {
    pub interval_days: u32,
    pub next_review_date: i64,
    pub ease_factor: f64,
    pub repetitions: u32,
}

/// Due deck statistics at a point in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DueSummary {
    pub total: usize,
    pub due_now: usize,
    pub new_cards: usize,
    pub review_cards: usize,
}

/// Returns `true` if `card` is due for review at `now_ms`.
pub fn is_card_due(card: &Flashcard, now_ms: i64) -> bool {
    card.next_review_date <= now_ms
}

/// Returns references to all due cards sorted by `next_review_date` ascending.
pub fn due_cards(cards: &[Flashcard], now_ms: i64) -> Vec<&Flashcard> {
    let mut due: Vec<&Flashcard> = cards.iter().filter(|c| is_card_due(c, now_ms)).collect();
    due.sort_by_key(|c| c.next_review_date);
    due
}

/// Returns indices of all due cards sorted by `next_review_date` ascending.
pub fn due_card_indices(cards: &[Flashcard], now_ms: i64) -> Vec<usize> {
    let mut indices: Vec<usize> = cards
        .iter()
        .enumerate()
        .filter(|(_, c)| is_card_due(c, now_ms))
        .map(|(i, _)| i)
        .collect();
    indices.sort_by_key(|&i| cards[i].next_review_date);
    indices
}

/// Summarizes total, due, new, and review counts across `cards`.
pub fn summarize_due(cards: &[Flashcard], now_ms: i64) -> DueSummary {
    let mut summary = DueSummary {
        total: cards.len(),
        ..Default::default()
    };
    for card in cards {
        if is_card_due(card, now_ms) {
            summary.due_now += 1;
            if card.repetitions == 0 {
                summary.new_cards += 1;
            } else {
                summary.review_cards += 1;
            }
        }
    }
    summary
}

/// Previews the next interval (in days) for `[Again, Hard, Good, Easy]` without mutating `card`.
pub fn preview_intervals(card: &Flashcard, algorithm: SrsAlgorithm, now_ms: i64) -> [u32; 4] {
    let ratings = [
        ReviewRating::Again,
        ReviewRating::Hard,
        ReviewRating::Good,
        ReviewRating::Easy,
    ];
    let mut out = [1u32; 4];
    for (idx, rating) in ratings.iter().enumerate() {
        let mut clone = card.clone();
        out[idx] = review_card(&mut clone, *rating, algorithm, now_ms).interval_days;
    }
    out
}

/// Applies a review rating to `card` using the selected SRS algorithm (`Sm2` or `Fsrs`).
pub fn review_card(
    card: &mut Flashcard,
    rating: ReviewRating,
    algorithm: SrsAlgorithm,
    now_ms: i64,
) -> ReviewOutcome {
    match algorithm {
        SrsAlgorithm::Sm2 => review_sm2(card, rating, now_ms),
        SrsAlgorithm::Fsrs => review_fsrs(card, rating, now_ms),
    }
}

/// Standard SuperMemo-2 (SM-2) scheduler, backward-compatible with `flashcards.json`.
pub fn review_sm2(card: &mut Flashcard, rating: ReviewRating, now_ms: i64) -> ReviewOutcome {
    let q = f64::from(rating.sm2_quality());
    let old_ef = if card.ease_factor < 1.3 {
        2.5
    } else {
        card.ease_factor
    };

    let new_ef = (old_ef + (0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02))).max(1.3);

    let (new_reps, new_interval) = if rating == ReviewRating::Again {
        (0, 1)
    } else {
        let reps = card.repetitions.saturating_add(1);
        let interval = match card.repetitions {
            0 => match rating {
                ReviewRating::Easy => 4,
                _ => 1,
            },
            1 => match rating {
                ReviewRating::Hard => 4,
                ReviewRating::Easy => 8,
                _ => 6,
            },
            _ => {
                let base = f64::from(card.interval.max(1));
                let mult = match rating {
                    ReviewRating::Hard => 1.2,
                    ReviewRating::Good => new_ef,
                    ReviewRating::Easy => new_ef * 1.3,
                    ReviewRating::Again => 1.0,
                };
                (base * mult).round().max(1.0) as u32
            }
        };
        (reps, interval)
    };

    card.ease_factor = (new_ef * 100.0).round() / 100.0;
    card.repetitions = new_reps;
    card.interval = new_interval;
    card.next_review_date = now_ms + i64::from(new_interval) * MS_PER_DAY;

    ReviewOutcome {
        interval_days: new_interval,
        next_review_date: card.next_review_date,
        ease_factor: card.ease_factor,
        repetitions: card.repetitions,
    }
}

/// FSRS-inspired Pure Rust scheduler operating on `card.fsrs_state` (with 90% target retention).
pub fn review_fsrs(card: &mut Flashcard, rating: ReviewRating, now_ms: i64) -> ReviewOutcome {
    const DESIRED_RETENTION: f64 = 0.9;
    const FACTOR: f64 = 19.0 / 81.0;
    const DECAY: f64 = -0.5;

    let mut state = card.fsrs_state.clone().unwrap_or_else(|| {
        if card.repetitions > 0 && card.interval > 0 {
            FsrsCardState {
                stability: f64::from(card.interval),
                difficulty: (10.0 - (card.ease_factor - 1.3) * 3.0).clamp(1.0, 10.0),
                elapsed_days: card.interval,
                scheduled_days: card.interval,
                reps: card.repetitions,
                lapses: 0,
                state: FsrsStateKind::Review,
                last_review: Some(now_ms - i64::from(card.interval) * MS_PER_DAY),
            }
        } else {
            FsrsCardState::default()
        }
    });

    let elapsed_days = match state.last_review {
        Some(prev) => ((now_ms - prev).max(0) / MS_PER_DAY) as u32,
        None => 0,
    };
    state.elapsed_days = elapsed_days;

    let grade = f64::from(rating.fsrs_grade()); // 1..=4

    if state.reps == 0 || state.stability <= 0.0 {
        state.stability = match rating {
            ReviewRating::Again => 0.4,
            ReviewRating::Hard => 1.2,
            ReviewRating::Good => 3.1,
            ReviewRating::Easy => 8.3,
        };
        state.difficulty = (7.2 - 1.05 * (grade - 1.0)).clamp(1.0, 10.0);
        state.reps = 1;
        if rating == ReviewRating::Again {
            state.lapses += 1;
            state.state = FsrsStateKind::Learning;
        } else {
            state.state = FsrsStateKind::Review;
        }
    } else {
        let retrievability =
            (1.0 + FACTOR * f64::from(elapsed_days) / state.stability.max(0.1)).powf(DECAY);
        let d_init_good = 5.0;
        let next_d = state.difficulty - 0.8 * (grade - 3.0);
        state.difficulty = (0.2 * d_init_good + 0.8 * next_d).clamp(1.0, 10.0);

        if rating == ReviewRating::Again {
            state.lapses += 1;
            state.state = FsrsStateKind::Relearning;
            state.stability = (1.6
                * (11.0 - state.difficulty).powf(0.25)
                * state.stability.max(0.1).powf(0.2)
                * (2.2 * (1.0 - retrievability)).exp().min(2.5))
            .max(0.4)
            .min(state.stability.max(0.4));
        } else {
            state.state = FsrsStateKind::Review;
            let hard_penalty = if rating == ReviewRating::Hard { 0.8 } else { 1.0 };
            let easy_bonus = if rating == ReviewRating::Easy { 1.3 } else { 1.0 };
            let gain = 1.0
                + (1.8_f64.exp() - 1.0)
                    * (11.0 - state.difficulty)
                    * state.stability.max(0.1).powf(-0.15)
                    * ((1.0 - retrievability) * 2.5).exp_m1()
                    * hard_penalty
                    * easy_bonus;
            state.stability = (state.stability * gain.max(1.05)).clamp(0.4, 36_500.0);
        }
        state.reps = state.reps.saturating_add(1);
    }

    let scheduled_days = if rating == ReviewRating::Again {
        1
    } else {
        let raw_days =
            (state.stability / FACTOR) * (DESIRED_RETENTION.powf(1.0 / DECAY) - 1.0);
        let base_days = raw_days.round().max(1.0) as u32;
        match rating {
            ReviewRating::Easy => base_days.max(2),
            _ => base_days,
        }
    };

    state.scheduled_days = scheduled_days;
    state.last_review = Some(now_ms);

    card.interval = scheduled_days;
    card.repetitions = if rating == ReviewRating::Again {
        0
    } else {
        card.repetitions.saturating_add(1)
    };
    card.next_review_date = now_ms + i64::from(scheduled_days) * MS_PER_DAY;
    card.fsrs_state = Some(state);

    ReviewOutcome {
        interval_days: scheduled_days,
        next_review_date: card.next_review_date,
        ease_factor: card.ease_factor,
        repetitions: card.repetitions,
    }
}
