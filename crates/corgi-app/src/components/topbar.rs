use corgi_audio::AmbientChannel;
use corgi_core::ThemeMode;
use corgi_ui::{icons, with_alpha, Badge, BadgeTone, Palette, UiMetrics};
use egui::{Area, Color32, Frame, Id, Margin, Order, Pos2, RichText, Rounding, Stroke, Ui, Vec2};

use crate::state::{AppState, AppTab};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let p = Palette::of(ui.ctx());
    let m = UiMetrics::of(ui.ctx());
    let audio_state = state.audio.state();

    let mut ambient_btn_pos: Option<Pos2> = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = m.space_sm;

        // Left: Page title (or Zen Mode indicator)
        if state.zen_mode {
            ui.add(Badge::new("Zen Mode").tone(BadgeTone::Primary));
        }
        ui.label(
            RichText::new(state.active_tab.label())
                .size(m.font_ct)
                .color(p.text_strong)
                .strong(),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            // Quick Add (Cmd+K)
            let quick_btn = egui::Button::new(
                RichText::new(format!("{} Thêm nhanh  {}K", icons::PLUS, icons::KEY_CMD))
                    .size(m.font_sm)
                    .color(p.on_primary)
                    .strong(),
            )
            .fill(p.primary)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(m.radius_sm));
            if ui
                .add(quick_btn)
                .on_hover_text("Thêm nhanh công việc (Cmd+K)")
                .clicked()
            {
                state.quick_add.open = true;
                state.quick_add.focus_requested = true;
            }

            // Theme toggle
            let theme_tip = match state.workspace.settings.theme {
                ThemeMode::Light => "Giao diện: Sáng (nhấn để chuyển Tối)",
                ThemeMode::Dark => "Giao diện: Tối (nhấn để chuyển Tự động 18h-6h)",
                ThemeMode::Auto => "Giao diện: Tự động 18h-6h (nhấn để chuyển Sáng)",
            };
            let theme_label = match state.workspace.settings.theme {
                ThemeMode::Light => "Sáng",
                ThemeMode::Dark => "Tối",
                ThemeMode::Auto => "Tự động",
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(theme_label).size(m.font_sm))
                        .rounding(Rounding::same(m.radius_sm)),
                )
                .on_hover_text(theme_tip)
                .clicked()
            {
                state.cycle_theme_mode();
            }

            // Zen mode toggle
            let zen_icon = if state.zen_mode {
                icons::EYE
            } else {
                icons::EYE_OFF
            };
            let zen_btn = egui::Button::new(
                RichText::new(format!("{zen_icon} Zen"))
                    .size(m.font_sm)
                    .color(if state.zen_mode { p.primary } else { p.text }),
            )
            .fill(if state.zen_mode {
                with_alpha(p.primary, if p.is_dark { 45 } else { 28 })
            } else {
                p.surface_alt
            })
            .rounding(Rounding::same(m.radius_sm));
            if ui
                .add(zen_btn)
                .on_hover_text("Bật/tắt chế độ Zen (ẩn thanh bên)")
                .clicked()
            {
                state.zen_mode = !state.zen_mode;
            }

            ui.separator();

            // Ambient Mixer Popover trigger
            let active_ambient_count = audio_state.ambient.iter().filter(|c| c.enabled).count();
            let ambient_label = if active_ambient_count > 0 {
                format!("Âm nền ({active_ambient_count})")
            } else {
                "Âm nền".to_string()
            };
            let amb_resp = ui
                .add(
                    egui::Button::new(
                        RichText::new(ambient_label)
                            .size(m.font_sm)
                            .color(if active_ambient_count > 0 {
                                p.primary
                            } else {
                                p.text
                            }),
                    )
                    .fill(if state.ambient_popover_open || active_ambient_count > 0 {
                        with_alpha(p.primary, if p.is_dark { 42 } else { 26 })
                    } else {
                        p.surface_alt
                    })
                    .rounding(Rounding::same(m.radius_sm)),
                )
                .on_hover_text("Bộ trộn âm thanh nền (Mưa, Cà phê, Lò sưởi, Rừng)");
            if amb_resp.clicked() {
                state.ambient_popover_open = !state.ambient_popover_open;
            }
            ambient_btn_pos = Some(egui::pos2(
                (amb_resp.rect.right() - 290.0).max(12.0),
                amb_resp.rect.bottom() + 6.0,
            ));

            // Mini Lo-fi player pill
            Frame::none()
                .fill(p.surface_alt)
                .stroke(Stroke::new(1.0_f32, p.border))
                .rounding(Rounding::same(m.radius_sm))
                .inner_margin(Margin::symmetric(8.0, 3.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        if ui
                            .small_button(icons::ARROW_RIGHT_SYM)
                            .on_hover_text("Bài tiếp theo")
                            .clicked()
                        {
                            if let Err(err) = state.audio.next_track() {
                                state.toasts.warning(format!("Lo-fi: {err}"));
                            }
                        }

                        let play_icon = if audio_state.lofi_playing {
                            icons::PAUSE
                        } else {
                            icons::PLAY
                        };
                        if ui
                            .small_button(play_icon)
                            .on_hover_text(if audio_state.lofi_playing {
                                "Tạm dừng nhạc Lo-fi"
                            } else {
                                "Phát nhạc Lo-fi"
                            })
                            .clicked()
                        {
                            if let Err(err) = state.audio.toggle_lofi() {
                                state.toasts.warning(format!(
                                    "Chưa có nhạc Lo-fi ({err}). Hãy chọn thư mục nhạc trong Cài đặt."
                                ));
                            }
                        }

                        if ui
                            .small_button(icons::ARROW_LEFT_SYM)
                            .on_hover_text("Bài trước")
                            .clicked()
                        {
                            if let Err(err) = state.audio.prev_track() {
                                state.toasts.warning(format!("Lo-fi: {err}"));
                            }
                        }

                        let track_display = if audio_state.is_fetching_remote {
                            "Đang tải...".to_string()
                        } else if let Some(ref name) = audio_state.current_track_name {
                            truncate_chars(name, 16)
                        } else {
                            "Lo-fi".to_string()
                        };
                        ui.label(
                            RichText::new(track_display)
                                .size(m.font_xs)
                                .color(if audio_state.lofi_playing {
                                    p.primary
                                } else {
                                    p.text_muted
                                }),
                        );
                    });
                });

            // Mini Pomodoro timer pill
            let pomo_color = if state.pomodoro.running {
                p.primary
            } else {
                p.text_muted
            };
            Frame::none()
                .fill(if state.pomodoro.running {
                    with_alpha(p.primary, if p.is_dark { 36 } else { 22 })
                } else {
                    p.surface_alt
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if state.pomodoro.running {
                        p.primary
                    } else {
                        p.border
                    },
                ))
                .rounding(Rounding::same(m.radius_sm))
                .inner_margin(Margin::symmetric(8.0, 3.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        let toggle_icon = if state.pomodoro.running {
                            icons::PAUSE
                        } else {
                            icons::PLAY
                        };
                        if ui
                            .small_button(toggle_icon)
                            .on_hover_text(if state.pomodoro.running {
                                "Tạm dừng Pomodoro"
                            } else {
                                "Bắt đầu Pomodoro"
                            })
                            .clicked()
                        {
                            if state.pomodoro.running {
                                state.pause_pomodoro();
                            } else {
                                state.start_or_resume_pomodoro();
                            }
                        }

                        let time_resp = ui.add(
                            egui::Label::new(
                                RichText::new(state.pomodoro.formatted_remaining())
                                    .monospace()
                                    .size(m.font_sm)
                                    .color(pomo_color)
                                    .strong(),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if time_resp
                            .on_hover_text("Mở trang Pomodoro")
                            .clicked()
                        {
                            state.active_tab = AppTab::Pomodoro;
                        }
                    });
                });
        });
    });

    if state.ambient_popover_open {
        if let Some(pos) = ambient_btn_pos {
            show_ambient_popover(ui.ctx(), state, pos);
        }
    }
}

fn show_ambient_popover(ctx: &egui::Context, state: &mut AppState, pos: Pos2) {
    let p = Palette::of(ctx);
    let m = UiMetrics::of(ctx);
    let audio_state = state.audio.state();

    let mut close_requested = false;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close_requested = true;
    }

    let area_resp = Area::new(Id::new("corgi_ambient_mixer_popover"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            Frame::none()
                .fill(p.elevated)
                .stroke(Stroke::new(1.0_f32, p.border_strong))
                .rounding(Rounding::same(m.radius_lg))
                .inner_margin(Margin::same(14.0))
                .shadow(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 18.0,
                    spread: 0.0,
                    color: with_alpha(Color32::BLACK, if p.is_dark { 110 } else { 32 }),
                })
                .show(ui, |ui| {
                    ui.set_width(276.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Bộ trộn âm thanh nền")
                                .size(m.font_md)
                                .color(p.text_strong)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(icons::CLOSE).clicked() {
                                close_requested = true;
                            }
                            if ui
                                .small_button("Tắt hết")
                                .on_hover_text("Tắt toàn bộ 4 kênh âm nền")
                                .clicked()
                            {
                                state.audio.stop_all_ambient();
                                for key in ["rain", "cafe", "fireplace", "forest"] {
                                    if let Some(preset) =
                                        state.workspace.settings.audio_presets.ambient.get_mut(key)
                                    {
                                        preset.enabled = false;
                                    }
                                }
                                let _ = state.workspace.save_settings();
                            }
                        });
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Lo-fi master volume slider
                    let mut lofi_vol = audio_state.lofi_volume;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Âm lượng Lo-fi")
                                .size(m.font_sm)
                                .color(p.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}%", (lofi_vol * 100.0).round() as u32))
                                    .size(m.font_xs)
                                    .color(p.text_muted),
                            );
                        });
                    });
                    if ui
                        .add(egui::Slider::new(&mut lofi_vol, 0.0..=1.0).show_value(false))
                        .changed()
                    {
                        state.audio.set_lofi_volume(lofi_vol);
                        state.workspace.settings.audio_presets.lofi_volume = lofi_vol;
                        let _ = state.workspace.save_settings();
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    let channels = [
                        (AmbientChannel::Rain, "rain", "Mưa rơi"),
                        (AmbientChannel::Cafe, "cafe", "Quán cà phê"),
                        (AmbientChannel::Fireplace, "fireplace", "Lò sưởi"),
                        (AmbientChannel::Forest, "forest", "Rừng cây"),
                    ];

                    for (ch, key, vn_label) in channels {
                        let ch_state = &audio_state.ambient[ch.index()];
                        let mut enabled = ch_state.enabled;
                        let mut vol = ch_state.volume;

                        ui.horizontal(|ui| {
                            let cb_changed = ui.checkbox(&mut enabled, vn_label).changed();
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{}%", (vol * 100.0).round() as u32))
                                            .size(m.font_xs)
                                            .color(p.text_muted),
                                    );
                                },
                            );
                            let slider_changed = ui
                                .add_enabled(
                                    enabled,
                                    egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false),
                                )
                                .changed();

                            if cb_changed || slider_changed {
                                let _ = state.audio.set_ambient(ch, enabled, vol);
                                let entry = state
                                    .workspace
                                    .settings
                                    .audio_presets
                                    .ambient
                                    .entry(key.to_string())
                                    .or_default();
                                entry.enabled = enabled;
                                entry.volume = vol;
                                let _ = state.workspace.save_settings();
                            }
                        });
                    }
                });
        });

    // Close popover if user clicks outside it
    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(pointer_pos) = ctx.input(|i| i.pointer.interact_pos()) {
            if !area_resp.response.rect.contains(pointer_pos) {
                // Avoid closing on the same frame the toggle button was clicked (top bar area)
                if pointer_pos.y > pos.y {
                    close_requested = true;
                }
            }
        }
    }

    if close_requested {
        state.ambient_popover_open = false;
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}
