use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{
    AnalogVideoModel, DefectPolarity, LightLeakMotionMode, TapePreset, TapeSpeed, TubeKind,
    VhsPhysPreset, VhsPhysStandard, fresh_random_seed, tr,
};

use crate::components::{pill_button, pill_button_enabled, section_card, studio_slider_f32};
use crate::panels::PanelAction;
use crate::state::{MediaMode, StudioAppState, VIDEO_CODEC_CHOICES};
use crate::theme::StudioThemeConfig;

const DAMAGE_POLARITIES: &[(DefectPolarity, &str)] = &[
    (DefectPolarity::Auto, "defects.pol_auto"),
    (DefectPolarity::Bright, "defects.pol_bright"),
    (DefectPolarity::Dark, "defects.pol_dark"),
    (DefectPolarity::Mixed, "defects.pol_mixed"),
];

const DYNAMIC_LEAK_MODES: &[(LightLeakMotionMode, &str)] = &[
    (LightLeakMotionMode::DoorSealDrift, "defects.leak_motion_drift"),
    (LightLeakMotionMode::ReelPulse, "defects.leak_motion_pulse"),
    (LightLeakMotionMode::FilmBurnFlash, "defects.leak_motion_burn"),
    (LightLeakMotionMode::LightPiping, "defects.leak_motion_piping"),
];

const VHS_PHYS_TUBES: &[TubeKind] = &[
    TubeKind::Off,
    TubeKind::Plumbicon,
    TubeKind::PlumbiconBias,
    TubeKind::PlumbiconAct,
    TubeKind::PlumbiconDbc,
    TubeKind::Vidicon,
    TubeKind::Newvicon,
    TubeKind::Saticon,
    TubeKind::Chalnicon,
];

fn vhs_tube_label(tube: TubeKind) -> &'static str {
    match tube {
        TubeKind::Off => "Off",
        TubeKind::Plumbicon => "Plumbicon",
        TubeKind::PlumbiconBias => "Plumbicon (light bias)",
        TubeKind::PlumbiconAct => "Plumbicon ACT",
        TubeKind::PlumbiconDbc => "Plumbicon DBC",
        TubeKind::Vidicon => "Vidicon",
        TubeKind::Newvicon => "Newvicon",
        TubeKind::Saticon => "Saticon",
        TubeKind::Chalnicon => "Chalnicon",
    }
}

fn slider_u32(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    default_val: u32,
    unit: &str,
    tooltip: &str,
) -> bool {
    let mut v = *value as f32;
    let changed = studio_slider_f32(
        ui,
        theme,
        label,
        &mut v,
        *range.start() as f32..=*range.end() as f32,
        default_val as f32,
        0,
        unit,
        tooltip,
    );
    if changed {
        *value = (v.round() as i64).clamp(*range.start() as i64, *range.end() as i64) as u32;
    }
    changed
}

fn slider_u64(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    default_val: u64,
    unit: &str,
    tooltip: &str,
) -> bool {
    let mut v = *value as f32;
    let changed = studio_slider_f32(
        ui,
        theme,
        label,
        &mut v,
        *range.start() as f32..=*range.end() as f32,
        default_val as f32,
        0,
        unit,
        tooltip,
    );
    if changed {
        *value = (v.round() as i64).clamp(*range.start() as i64, *range.end() as i64) as u64;
    }
    changed
}

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut recipe_changed = false;
    let mut video_changed = false;
    let active_film_is_bw = (state.recipe.film_active
        && state
            .active_film_summary()
            .is_some_and(|f| f.is_bw))
        || state.recipe.reference_grade.is_monochrome();

    // 1. Unified Analog Video (VHS-Phys / ntsc-rs + CRT) — ALWAYS available for BOTH Photos & Videos!
    section_card(
        ui,
        &theme,
        tr(lang, "video.card_analog_title"),
        Some(tr(lang, "video.card_analog_sub")),
        |ui| {
            let analog = &mut state.recipe.analog_video;
            recipe_changed |= ui
                .checkbox(&mut analog.enabled, tr(lang, "video.analog_enable"))
                .changed();
            if analog.enabled {
                let w = (ui.available_width() - 4.0).max(100.0);
                ui.label(
                    RichText::new(tr(lang, "video.analog_model"))
                        .small()
                        .color(theme.c_muted()),
                );
                let selected_model = match analog.model {
                    AnalogVideoModel::VhsPhys => tr(lang, "video.analog_model_vhs_phys"),
                    AnalogVideoModel::NtscRs => tr(lang, "video.analog_model_ntsc_rs"),
                };
                ComboBox::from_id_salt("video_analog_model")
                    .selected_text(selected_model)
                    .truncate()
                    .width(w)
                    .show_ui(ui, |ui| {
                        for (val, key) in [
                            (AnalogVideoModel::VhsPhys, "video.analog_model_vhs_phys"),
                            (AnalogVideoModel::NtscRs, "video.analog_model_ntsc_rs"),
                        ] {
                            if ui
                                .selectable_value(&mut analog.model, val, tr(lang, key))
                                .changed()
                            {
                                recipe_changed = true;
                            }
                        }
                    });
                match analog.model {
                    AnalogVideoModel::VhsPhys => {
                        let vp = &mut analog.vhs_phys;
                        ui.label(
                            RichText::new(tr(lang, "video.vhs_phys_preset"))
                                .small()
                                .color(theme.c_muted()),
                        );
                        ComboBox::from_id_salt("video_vhs_preset")
                            .selected_text(vp.preset.label())
                            .truncate()
                            .width(w)
                            .show_ui(ui, |ui| {
                                for preset in VhsPhysPreset::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut vp.preset,
                                            *preset,
                                            preset.label(),
                                        )
                                        .changed()
                                    {
                                        recipe_changed = true;
                                    }
                                }
                            });
                        ui.label(
                            RichText::new(tr(lang, "video.vhs_phys_standard"))
                                .small()
                                .color(theme.c_muted()),
                        );
                        ComboBox::from_id_salt("video_vhs_standard")
                            .selected_text(vp.standard.label())
                            .truncate()
                            .width(w)
                            .show_ui(ui, |ui| {
                                for standard in VhsPhysStandard::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut vp.standard,
                                            *standard,
                                            standard.label(),
                                        )
                                        .changed()
                                    {
                                        recipe_changed = true;
                                    }
                                }
                            });
                        ui.label(
                            RichText::new(tr(lang, "video.vhs_phys_camera_tube"))
                                .small()
                                .color(theme.c_muted()),
                        );
                        ComboBox::from_id_salt("video_vhs_camera_tube")
                            .selected_text(vhs_tube_label(vp.camera_tube))
                            .truncate()
                            .width(w)
                            .show_ui(ui, |ui| {
                                for tube in VHS_PHYS_TUBES {
                                    if ui
                                        .selectable_value(
                                            &mut vp.camera_tube,
                                            *tube,
                                            vhs_tube_label(*tube),
                                        )
                                        .changed()
                                    {
                                        recipe_changed = true;
                                    }
                                }
                            });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            ui.label(
                                RichText::new(tr(lang, "video.vhs_phys_seed"))
                                    .small()
                                    .color(theme.c_muted()),
                            );
                            if ui
                                .add(
                                    egui::DragValue::new(&mut vp.seed)
                                        .speed(1.0)
                                        .range(0..=u64::MAX),
                                )
                                .changed()
                            {
                                recipe_changed = true;
                            }
                            if pill_button(ui, &theme, tr(lang, "defects.reroll"), false).clicked()
                            {
                                vp.seed = fresh_random_seed() & 0xFFFF_FFFF;
                                recipe_changed = true;
                            }
                        });
                        ui.label(
                            RichText::new(tr(lang, "video.vhs_phys_extra_toml"))
                                .small()
                                .color(theme.c_muted()),
                        );
                        let tom_w = (ui.available_width() - 4.0).max(100.0);
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut vp.extra_toml)
                                    .desired_rows(2)
                                    .desired_width(tom_w)
                                    .code_editor()
                                    .hint_text("[tape]\npasses = 2"),
                            )
                            .changed()
                        {
                            recipe_changed = true;
                        }
                        ui.label(
                            RichText::new(tr(lang, "video.vhs_phys_hint"))
                                .small()
                                .color(theme.c_muted()),
                        );
                    }
                    AnalogVideoModel::NtscRs => {
                        recipe_changed |= ui
                            .checkbox(&mut analog.tape.enabled, tr(lang, "video.tape_enable"))
                            .changed();
                        if analog.tape.enabled {
                            ui.label(
                                RichText::new(tr(lang, "video.tape_preset"))
                                    .small()
                                    .color(theme.c_muted()),
                            );
                            let selected_preset = match analog.tape.preset {
                                TapePreset::Clean => tr(lang, "video.tape_preset_clean"),
                                TapePreset::VhsGood => tr(lang, "video.tape_preset_good"),
                                TapePreset::VhsWorn => tr(lang, "video.tape_preset_worn"),
                                TapePreset::VhsDamaged => tr(lang, "video.tape_preset_damaged"),
                            };
                            ComboBox::from_id_salt("video_tape_preset")
                                .selected_text(selected_preset)
                                .truncate()
                                .width(w)
                                .show_ui(ui, |ui| {
                                    for (val, key) in [
                                        (TapePreset::Clean, "video.tape_preset_clean"),
                                        (TapePreset::VhsGood, "video.tape_preset_good"),
                                        (TapePreset::VhsWorn, "video.tape_preset_worn"),
                                        (TapePreset::VhsDamaged, "video.tape_preset_damaged"),
                                    ] {
                                        if ui
                                            .selectable_value(
                                                &mut analog.tape.preset,
                                                val,
                                                tr(lang, key),
                                            )
                                            .changed()
                                        {
                                            recipe_changed = true;
                                        }
                                    }
                                });

                            ui.label(
                                RichText::new(tr(lang, "video.tape_speed"))
                                    .small()
                                    .color(theme.c_muted()),
                            );
                            let selected_speed = match analog.tape.tape_speed {
                                TapeSpeed::Sp => "SP",
                                TapeSpeed::Lp => "LP",
                                TapeSpeed::Ep => "EP",
                            };
                            ComboBox::from_id_salt("video_tape_speed")
                                .selected_text(selected_speed)
                                .truncate()
                                .width(w)
                                .show_ui(ui, |ui| {
                                    for (val, label) in [
                                        (TapeSpeed::Sp, "SP (Standard Play)"),
                                        (TapeSpeed::Lp, "LP (Long Play)"),
                                        (TapeSpeed::Ep, "EP (Extended Play)"),
                                    ] {
                                        if ui
                                            .selectable_value(
                                                &mut analog.tape.tape_speed,
                                                val,
                                                label,
                                            )
                                            .changed()
                                        {
                                            recipe_changed = true;
                                        }
                                    }
                                });
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.wear"),
                                &mut analog.tape.wear,
                                0.0..=3.0,
                                1.0,
                                2,
                                "×",
                                tr(lang, "video.wear_tip"),
                            );
                        }
                        ui.separator();
                        recipe_changed |= ui
                            .checkbox(&mut analog.crt.enabled, tr(lang, "video.crt_enable"))
                            .changed();
                        if analog.crt.enabled {
                            let crt = &mut analog.crt;
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_curvature"),
                                &mut crt.curvature,
                                0.0..=1.0,
                                0.08,
                                2,
                                "",
                                tr(lang, "video.crt_curvature_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_scanlines"),
                                &mut crt.scanline_strength,
                                0.0..=1.0,
                                0.15,
                                2,
                                "",
                                tr(lang, "video.crt_scanlines_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_scanline_count"),
                                &mut crt.scanline_count,
                                60.0..=1080.0,
                                240.0,
                                0,
                                "",
                                tr(lang, "video.crt_scanline_count_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_grille"),
                                &mut crt.aperture_grille,
                                0.0..=1.0,
                                0.0,
                                2,
                                "",
                                tr(lang, "video.crt_grille_tip"),
                            );
                            if crt.aperture_grille > 0.001 {
                                recipe_changed |= studio_slider_f32(
                                    ui,
                                    &theme,
                                    tr(lang, "video.crt_triads"),
                                    &mut crt.triad_columns,
                                    60.0..=1280.0,
                                    240.0,
                                    0,
                                    "",
                                    tr(lang, "video.crt_triads_tip"),
                                );
                            }
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_bloom"),
                                &mut crt.bloom,
                                0.0..=1.0,
                                0.15,
                                2,
                                "",
                                tr(lang, "video.crt_bloom_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_bloom_radius"),
                                &mut crt.bloom_radius,
                                0.002..=0.06,
                                0.012,
                                3,
                                "",
                                tr(lang, "video.crt_bloom_radius_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_vignette"),
                                &mut crt.vignette,
                                0.0..=1.0,
                                0.12,
                                2,
                                "",
                                tr(lang, "video.crt_vignette_tip"),
                            );
                            recipe_changed |= studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "video.crt_persistence"),
                                &mut crt.phosphor_persistence,
                                0.0..=0.9,
                                0.0,
                                2,
                                "",
                                tr(lang, "video.crt_persistence_tip"),
                            );
                        }
                    }
                }
            }
        },
    );

    // 2. Clip & Media Switcher
    section_card(
        ui,
        &theme,
        tr(lang, "video.card_clip_title"),
        Some(tr(lang, "video.card_clip_sub")),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                if pill_button(ui, &theme, tr(lang, "video.open_btn"), false).clicked() {
                    action = PanelAction::OpenVideoDialog;
                }
                if state.current_image_path.is_some() && state.video.path.is_some() {
                    if pill_button(
                        ui,
                        &theme,
                        tr(lang, "video.mode_photo"),
                        state.media_mode == MediaMode::Photo,
                    )
                    .clicked()
                    {
                        action = PanelAction::SwitchToPhotoMode;
                    }
                    if pill_button(
                        ui,
                        &theme,
                        tr(lang, "video.mode_video"),
                        state.media_mode == MediaMode::Video,
                    )
                    .clicked()
                    {
                        action = PanelAction::SwitchToVideoMode;
                    }
                }
            });
            if state.video.loading {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr(lang, "video.loading"))
                        .small()
                        .color(theme.c_muted()),
                );
            } else if let (Some(path), Some(info)) = (&state.video.path, &state.video.info) {
                let fname = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(&fname).strong().color(theme.c_text()))
                        .truncate(),
                )
                .on_hover_text(path.display().to_string());
                ui.label(
                    RichText::new(format!(
                        "{}×{} px · {:.3} fps · {}",
                        info.width,
                        info.height,
                        info.fps.as_f64(),
                        match state.video.total_frames() {
                            Some(n) => tr(lang, "video.info_frames").replace("{frames}", &n.to_string()),
                            None => tr(lang, "video.trim_unknown").to_string(),
                        }
                    ))
                    .small()
                    .color(theme.c_muted()),
                );
                let audio_txt = if info.has_audio {
                    let codec = info.audio_codec.clone().unwrap_or_else(|| "Audio".to_string());
                    tr(lang, "video.info_audio").replace("{codec}", &codec)
                } else {
                    tr(lang, "video.info_no_audio").to_string()
                };
                ui.label(RichText::new(audio_txt).small().color(theme.c_muted()));
                if info.is_hdr() {
                    ui.label(
                        RichText::new(tr(lang, "video.info_hdr_warning"))
                            .small()
                            .color(theme.c_accent()),
                    );
                }
            } else {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr(lang, "video.no_clip"))
                        .small()
                        .color(theme.c_muted()),
                );
            }
            if let Some(err) = &state.video.error {
                ui.label(RichText::new(err).small().color(theme.c_accent()));
            }
        },
    );

    if state.video.path.is_some()
        && state.video.info.is_some()
        && state.media_mode == MediaMode::Video
    {
        let total = state.video.total_frames();
        let last_frame = state.video.last_source_frame().unwrap_or(0);
        if total.is_some() && state.video.frame > last_frame {
            state.video.frame = last_frame;
            state.video.preview_dirty = true;
        }

        section_card(
            ui,
            &theme,
            tr(lang, "video.card_timeline_title"),
            Some(tr(lang, "video.card_timeline_sub")),
            |ui| {
                let frame_changed = if total.is_some() {
                    slider_u64(
                        ui,
                        &theme,
                        tr(lang, "video.frame"),
                        &mut state.video.frame,
                        0..=last_frame,
                        0,
                        "",
                        tr(lang, "video.frame_tip"),
                    )
                } else {
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "video.frame"))
                                .small()
                                .color(theme.c_muted()),
                        );
                        changed = ui
                            .add(
                                egui::DragValue::new(&mut state.video.frame)
                                    .speed(1.0)
                                    .range(0..=u64::MAX),
                            )
                            .on_hover_text(tr(lang, "video.frame_tip"))
                            .changed();
                    });
                    changed
                };
                if frame_changed {
                    video_changed = true;
                }
                let frame_txt = match total {
                    Some(total) => tr(lang, "video.frame_label")
                        .replace("{frame}", &(state.video.frame + 1).to_string())
                        .replace("{total}", &total.to_string()),
                    None => format!("Frame {}", state.video.frame + 1),
                };
                ui.label(
                    RichText::new(frame_txt)
                        .small()
                        .monospace()
                        .color(theme.c_muted()),
                );

                ui.add_space(3.0);
                let mut nav = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    let can_prev = state.video.frame > 0;
                    let can_next = total.map_or(true, |_| state.video.frame < last_frame);
                    if pill_button_enabled(ui, &theme, "◀", false, can_prev).clicked() {
                        state.video.frame = state.video.frame.saturating_sub(1);
                        nav = true;
                    }
                    if pill_button_enabled(ui, &theme, "▶", false, can_next).clicked() {
                        state.video.frame = if total.is_some() {
                            (state.video.frame + 1).min(last_frame)
                        } else {
                            state.video.frame + 1
                        };
                        nav = true;
                    }
                    if pill_button(ui, &theme, tr(lang, "video.set_in"), false).clicked() {
                        state.video.trim_in = state.video.frame;
                        if let Some(out) = state.video.trim_out {
                            if out <= state.video.trim_in {
                                state.video.trim_out =
                                    total.map(|n| (state.video.frame + 1).min(n));
                            }
                        }
                        video_changed = true;
                    }
                    if pill_button(ui, &theme, tr(lang, "video.set_out"), false).clicked() {
                        let end = state.video.frame.saturating_add(1);
                        let end = total.map(|n| end.min(n)).unwrap_or(end);
                        state.video.trim_out = Some(end.max(state.video.trim_in + 1));
                        video_changed = true;
                    }
                });
                if nav {
                    video_changed = true;
                }

                // Trim bounds
                if let Some(total) = total {
                    let last = total.saturating_sub(1);
                    let mut tin = state.video.trim_in.min(last);
                    let mut tout = state.video.trim_out.unwrap_or(total);
                    tout = tout.clamp(tin.saturating_add(1).min(total), total);
                    let mut trim_changed = false;
                    if slider_u64(
                        ui,
                        &theme,
                        tr(lang, "video.trim_in"),
                        &mut tin,
                        0..=last,
                        0,
                        " F",
                        tr(lang, "video.trim_in_tip"),
                    ) {
                        trim_changed = true;
                    }
                    if tin >= tout {
                        tout = (tin + 1).min(total);
                    }
                    if slider_u64(
                        ui,
                        &theme,
                        tr(lang, "video.trim_out"),
                        &mut tout,
                        tin.saturating_add(1)..=total,
                        total,
                        " F",
                        tr(lang, "video.trim_out_tip"),
                    ) {
                        trim_changed = true;
                    }
                    if trim_changed {
                        state.video.trim_in = tin;
                        state.video.trim_out = Some(tout.max(tin + 1));
                        video_changed = true;
                    }
                    let count = tout.saturating_sub(tin);
                    let trim_txt = tr(lang, "video.trim_label")
                        .replace("{start}", &(tin + 1).to_string())
                        .replace("{end}", &tout.to_string())
                        .replace("{count}", &count.to_string());
                    ui.label(
                        RichText::new(trim_txt)
                            .small()
                            .monospace()
                            .color(theme.c_muted()),
                    );
                } else {
                    ui.label(
                        RichText::new(tr(lang, "video.trim_unknown"))
                            .small()
                            .color(theme.c_muted()),
                    );
                }

                ui.add_space(3.0);
                let auto_changed = ui
                    .checkbox(&mut state.video.auto_preview, tr(lang, "video.auto_preview"))
                    .changed();
                if auto_changed {
                    if state.video.auto_preview {
                        state.video.preview_dirty = true;
                    }
                    video_changed = true;
                }
                let mut manual_preview = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    if pill_button_enabled(
                        ui,
                        &theme,
                        tr(lang, "video.preview_btn"),
                        false,
                        !state.video.preview_busy,
                    )
                    .clicked()
                    {
                        manual_preview = true;
                    }
                });
                if manual_preview {
                    state.video.preview_dirty = true;
                    state.video.force_preview = true;
                }
                if state.video.preview_busy {
                    ui.label(
                        RichText::new(tr(lang, "video.preview_busy"))
                            .small()
                            .color(theme.c_accent()),
                    );
                } else if let Some(ms) = state.video.last_preview_ms {
                    let backend = state
                        .video
                        .last_preview_backend
                        .clone()
                        .unwrap_or_default();
                    let txt = tr(lang, "video.preview_info")
                        .replace("{ms}", &ms.to_string())
                        .replace("{backend}", &backend);
                    ui.label(RichText::new(txt).small().color(theme.c_muted()));
                }
                if let Some(err) = &state.video.preview_error {
                    ui.label(RichText::new(err).small().color(theme.c_accent()));
                }
                ui.label(
                    RichText::new(tr(lang, "video.preview_max_dim_hint"))
                        .small()
                        .color(theme.c_muted()),
                );
                let mut preview_dim = state.video.preview_max_dim;
                let dim_changed = slider_u32(
                    ui,
                    &theme,
                    tr(lang, "video.preview_max_dim"),
                    &mut preview_dim,
                    160..=2560,
                    960,
                    " px",
                    tr(lang, "video.preview_max_dim_tip"),
                );
                if dim_changed {
                    state.video.preview_max_dim = preview_dim;
                    state.video.preview_dirty = true;
                    video_changed = true;
                }
            },
        );

        section_card(
            ui,
            &theme,
            tr(lang, "video.card_temporal_title"),
            Some(tr(lang, "video.card_temporal_sub")),
            |ui| {
                // Dynamic pre-film Light Leaks quick toggle & mode selector
                {
                    let ll = &mut state.recipe.analog_defects.light_leaks;
                    if ui
                        .checkbox(&mut ll.active, tr(lang, "video.dynamic_leaks"))
                        .on_hover_text(tr(lang, "video.dynamic_leaks_tip"))
                        .changed()
                    {
                        if ll.active && ll.motion_mode == LightLeakMotionMode::Static {
                            ll.motion_mode = LightLeakMotionMode::DoorSealDrift;
                        }
                        if ll.active && ll.preset_id == "off" {
                            ll.preset_id = "custom".to_string();
                        }
                        recipe_changed = true;
                    }
                    if ll.active {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            for &(mode, key) in DYNAMIC_LEAK_MODES {
                                if pill_button(ui, &theme, tr(lang, key), ll.motion_mode == mode)
                                    .clicked()
                                {
                                    ll.motion_mode = mode;
                                    ll.preset_id = "custom".to_string();
                                    recipe_changed = true;
                                }
                            }
                        });
                        if ll.motion_mode != LightLeakMotionMode::Static {
                            if studio_slider_f32(
                                ui,
                                &theme,
                                tr(lang, "defects.leaks_motion_speed"),
                                &mut ll.motion_speed,
                                0.1..=4.0,
                                1.0,
                                2,
                                "×",
                                tr(lang, "defects.leaks_motion_speed_tip"),
                            ) {
                                ll.preset_id = "custom".to_string();
                                recipe_changed = true;
                            }
                        }
                    }
                }

                ui.add_space(4.0);
                let temporal = &mut state.video.temporal;
                // Grain correlation
                let grain_changed = ui
                    .checkbox(&mut temporal.animate_grain, tr(lang, "video.animate_grain"))
                    .changed();
                if grain_changed {
                    video_changed = true;
                }
                if temporal.animate_grain {
                    let hold_changed = slider_u32(
                        ui,
                        &theme,
                        tr(lang, "video.grain_hold"),
                        &mut temporal.grain_hold_frames,
                        1..=16,
                        1,
                        " F",
                        tr(lang, "video.grain_hold_tip"),
                    );
                    if hold_changed {
                        video_changed = true;
                    }
                }

                ui.add_space(4.0);
                let shutter_changed = ui
                    .checkbox(&mut temporal.film_shutter.enabled, tr(lang, "video.shutter"))
                    .changed();
                if shutter_changed {
                    video_changed = true;
                }
                if temporal.film_shutter.enabled {
                    let angle_changed = studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.shutter_angle"),
                        &mut temporal.film_shutter.angle_deg,
                        0.0..=360.0,
                        180.0,
                        0,
                        "°",
                        tr(lang, "video.shutter_angle_tip"),
                    );
                    if angle_changed {
                        video_changed = true;
                    }
                }

                ui.add_space(4.0);
                let breath_changed = ui
                    .checkbox(&mut temporal.film_breath.enabled, tr(lang, "video.breath"))
                    .changed();
                if breath_changed {
                    video_changed = true;
                }
                if temporal.film_breath.enabled {
                    let fb = &mut temporal.film_breath;
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.breath_impact"),
                        &mut fb.impact,
                        0.0..=100.0,
                        100.0,
                        0,
                        " %",
                        tr(lang, "video.breath_impact_tip"),
                    );
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.breath_exposure"),
                        &mut fb.exposure,
                        0.0..=100.0,
                        10.0,
                        0,
                        " %",
                        tr(lang, "video.breath_exposure_tip"),
                    );
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.breath_contrast"),
                        &mut fb.contrast,
                        0.0..=100.0,
                        10.0,
                        0,
                        " %",
                        tr(lang, "video.breath_contrast_tip"),
                    );
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.breath_color"),
                        &mut fb.color,
                        0.0..=100.0,
                        10.0,
                        0,
                        " %",
                        tr(lang, "video.breath_color_tip"),
                    );
                }

                ui.add_space(4.0);
                let weave_changed = ui
                    .checkbox(&mut temporal.gate_weave.enabled, tr(lang, "video.weave"))
                    .changed();
                if weave_changed {
                    video_changed = true;
                }
                if temporal.gate_weave.enabled {
                    let gw = &mut temporal.gate_weave;
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.weave_impact"),
                        &mut gw.impact,
                        0.0..=100.0,
                        100.0,
                        0,
                        " %",
                        tr(lang, "video.weave_impact_tip"),
                    );
                    video_changed |= ui
                        .checkbox(&mut gw.auto_zoom, tr(lang, "video.weave_auto_zoom"))
                        .changed();
                }

                ui.add_space(4.0);
                let damage_changed = ui
                    .checkbox(&mut temporal.film_damage.enabled, tr(lang, "video.damage"))
                    .changed();
                if damage_changed {
                    video_changed = true;
                }
                if temporal.film_damage.enabled {
                    let fd = &mut temporal.film_damage;
                    ui.label(
                        RichText::new(tr(lang, "defects.polarity_label"))
                            .small()
                            .color(theme.c_muted()),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for &(pol, key) in DAMAGE_POLARITIES {
                            if pill_button(ui, &theme, tr(lang, key), fd.polarity == pol).clicked()
                            {
                                fd.polarity = pol;
                                video_changed = true;
                            }
                        }
                    });
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.damage_opacity"),
                        &mut fd.opacity,
                        0.0..=100.0,
                        100.0,
                        0,
                        " %",
                        tr(lang, "video.damage_opacity_tip"),
                    );
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.damage_amount"),
                        &mut fd.total_amount,
                        -50.0..=50.0,
                        0.0,
                        0,
                        " %",
                        tr(lang, "video.damage_amount_tip"),
                    );
                    video_changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "video.damage_chromaticity"),
                        &mut fd.chromaticity,
                        0.0..=100.0,
                        100.0,
                        0,
                        " %",
                        tr(lang, "video.damage_chromaticity_tip"),
                    );
                    if active_film_is_bw {
                        ui.label(
                            RichText::new(tr(lang, "video.damage_bw_note"))
                                .small()
                                .color(theme.c_muted()),
                        );
                    }
                    video_changed |= ui
                        .checkbox(&mut fd.transport.enabled, tr(lang, "video.transport"))
                        .changed();
                    if fd.transport.enabled {
                        video_changed |= slider_u32(
                            ui,
                            &theme,
                            tr(lang, "video.scratch_life"),
                            &mut fd.transport.scratch_lifetime_frames,
                            1..=240,
                            48,
                            " F",
                            tr(lang, "video.scratch_life_tip"),
                        );
                        video_changed |= slider_u32(
                            ui,
                            &theme,
                            tr(lang, "video.dust_life"),
                            &mut fd.transport.dust_lifetime_frames,
                            1..=24,
                            2,
                            " F",
                            tr(lang, "video.dust_life_tip"),
                        );
                    } else {
                        video_changed |= slider_u32(
                            ui,
                            &theme,
                            tr(lang, "video.damage_period"),
                            &mut fd.period,
                            1..=120,
                            1,
                            " F",
                            tr(lang, "video.damage_period_tip"),
                        );
                        video_changed |= slider_u32(
                            ui,
                            &theme,
                            tr(lang, "video.damage_length"),
                            &mut fd.length,
                            1..=600,
                            120,
                            " F",
                            tr(lang, "video.damage_length_tip"),
                        );
                        video_changed |= ui
                            .checkbox(&mut fd.freeze, tr(lang, "video.damage_freeze"))
                            .changed();
                    }
                }
            },
        );

        section_card(
            ui,
            &theme,
            tr(lang, "video.card_export_title"),
            Some(tr(lang, "video.card_export_sub")),
            |ui| {
                ui.label(
                    RichText::new(tr(lang, "video.export_current_settings"))
                        .small()
                        .color(theme.c_muted()),
                );
                ui.label(
                    RichText::new(format!(
                        "{} · CRF {} · {}{}",
                        state.video.codec,
                        state.video.crf,
                        state.video.encoder_preset,
                        if state.video.audio_copy {
                            " · Audio"
                        } else {
                            ""
                        }
                    ))
                    .small()
                    .monospace()
                    .color(theme.c_muted()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    if pill_button_enabled(
                        ui,
                        &theme,
                        tr(lang, "video.export_btn"),
                        false,
                        !state.video.exporting && state.video.info.is_some(),
                    )
                    .clicked()
                    {
                        action = PanelAction::OpenVideoExportDialog;
                    }
                });
            },
        );

    }

    if recipe_changed {
        state.mark_dirty();
    }
    if video_changed && state.media_mode == MediaMode::Video && state.video.auto_preview {
        state.video.preview_dirty = true;
    }

    action
}

/// Renders the encoder controls shared between the Video tab's export dialog
/// and future presets. Returns true if any value changed.
pub fn show_encoder_controls(ui: &mut Ui, state: &mut StudioAppState) -> bool {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;
    let w = (ui.available_width() - 4.0).max(120.0);

    ui.label(
        RichText::new(tr(lang, "video.codec"))
            .small()
            .color(theme.c_muted()),
    );
    let selected_codec = VIDEO_CODEC_CHOICES
        .iter()
        .find(|(id, _)| *id == state.video.codec.as_str())
        .map(|(_, label)| *label)
        .unwrap_or("H.264 · libx264");
    ComboBox::from_id_salt("video_export_codec")
        .selected_text(selected_codec)
        .truncate()
        .width(w)
        .show_ui(ui, |ui| {
            for (id, label) in VIDEO_CODEC_CHOICES {
                if ui
                    .selectable_value(&mut state.video.codec, (*id).to_string(), *label)
                    .changed()
                {
                    changed = true;
                }
            }
        });

    let mut crf = state.video.crf as f32;
    if studio_slider_f32(
        ui,
        &theme,
        tr(lang, "video.crf"),
        &mut crf,
        0.0..=51.0,
        18.0,
        0,
        "",
        tr(lang, "video.crf_tip"),
    ) {
        state.video.crf = crf.round().clamp(0.0, 51.0) as u32;
        changed = true;
    }

    ui.label(
        RichText::new(tr(lang, "video.preset"))
            .small()
            .color(theme.c_muted()),
    );
    ComboBox::from_id_salt("video_export_preset")
        .selected_text(&state.video.encoder_preset)
        .truncate()
        .width(w)
        .show_ui(ui, |ui| {
            for preset in ["ultrafast", "veryfast", "fast", "medium", "slow", "slower"] {
                if ui
                    .selectable_value(
                        &mut state.video.encoder_preset,
                        preset.to_string(),
                        preset,
                    )
                    .changed()
                {
                    changed = true;
                }
            }
        });

    let mut out_dim = state.video.output_max_dim.unwrap_or(0);
    if slider_u32(
        ui,
        &theme,
        tr(lang, "video.output_max_dim_short"),
        &mut out_dim,
        0..=4320,
        0,
        " px",
        tr(lang, "video.output_max_dim_tip"),
    ) {
        state.video.output_max_dim = (out_dim > 0).then_some(out_dim);
        changed = true;
    }

    changed |= ui
        .checkbox(&mut state.video.audio_copy, tr(lang, "video.audio_copy"))
        .changed();
    changed |= ui
        .checkbox(
            &mut state.video.parallel_encode,
            tr(lang, "video.parallel_encode"),
        )
        .changed();
    changed |= ui
        .checkbox(&mut state.video.overwrite, tr(lang, "video.overwrite"))
        .changed();
    changed
}
