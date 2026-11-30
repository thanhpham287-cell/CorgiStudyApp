//! Spaced Repetition Flashcards view supporting both SM-2 and FSRS algorithms,
//! Deck/Subject filtering, Study Mode with live interval previews, and full CRUD.

use corgi_core::srs::{
    is_card_due, preview_intervals, review_card, summarize_due, ReviewRating,
};
use corgi_core::{now_ms, Flashcard, SrsAlgorithm};
use corgi_ui::{
    icons, Badge, BadgeTone, Card, MarkdownViewer, Modal, Palette, StatCard, UiExt, UiMetrics,
};
use egui::{Color32, Key, Modifiers, RichText, ScrollArea, Stroke, TextEdit, Ui};

use crate::state::AppState;
use crate::views::study_state::{
    format_timestamp_vi, parse_hex_color, FlashcardViewMode,
};

#[derive(Clone)]
enum ManageAction {
    Edit(String),
    ResetDueNow(String),
    Delete(String),
}

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let now = now_ms();

    // Header: Mode toggle + SM-2 / FSRS switch + Add Card
    ui.horizontal_wrapped(|ui| {
        ui.section_title("Flashcards & Ôn tập SRS");
        ui.space_sm();

        let is_study = state.study.flashcards.mode == FlashcardViewMode::Study;
        if ui
            .selectable_label(is_study, format!("{} Chế độ Ôn tập", icons::PLAY))
            .clicked()
        {
            state.study.flashcards.mode = FlashcardViewMode::Study;
        }
        if ui
            .selectable_label(!is_study, format!("{} Quản lý thẻ", icons::MENU))
            .clicked()
        {
            state.study.flashcards.mode = FlashcardViewMode::Manage;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add_btn = egui::Button::new(
                RichText::new(format!("{} Thêm thẻ mới", icons::PLUS))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(add_btn).clicked() {
                open_create_card_modal(state);
            }

            // Live SRS Algorithm toggle (SM-2 vs FSRS)
            let cur_algo = state.workspace.settings.srs_algorithm;
            if ui
                .selectable_label(cur_algo == SrsAlgorithm::Fsrs, "FSRS")
                .on_hover_text("Free Spaced Repetition Scheduler (hiện đại, mục tiêu nhớ 90%)")
                .clicked()
                && cur_algo != SrsAlgorithm::Fsrs
            {
                set_srs_algorithm(state, SrsAlgorithm::Fsrs);
            }
            if ui
                .selectable_label(cur_algo == SrsAlgorithm::Sm2, "SM-2")
                .on_hover_text("SuperMemo-2 cổ điển (tương thích hoàn toàn dữ liệu cũ)")
                .clicked()
                && cur_algo != SrsAlgorithm::Sm2
            {
                set_srs_algorithm(state, SrsAlgorithm::Sm2);
            }
            ui.muted_label("Thuật toán:");
        });
    });

    ui.space_sm();

    // Filter bar (Subject + Deck)
    let mut distinct_decks: Vec<String> = state
        .workspace
        .flashcards
        .iter()
        .filter_map(|c| c.deck.as_ref())
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .collect();
    distinct_decks.sort();
    distinct_decks.dedup();

    Card::new()
        .padding(egui::Margin::symmetric(14.0, 10.0))
        .elevated(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.muted_label("Môn học:");
                let subj_text = state
                    .study
                    .flashcards
                    .filter_subject_id
                    .as_deref()
                    .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Tất cả môn học".to_string());

                egui::ComboBox::from_id_salt("fc_subject_filter")
                    .selected_text(subj_text)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                state.study.flashcards.filter_subject_id.is_none(),
                                "Tất cả môn học",
                            )
                            .clicked()
                        {
                            state.study.flashcards.filter_subject_id = None;
                            state.study.flashcards.study_flipped = false;
                        }
                        for subj in &state.workspace.subjects {
                            let sel = state.study.flashcards.filter_subject_id.as_deref()
                                == Some(subj.id.as_str());
                            if ui.selectable_label(sel, &subj.name).clicked() {
                                state.study.flashcards.filter_subject_id = Some(subj.id.clone());
                                state.study.flashcards.study_flipped = false;
                            }
                        }
                    });

                ui.separator();
                ui.muted_label("Bộ thẻ (Deck):");
                let deck_text = state
                    .study
                    .flashcards
                    .filter_deck
                    .clone()
                    .unwrap_or_else(|| "Tất cả bộ thẻ".to_string());

                egui::ComboBox::from_id_salt("fc_deck_filter")
                    .selected_text(deck_text)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                state.study.flashcards.filter_deck.is_none(),
                                "Tất cả bộ thẻ",
                            )
                            .clicked()
                        {
                            state.study.flashcards.filter_deck = None;
                            state.study.flashcards.study_flipped = false;
                        }
                        for deck in &distinct_decks {
                            let sel = state.study.flashcards.filter_deck.as_deref()
                                == Some(deck.as_str());
                            if ui.selectable_label(sel, deck).clicked() {
                                state.study.flashcards.filter_deck = Some(deck.clone());
                                state.study.flashcards.study_flipped = false;
                            }
                        }
                    });

                if state.study.flashcards.mode == FlashcardViewMode::Manage {
                    ui.separator();
                    ui.add(
                        TextEdit::singleline(&mut state.study.flashcards.search_query)
                            .hint_text(format!("{} Tìm nội dung thẻ...", icons::SEARCH))
                            .desired_width(210.0),
                    );
                }
            });
        });

    ui.space_sm();

    // Compute filtered subset + DueSummary via `corgi_core::srs::summarize_due`
    let subj_filter = state.study.flashcards.filter_subject_id.as_deref();
    let deck_filter = state.study.flashcards.filter_deck.as_deref();

    let filtered_cards: Vec<Flashcard> = state
        .workspace
        .flashcards
        .iter()
        .filter(|c| match subj_filter {
            Some(sid) => c.subject_id.as_deref() == Some(sid),
            None => true,
        })
        .filter(|c| match deck_filter {
            Some(d) => c.deck.as_deref().map(str::trim) == Some(d),
            None => true,
        })
        .cloned()
        .collect();

    let summary = summarize_due(&filtered_cards, now);
    let total_str = summary.total.to_string();
    let due_str = summary.due_now.to_string();
    let new_str = summary.new_cards.to_string();
    let rev_str = summary.review_cards.to_string();
    let session_str = format!("Đã ôn {} thẻ phiên này", state.study.flashcards.session_reviewed);

    ui.horizontal_wrapped(|ui| {
        ui.add(
            StatCard::new("Cần ôn ngay", &due_str)
                .subtitle(&session_str)
                .icon(icons::PLAY)
                .accent(if summary.due_now > 0 { p.warning } else { p.success })
                .width(185.0),
        );
        ui.add(
            StatCard::new("Thẻ mới đến hạn", &new_str)
                .subtitle("Chưa học lần nào")
                .icon(icons::PLUS)
                .accent(p.info)
                .width(175.0),
        );
        ui.add(
            StatCard::new("Thẻ ôn tập lại", &rev_str)
                .subtitle("Đang củng cố trí nhớ")
                .icon(icons::REFRESH)
                .accent(p.primary)
                .width(175.0),
        );
        ui.add(
            StatCard::new("Tổng số thẻ", &total_str)
                .subtitle(match state.workspace.settings.srs_algorithm {
                    SrsAlgorithm::Sm2 => "Thuật toán: SM-2",
                    SrsAlgorithm::Fsrs => "Thuật toán: FSRS",
                })
                .icon(icons::COPY)
                .accent(p.secondary)
                .width(175.0),
        );
    });

    ui.space_md();

    match state.study.flashcards.mode {
        FlashcardViewMode::Study => render_study_mode(ui, state, now, &p, &m),
        FlashcardViewMode::Manage => render_manage_mode(ui, state, now, &p, &m),
    }

    render_card_crud_modal(ui.ctx(), state, &p);
}

fn set_srs_algorithm(state: &mut AppState, algo: SrsAlgorithm) {
    state.workspace.settings.srs_algorithm = algo;
    state.workspace.revisions.settings = state.workspace.revisions.settings.wrapping_add(1);
    let _ = state.workspace.save_settings();
    let name = match algo {
        SrsAlgorithm::Sm2 => "SM-2 (SuperMemo-2)",
        SrsAlgorithm::Fsrs => "FSRS (Free Spaced Repetition Scheduler)",
    };
    state.toasts.info(format!("Đã chuyển thuật toán ôn tập sang {name}"));
}

fn render_study_mode(ui: &mut Ui, state: &mut AppState, now: i64, p: &Palette, m: &UiMetrics) {
    let subj_filter = state.study.flashcards.filter_subject_id.as_deref();
    let deck_filter = state.study.flashcards.filter_deck.as_deref();

    // Find next due card index in `state.workspace.flashcards`
    let mut due_indices: Vec<usize> = state
        .workspace
        .flashcards
        .iter()
        .enumerate()
        .filter(|(_, c)| is_card_due(c, now))
        .filter(|(_, c)| match subj_filter {
            Some(sid) => c.subject_id.as_deref() == Some(sid),
            None => true,
        })
        .filter(|(_, c)| match deck_filter {
            Some(d) => c.deck.as_deref().map(str::trim) == Some(d),
            None => true,
        })
        .map(|(i, _)| i)
        .collect();

    due_indices.sort_by_key(|&i| state.workspace.flashcards[i].next_review_date);

    let Some(&active_idx) = due_indices.first() else {
        Card::new()
            .heading("Tuyệt vời! Bạn đã hoàn thành hết thẻ cần ôn hôm nay")
            .subtitle("Không còn thẻ nào đến hạn trong bộ lọc hiện tại.")
            .accent_bar(p.success)
            .show(ui, |ui| {
                ui.space_xs();
                ui.muted_label(
                    "Bạn có thể tạo thêm thẻ mới, chọn bộ thẻ khác, hoặc chuyển sang tab \"Quản lý thẻ\" để xem toàn bộ kho thẻ.",
                );
                ui.space_sm();
                ui.horizontal(|ui| {
                    if ui
                        .button(format!("{} Thêm Flashcard mới", icons::PLUS))
                        .clicked()
                    {
                        open_create_card_modal(state);
                    }
                    if ui
                        .button(format!("{} Xem danh sách thẻ", icons::MENU))
                        .clicked()
                    {
                        state.study.flashcards.mode = FlashcardViewMode::Manage;
                    }
                });
            });
        return;
    };

    let card = state.workspace.flashcards[active_idx].clone();
    let algo = state.workspace.settings.srs_algorithm;
    let intervals = preview_intervals(&card, algo, now);
    let remaining_due = due_indices.len();

    // Keyboard shortcuts when no text input is focused
    let any_focused = ui.ctx().memory(|mem| mem.focused().is_some());
    let mut chosen_rating: Option<ReviewRating> = None;

    if !any_focused && !state.study.flashcards.modal_open {
        if !state.study.flashcards.study_flipped {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
                state.study.flashcards.study_flipped = true;
            }
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num1)) {
            chosen_rating = Some(ReviewRating::Again);
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num2)) {
            chosen_rating = Some(ReviewRating::Hard);
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num3))
            || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space))
        {
            chosen_rating = Some(ReviewRating::Good);
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num4)) {
            chosen_rating = Some(ReviewRating::Easy);
        }
    }

    Card::new()
        .accent_bar(p.primary)
        .padding(egui::Margin::same(22.0))
        .show(ui, |ui| {
            // Card metadata header
            ui.horizontal_wrapped(|ui| {
                ui.add(Badge::new(&format!("Còn {remaining_due} thẻ cần ôn")).tone(BadgeTone::Warning));

                if let Some(ref sid) = card.subject_id {
                    if let Some(subj) = state.workspace.subjects.iter().find(|s| &s.id == sid) {
                        let c = parse_hex_color(&subj.color, p.primary);
                        ui.add(Badge::new(&subj.name).color(c));
                    }
                }
                if let Some(ref deck) = card.deck {
                    if !deck.trim().is_empty() {
                        ui.add(Badge::new(deck).tone(BadgeTone::Info));
                    }
                }

                let stats_badge = match algo {
                    SrsAlgorithm::Sm2 => format!(
                        "SM-2 • Lặp: {} • EF: {:.2} • Chu kỳ: {}d",
                        card.repetitions, card.ease_factor, card.interval
                    ),
                    SrsAlgorithm::Fsrs => {
                        if let Some(ref fsrs) = card.fsrs_state {
                            format!(
                                "FSRS • S: {:.1}d • D: {:.1} • Lặp: {}",
                                fsrs.stability, fsrs.difficulty, fsrs.reps
                            )
                        } else {
                            format!("FSRS • Thẻ mới (Lặp: {})", card.repetitions)
                        }
                    }
                };
                ui.add(Badge::new(&stats_badge).tone(BadgeTone::Neutral));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_button(ui, icons::EDIT, "Chỉnh sửa thẻ này").clicked() {
                        open_edit_card_modal(state, &card.id);
                    }
                });
            });

            ui.space_md();
            ui.muted_label("MẶT TRƯỚC (CÂU HỎI / KHÁI NIỆM)");
            ui.space_xs();

            egui::Frame::none()
                .fill(p.surface_alt)
                .rounding(egui::Rounding::same(m.radius_md))
                .inner_margin(egui::Margin::same(16.0))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(90.0);
                    MarkdownViewer::new().show(ui, &card.content);
                });

            if let Some(ref src) = card.source_url {
                if !src.trim().is_empty() {
                    ui.space_xs();
                    ui.muted_label(format!("Nguồn: {src}"));
                }
            }

            ui.space_md();

            if !state.study.flashcards.study_flipped {
                ui.vertical_centered(|ui| {
                    let flip_btn = egui::Button::new(
                        RichText::new(format!("{} Lật thẻ xem đáp án (Space)", icons::EYE))
                            .size(m.font_ct)
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .min_size(egui::vec2(280.0, 42.0));

                    if ui.add(flip_btn).clicked() {
                        state.study.flashcards.study_flipped = true;
                    }
                });
            } else {
                ui.separator();
                ui.space_sm();
                ui.muted_label("MẶT SAU (ĐÁP ÁN / GIẢI THÍCH)");
                ui.space_xs();

                egui::Frame::none()
                    .fill(corgi_ui::with_alpha(
                        p.primary,
                        if p.is_dark { 22 } else { 14 },
                    ))
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(egui::Rounding::same(m.radius_md))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(80.0);
                        match card.back.as_deref() {
                            Some(back_md) if !back_md.trim().is_empty() => {
                                MarkdownViewer::new().show(ui, back_md);
                            }
                            _ => {
                                ui.muted_label(
                                    "(Thẻ ghi nhớ 1 mặt — đánh giá mức độ nhớ của bạn bên dưới)",
                                );
                            }
                        }
                    });

                ui.space_md();
                ui.muted_label("Đánh giá mức độ ghi nhớ (Phím tắt 1 · 2 · 3 · 4):");
                ui.space_xs();

                let ratings_meta: [(ReviewRating, &str, u32, Color32); 4] = [
                    (ReviewRating::Again, "1 · Quên (Again)", intervals[0], p.danger),
                    (ReviewRating::Hard, "2 · Khó (Hard)", intervals[1], p.warning),
                    (ReviewRating::Good, "3 · Tốt (Good)", intervals[2], p.success),
                    (ReviewRating::Easy, "4 · Dễ (Easy)", intervals[3], p.info),
                ];

                ui.columns(4, |cols| {
                    for (col_idx, (rating, title, days, accent)) in
                        ratings_meta.into_iter().enumerate()
                    {
                        let col = &mut cols[col_idx];
                        let label_txt = format!("{title}\nSau {days} ngày");
                        let btn = egui::Button::new(
                            RichText::new(label_txt)
                                .size(m.font_sm)
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(accent)
                        .min_size(egui::vec2(col.available_width(), 48.0));

                        if col.add(btn).clicked() {
                            chosen_rating = Some(rating);
                        }
                    }
                });
            }
        });

    if let Some(rating) = chosen_rating {
        let outcome = review_card(
            &mut state.workspace.flashcards[active_idx],
            rating,
            algo,
            now,
        );
        state.workspace.revisions.flashcards =
            state.workspace.revisions.flashcards.wrapping_add(1);
        state.study.flashcards.study_flipped = false;
        state.study.flashcards.session_reviewed =
            state.study.flashcards.session_reviewed.saturating_add(1);

        match state.workspace.save_flashcards() {
            Ok(()) => {
                state.toasts.info(format!(
                    "Hẹn ôn lại sau {} ngày",
                    outcome.interval_days
                ));
            }
            Err(err) => {
                state
                    .toasts
                    .error("Lỗi lưu flashcards.json", Some(err.to_string()));
            }
        }
    }
}

fn render_manage_mode(ui: &mut Ui, state: &mut AppState, now: i64, p: &Palette, m: &UiMetrics) {
    let query = state.study.flashcards.search_query.trim().to_lowercase();
    let subj_filter = state.study.flashcards.filter_subject_id.as_deref();
    let deck_filter = state.study.flashcards.filter_deck.as_deref();

    let indices: Vec<usize> = state
        .workspace
        .flashcards
        .iter()
        .enumerate()
        .filter(|(_, c)| match subj_filter {
            Some(sid) => c.subject_id.as_deref() == Some(sid),
            None => true,
        })
        .filter(|(_, c)| match deck_filter {
            Some(d) => c.deck.as_deref().map(str::trim) == Some(d),
            None => true,
        })
        .filter(|(_, c)| {
            query.is_empty()
                || c.content.to_lowercase().contains(&query)
                || c.back
                    .as_deref()
                    .is_some_and(|b| b.to_lowercase().contains(&query))
                || c.deck
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect();

    if indices.is_empty() {
        Card::new().elevated(false).show(ui, |ui| {
            ui.muted_label("Không có thẻ Flashcard nào khớp bộ lọc.");
        });
        return;
    }

    let mut action: Option<ManageAction> = None;
    let row_h = 72.0;

    ScrollArea::vertical()
        .id_salt("flashcards_manage_virtual_list")
        .auto_shrink([false, false])
        .show_rows(ui, row_h, indices.len(), |ui, range| {
            for row_i in range {
                let idx = indices[row_i];
                let card = &state.workspace.flashcards[idx];
                let due = is_card_due(card, now);

                egui::Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(egui::Rounding::same(m.radius_md))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 150.0).max(160.0));
                                let preview_front = single_line_excerpt(&card.content, 95);
                                ui.strong_label(preview_front);

                                ui.horizontal_wrapped(|ui| {
                                    if due {
                                        ui.add(Badge::new("Đến hạn").tone(BadgeTone::Warning));
                                    } else {
                                        ui.add(
                                            Badge::new(&format!(
                                                "Ôn: {}",
                                                format_timestamp_vi(card.next_review_date)
                                            ))
                                            .tone(BadgeTone::Success),
                                        );
                                    }
                                    if let Some(ref sid) = card.subject_id {
                                        if let Some(subj) = state
                                            .workspace
                                            .subjects
                                            .iter()
                                            .find(|s| &s.id == sid)
                                        {
                                            let c = parse_hex_color(&subj.color, p.primary);
                                            ui.add(Badge::new(&subj.name).color(c));
                                        }
                                    }
                                    if let Some(ref deck) = card.deck {
                                        if !deck.trim().is_empty() {
                                            ui.add(Badge::new(deck).tone(BadgeTone::Info));
                                        }
                                    }
                                    ui.muted_label(format!(
                                        "Chu kỳ: {}d • EF: {:.2}",
                                        card.interval, card.ease_factor
                                    ));
                                });
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icons::icon_button(ui, icons::TRASH, "Xóa thẻ").clicked() {
                                        action = Some(ManageAction::Delete(card.id.clone()));
                                    }
                                    if icons::icon_button(ui, icons::EDIT, "Sửa thẻ").clicked() {
                                        action = Some(ManageAction::Edit(card.id.clone()));
                                    }
                                    if !due
                                        && icons::icon_button(
                                            ui,
                                            icons::REFRESH,
                                            "Đặt cần ôn ngay hôm nay",
                                        )
                                        .clicked()
                                    {
                                        action =
                                            Some(ManageAction::ResetDueNow(card.id.clone()));
                                    }
                                },
                            );
                        });
                    });
            }
        });

    if let Some(act) = action {
        match act {
            ManageAction::Edit(id) => open_edit_card_modal(state, &id),
            ManageAction::ResetDueNow(id) => {
                if let Some(c) = state.workspace.flashcards.iter_mut().find(|c| c.id == id) {
                    c.next_review_date = now;
                }
                state.workspace.revisions.flashcards =
                    state.workspace.revisions.flashcards.wrapping_add(1);
                let _ = state.workspace.save_flashcards();
                state.toasts.info("Đã đặt thẻ về trạng thái cần ôn ngay");
            }
            ManageAction::Delete(id) => {
                state.workspace.flashcards.retain(|c| c.id != id);
                state.workspace.revisions.flashcards =
                    state.workspace.revisions.flashcards.wrapping_add(1);
                let _ = state.workspace.save_flashcards();
                state.toasts.info("Đã xóa thẻ Flashcard");
            }
        }
    }
}

fn open_create_card_modal(state: &mut AppState) {
    let fc = &mut state.study.flashcards;
    fc.editing_card_id = None;
    fc.form_front.clear();
    fc.form_back.clear();
    fc.form_subject_id = fc
        .filter_subject_id
        .clone()
        .or_else(|| state.selected_subject_id.clone());
    fc.form_deck = fc.filter_deck.clone().unwrap_or_default();
    fc.form_source.clear();
    fc.modal_open = true;
}

fn open_edit_card_modal(state: &mut AppState, card_id: &str) {
    let Some(card) = state
        .workspace
        .flashcards
        .iter()
        .find(|c| c.id == card_id)
        .cloned()
    else {
        return;
    };
    let fc = &mut state.study.flashcards;
    fc.editing_card_id = Some(card.id);
    fc.form_front = card.content;
    fc.form_back = card.back.unwrap_or_default();
    fc.form_subject_id = card.subject_id;
    fc.form_deck = card.deck.unwrap_or_default();
    fc.form_source = card.source_url.unwrap_or_default();
    fc.modal_open = true;
}

fn render_card_crud_modal(ctx: &egui::Context, state: &mut AppState, p: &Palette) {
    if !state.study.flashcards.modal_open {
        return;
    }

    let is_edit = state.study.flashcards.editing_card_id.is_some();
    let heading = if is_edit {
        "Chỉnh sửa thẻ Flashcard"
    } else {
        "Tạo thẻ Flashcard mới"
    };

    let mut open = state.study.flashcards.modal_open;
    let mut save_clicked = false;

    Modal::new("flashcard_crud_modal", &mut open)
        .heading(heading)
        .subtitle("Hỗ trợ cú pháp Markdown & khối mã lệnh ở cả 2 mặt thẻ")
        .max_width(520.0)
        .footer(|ui| {
            let btn = egui::Button::new(
                RichText::new(format!("{} Lưu thẻ", icons::SAVE))
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary);
            if ui.add(btn).clicked() {
                save_clicked = true;
            }
        })
        .show(ctx, |ui| {
            ui.strong_label("Mặt trước (Câu hỏi / Khái niệm) *");
            ui.add(
                TextEdit::multiline(&mut state.study.flashcards.form_front)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("VD: Định lý CAP trong hệ thống phân tán phát biểu gì?"),
            );

            ui.space_sm();
            ui.strong_label("Mặt sau (Đáp án / Công thức / Ví dụ)");
            ui.add(
                TextEdit::multiline(&mut state.study.flashcards.form_back)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Nhập câu trả lời chi tiết..."),
            );

            ui.space_sm();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(220.0);
                    ui.muted_label("Môn học");
                    let subj_label = state
                        .study
                        .flashcards
                        .form_subject_id
                        .as_deref()
                        .and_then(|sid| state.workspace.subjects.iter().find(|s| s.id == sid))
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "Không chọn".to_string());

                    egui::ComboBox::from_id_salt("fc_crud_subject")
                        .selected_text(subj_label)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    state.study.flashcards.form_subject_id.is_none(),
                                    "Không chọn",
                                )
                                .clicked()
                            {
                                state.study.flashcards.form_subject_id = None;
                            }
                            for subj in &state.workspace.subjects {
                                let sel = state.study.flashcards.form_subject_id.as_deref()
                                    == Some(subj.id.as_str());
                                if ui.selectable_label(sel, &subj.name).clicked() {
                                    state.study.flashcards.form_subject_id =
                                        Some(subj.id.clone());
                                }
                            }
                        });
                });

                ui.vertical(|ui| {
                    ui.muted_label("Bộ thẻ (Deck)");
                    ui.add(
                        TextEdit::singleline(&mut state.study.flashcards.form_deck)
                            .hint_text("VD: Chương 1, Ôn thi GK...")
                            .desired_width(f32::INFINITY),
                    );
                });
            });

            ui.space_xs();
            ui.muted_label("Nguồn trích dẫn (Tùy chọn)");
            ui.add(
                TextEdit::singleline(&mut state.study.flashcards.form_source)
                    .hint_text("VD: Slide bài 3 trang 14")
                    .desired_width(f32::INFINITY),
            );
        });

    state.study.flashcards.modal_open = open;

    if save_clicked {
        let front = state.study.flashcards.form_front.trim().to_string();
        if front.is_empty() {
            state
                .toasts
                .warning("Nội dung mặt trước không được để trống");
            state.study.flashcards.modal_open = true;
            return;
        }
        let opt_trim = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        };
        let back = opt_trim(&state.study.flashcards.form_back);
        let deck = opt_trim(&state.study.flashcards.form_deck);
        let source = opt_trim(&state.study.flashcards.form_source);
        let subject_id = state.study.flashcards.form_subject_id.clone();

        if let Some(edit_id) = state.study.flashcards.editing_card_id.clone() {
            if let Some(card) = state
                .workspace
                .flashcards
                .iter_mut()
                .find(|c| c.id == edit_id)
            {
                card.content = front;
                card.back = back;
                card.subject_id = subject_id;
                card.deck = deck;
                card.source_url = source;
            }
        } else {
            let mut card = Flashcard::new(front, back, source);
            card.subject_id = subject_id;
            card.deck = deck;
            state.workspace.flashcards.push(card);
        }

        state.workspace.revisions.flashcards =
            state.workspace.revisions.flashcards.wrapping_add(1);
        match state.workspace.save_flashcards() {
            Ok(()) => {
                state.study.flashcards.modal_open = false;
                state.toasts.success("Đã lưu thẻ Flashcard");
            }
            Err(err) => {
                state
                    .toasts
                    .error("Lỗi lưu flashcards.json", Some(err.to_string()));
            }
        }
    }
}

fn single_line_excerpt(s: &str, max_chars: usize) -> String {
    let first_line = s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut out = String::new();
    for (idx, ch) in first_line.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "(Trống)".to_string()
    } else {
        out
    }
}
