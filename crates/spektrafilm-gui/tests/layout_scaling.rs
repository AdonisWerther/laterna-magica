use egui::{CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Vec2};
use spektrafilm_gui::catalog_view::show_catalog_view;
use spektrafilm_gui::filmstrip::{FILMSTRIP_HEIGHT, show_filmstrip};
use spektrafilm_gui::glass::GlassBackdrop;
use spektrafilm_gui::panels::show_right_panel;
use spektrafilm_gui::state::{AccordionModule, MediaMode, StudioAppState};
use spektrafilm_gui::theme;
use spektrafilm_studio::{AppLanguage, DepthSource, ProfileSummary, UserStore, WorkflowMode};

fn sample_profiles() -> (Vec<ProfileSummary>, Vec<ProfileSummary>) {
    let films = vec![
        ProfileSummary {
            id: "kodak_portra_400".to_string(),
            display_name: "Kodak Portra 400 (Color Negative)".to_string(),
            film_type: "negative".to_string(),
            channel_model: "rgb".to_string(),
            usage: "still".to_string(),
            support: "film".to_string(),
            stage: "camera".to_string(),
            target_print: Some("kodak_endura_premier".to_string()),
            development_times: vec![195.0],
            is_positive: false,
            is_bw: false,
            is_paper_or_print: false,
            is_user_override: false,
            is_approximate: false,
            antihalation: "standard".to_string(),
        },
        ProfileSummary {
            id: "cinestill_800t_approx".to_string(),
            display_name: "CineStill 800T [APPROX]".to_string(),
            film_type: "negative".to_string(),
            channel_model: "rgb".to_string(),
            usage: "cinema".to_string(),
            support: "film".to_string(),
            stage: "camera".to_string(),
            target_print: Some("kodak_endura_premier".to_string()),
            development_times: vec![195.0],
            is_positive: false,
            is_bw: false,
            is_paper_or_print: false,
            is_user_override: false,
            is_approximate: true,
            antihalation: "removed".to_string(),
        },
    ];
    let prints = vec![ProfileSummary {
        id: "kodak_endura_premier".to_string(),
        display_name: "Kodak Endura Premier".to_string(),
        film_type: "print".to_string(),
        channel_model: "rgb".to_string(),
        usage: "print".to_string(),
        support: "paper".to_string(),
        stage: "print".to_string(),
        target_print: None,
        development_times: vec![45.0],
        is_positive: false,
        is_bw: false,
        is_paper_or_print: true,
        is_user_override: false,
        is_approximate: false,
        antihalation: "none".to_string(),
    }];
    (films, prints)
}

fn make_all_active_test_state() -> StudioAppState {
    let tmp = std::env::temp_dir().join(format!("laterna_layout_test_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let (films, prints) = sample_profiles();
    let mut state = StudioAppState::new(store, Vec::new(), Vec::new());
    state.set_catalogs(films, prints);
    // Enable EVERY collapsible feature so all sliders, ComboBoxes, depth-map buttons,
    // paper-frame controls, and LUT controls are rendered and overflow-checked in all 5 languages.
    state.recipe.mode = WorkflowMode::SpektrafilmPlusLut;
    state.recipe.film_active = true;
    state.recipe.film_profile = "kodak_portra_400".to_string();
    state.recipe.print_profile = Some("kodak_endura_premier".to_string());
    state.recipe.scan_film = false;
    state.recipe.rotation = spektrafilm_studio::Rotation90::Deg90;
    state.recipe.paper_frame.active = true;
    state.recipe.paper_frame.aspect_ratio = spektrafilm_studio::FrameAspectRatio::Ratio4x5;
    state.recipe.vintage_bokeh.active = true;
    state.recipe.vintage_bokeh.depth_source = DepthSource::ExternalMap;
    state.depth_map_name = Some("portrait_depth_map_01.png".to_string());
    state.recipe.chromatic_aberration.active = true;
    state.recipe.analog_defects.light_leaks.active = true;
    state.recipe.analog_defects.light_leaks.motion_mode =
        spektrafilm_studio::LightLeakMotionMode::FilmBurnFlash;
    state.recipe.analog_defects.scratches.active = true;
    state.recipe.analog_video.enabled = true;
    state.recipe.analog_video.model = spektrafilm_studio::AnalogVideoModel::VhsPhys;
    state.recipe.analog_video.vhs_phys.preset = spektrafilm_studio::VhsPhysPreset::DirtyHeads;
    state.recipe.analog_video.vhs_phys.standard = spektrafilm_studio::VhsPhysStandard::Pal;
    state.recipe.analog_video.vhs_phys.camera_tube = spektrafilm_studio::TubeKind::Plumbicon;
    state.recipe.analog_video.vhs_phys.extra_toml = "[tape]\npasses = 2".to_string();
    state.recipe.analog_video.tape.enabled = true;
    state.recipe.analog_video.crt.enabled = true;
    state.recipe.analog_video.crt.aperture_grille = 0.4;
    state.recipe.lut.lut_id = Some("lumix_s9_sample".to_string());
    state.recipe.lut.lut_name = Some("Lumix_S9_RealTime_Teal_Amber.cube".to_string());
    state.recipe.reference_grade.active = true;
    state.recipe.reference_grade.strength = 0.55;
    state.recipe.reference_grade.reference_name =
        "vintage_fujicolor_reala_100_1998_scan.jpg".to_string();
    state.recipe.double_exposure.active = true;
    state.recipe.double_exposure.mode = spektrafilm_studio::DoubleExposureMode::NegativeSandwich;
    state.recipe.double_exposure.exp1_filter = spektrafilm_studio::OpticalColorFilter::Red25;
    state.recipe.double_exposure.exp2_filter = spektrafilm_studio::OpticalColorFilter::Cyan;
    state.recipe.double_exposure.splitzer_mode = spektrafilm_studio::SplitzerMode::LeftRight;
    state.second_exposure_path = Some(std::path::PathBuf::from("second_exposure_sample_24mp.jpg"));
    state.second_exposure_dims = Some((6000, 4000));
    state.reference_match_report = Some(spektrafilm_studio::ReferenceMatchReport {
        signature: spektrafilm_studio::ReferenceSignature {
            reference_name: "vintage_fujicolor_reala_100_1998_scan.jpg".to_string(),
            source_width: 1600,
            source_height: 1067,
            color: spektrafilm_studio::ColorSignature {
                is_monochrome: false,
                luma_quantiles: [0.07, 0.14, 0.25, 0.37, 0.50, 0.63, 0.76, 0.87, 0.94],
                shadow_tint: [-0.01, -0.01],
                midtone_tint: [0.01, 0.02],
                highlight_tint: [0.01, 0.02],
                chroma_zones: [0.04, 0.09, 0.05],
                chroma_cov: [[0.003, 0.0], [0.0, 0.003]],
                hue_coverage: [0.2, 0.2, 0.2, 0.15, 0.15, 0.1],
                hue_mean_offset_rad: [0.0; 6],
                hue_median_chroma: [0.08; 6],
                ..Default::default()
            },
            sharpness: spektrafilm_studio::SharpnessSignature {
                median_edge_width_norm: 0.004,
                hf_mf_ratio: 0.08,
                sharpness_score: 0.48,
                bloom_strength: 0.25,
            },
            grain: spektrafilm_studio::GrainSignature {
                grain_rms_luma: 0.028,
                grain_chroma_ratio: 0.65,
                grain_clump_scale: 0.60,
                flat_block_count: 16,
            },
            halation: spektrafilm_studio::HalationSignature {
                red_orange_excess: 0.06,
                halation_detected: true,
                halation_strength: 0.45,
            },
        },
        target_sharpness_score: Some(0.86),
        candidates: (1..=3)
            .map(|rank| spektrafilm_studio::ReferenceMatchCandidate {
                rank,
                film_id: "kodak_portra_400".to_string(),
                film_name: format!("Fujicolor Reala 100 Candidate #{rank}"),
                print_profile: Some("kodak_endura_premier".to_string()),
                print_name: Some("Kodak Endura Premier".to_string()),
                scan_film: false,
                score_pct: 94.0 - (rank as f32) * 3.0,
                is_bw: false,
                is_positive: false,
                darkroom_recipe: spektrafilm_studio::StudioRecipe::default(),
                softness_delta: 0.38,
                bloom_strength: 0.25,
                estimated_grain_rms: 0.028,
                estimated_grain_chroma: 0.65,
                estimated_grain_clump: 0.60,
                estimated_halation_strength: 0.45,
                reference_grade: state.recipe.reference_grade.clone(),
            })
            .collect(),
        elapsed_ms: 145,
    });
    state.selected_match_index = Some(0);
    state.video.path = Some(std::path::PathBuf::from("sample_clip_1080p.mp4"));
    state.video.info = Some(spektrafilm_video::VideoInfo {
        width: 1920,
        height: 1080,
        fps: spektrafilm_video::Rational { num: 24, den: 1 },
        frame_count: Some(240),
        duration_secs: Some(10.0),
        rotation_deg: 0,
        video_codec: Some("h264".to_string()),
        pixel_format: Some("yuv420p".to_string()),
        bit_depth: Some(8),
        color_primaries: Some("bt709".to_string()),
        color_transfer: Some("bt709".to_string()),
        color_space: Some("bt709".to_string()),
        color_range: Some("tv".to_string()),
        has_audio: true,
        audio_codec: Some("aac".to_string()),
        container: Some("mp4".to_string()),
    });
    state.video.trim_in = 12;
    state.video.trim_out = Some(220);
    state.video.frame = 48;
    state.video.temporal.film_shutter.enabled = true;
    state.video.temporal.film_breath.enabled = true;
    state.video.temporal.gate_weave.enabled = true;
    state.media_mode = spektrafilm_gui::state::MediaMode::Video;
    state.video.temporal.film_damage.enabled = true;
    state.video.temporal.film_damage.polarity = spektrafilm_studio::DefectPolarity::Mixed;
    state.video.temporal.film_damage.transport.enabled = true;
    state.app_update_portable_install = true;
    state.app_update_phase = spektrafilm_gui::state::AppUpdatePhase::ReadyToInstall;
    state.app_update_release = Some(spektrafilm_studio::AppReleaseInfo {
        repo: spektrafilm_studio::LATERNA_GITHUB_REPO.to_string(),
        tag_name: "v1.0.4".to_string(),
        version: "1.0.4".to_string(),
        name: "Laterna Magica v1.0.4".to_string(),
        published_at: "2026-12-31T00:00:00Z".to_string(),
        html_url: "https://github.com/AdonisWerther/laterna-magica/releases/tag/v1.0.4".to_string(),
        body: "Test release notes".to_string(),
        win64_zip: None,
        android_apk: None,
        sha256sums_url: None,
    });
    state.app_update_staged = Some(spektrafilm_studio::StagedAppUpdate {
        version: "1.0.4".to_string(),
        tag_name: "v1.0.4".to_string(),
        staged_dir: tmp.join("staged"),
        update_root: tmp.join("upd"),
        sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
        release_url: "https://github.com/AdonisWerther/laterna-magica/releases/tag/v1.0.4".to_string(),
        release_notes: "Test release notes".to_string(),
    });
    state
}

#[test]
fn test_right_inspector_never_overflows_window_across_all_accordions_and_sizes() {
    let ctx = egui::Context::default();
    let mut state = make_all_active_test_state();
    // Expand ALL 9 color-coded accordions at once across the 7 module colors!
    for &m in AccordionModule::ALL {
        state.expanded_modules.insert(m);
    }
    theme::apply_studio_theme(&ctx, &state.theme);

    for &lang in AppLanguage::EXPLICIT {
        state.theme.language = lang;
        theme::apply_studio_theme(&ctx, &state.theme);

        for (win_w, win_h, panel_w) in [
            (1280.0_f32, 760.0_f32, 364.0_f32),
            (780.0, 560.0, 310.0),
            (680.0, 480.0, 290.0),
        ] {
            let mut used_max_x = 0.0_f32;
            let mut panel_right = 0.0_f32;

            for _ in 0..3 {
                let raw_input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(win_w, win_h))),
                    ..Default::default()
                };
                let _ = ctx.run(raw_input, |ctx| {
                    let theme_cfg = state.theme.clone();
                    let panel_min = 250.0_f32.min(win_w * 0.45);
                    let panel_max = (win_w * 0.46).clamp(panel_min, 480.0);
                    let panel_default = panel_w.clamp(panel_min, panel_max);
                    let insp_top = 56.0_f32;
                    let insp_h = (win_h - insp_top - 42.0).max(120.0);
                    let insp_w = panel_default;
                    let insp_x = (win_w - insp_w - 8.0).max(8.0);
                    let resp = egui::Area::new(egui::Id::new("glass_inspector_v110"))
                        .fixed_pos(Pos2::new(insp_x, insp_top))
                        .order(egui::Order::Middle)
                        .show(ctx, |ui| {
                            Frame::new()
                                .fill(theme_cfg.c_panel_surface())
                                .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                                .corner_radius(CornerRadius::same(theme_cfg.corner_radius.saturating_add(2)))
                                .inner_margin(Margin::symmetric(10, 10))
                                .show(ui, |ui| {
                                    let inner_w = (insp_w - 22.0).max(180.0);
                                    let inner_h = (insp_h - 22.0).max(80.0);
                                    ui.set_max_width(inner_w);
                                    ui.set_width(inner_w);
                                    ui.set_min_height(inner_h);
                                    ui.set_max_height(inner_h);
                                    let _ = show_right_panel(ui, &mut state, None);
                                    ui.min_rect().right()
                                })
                                .inner
                        });
                    panel_right = resp.response.rect.right();
                    used_max_x = resp.inner;
                });
            }

            assert!(
                panel_right <= win_w + 1.0,
                "lang={} at {win_w}x{win_h}: panel right ({panel_right:.1}) exceeded window width ({win_w:.1})",
                lang.code()
            );
            assert!(
                used_max_x <= win_w + 2.0,
                "lang={} at {win_w}x{win_h}: inspector content right ({used_max_x:.1}) overflowed window right ({win_w:.1}, panel_right={panel_right:.1})",
                lang.code()
            );
        }
    }
}

#[test]
fn test_filmstrip_and_catalog_view_never_overflow_across_sizes_and_languages() {
    let ctx = egui::Context::default();
    let mut state = make_all_active_test_state();
    let s1 = state.register_or_activate_session(std::path::PathBuf::from("photo_a.jpg"), MediaMode::Photo, true);
    let s2 = state.register_or_activate_session(std::path::PathBuf::from("photo_b.jpg"), MediaMode::Photo, false);
    let _s3 = state.register_or_activate_session(std::path::PathBuf::from("clip_c.mp4"), MediaMode::Video, false);
    let backdrop = GlassBackdrop::default();

    for &lang in AppLanguage::EXPLICIT {
        state.theme.language = lang;
        theme::apply_studio_theme(&ctx, &state.theme);

        for batch in [false, true] {
            state.clear_batch_selection();
            if batch {
                state.toggle_batch_select(s1, false);
                state.toggle_batch_select(s2, false);
            }
            for (win_w, win_h) in [(1280.0_f32, 760.0_f32), (780.0, 560.0), (680.0, 480.0)] {
                let mut strip_right = 0.0_f32;
                let mut cat_right = 0.0_f32;
                let strip_w = (win_w - 290.0 - 24.0).max(200.0);
                for _ in 0..2 {
                    let raw_input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(win_w, win_h))),
                        ..Default::default()
                    };
                    let _ = ctx.run(raw_input, |ctx| {
                        let r1 = egui::Area::new(egui::Id::new("test_strip"))
                            .fixed_pos(Pos2::new(8.0, win_h - FILMSTRIP_HEIGHT - 36.0))
                            .show(ctx, |ui| {
                                ui.set_width(strip_w);
                                ui.set_max_width(strip_w);
                                let _ = show_filmstrip(ui, &mut state, &backdrop);
                                ui.min_rect().right()
                            });
                        strip_right = r1.inner;

                        let r2 = egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                let _ = show_catalog_view(ui, &mut state, &backdrop);
                                ui.min_rect().right()
                            });
                        cat_right = r2.inner;
                    });
                }
                assert!(
                    strip_right <= win_w + 2.0,
                    "lang={} batch={batch} at {win_w}x{win_h}: filmstrip overflowed ({strip_right:.1} > {win_w:.1})",
                    lang.code()
                );
                assert!(
                    cat_right <= win_w + 2.0,
                    "lang={} batch={batch} at {win_w}x{win_h}: catalog overflowed ({cat_right:.1} > {win_w:.1})",
                    lang.code()
                );
            }
        }
    }
}

#[test]
fn test_video_accordion_with_photo_mode_and_analog_video_never_overflows() {
    let ctx = egui::Context::default();
    let mut state = make_all_active_test_state();
    state.media_mode = MediaMode::Photo;
    state.expanded_modules.clear();
    state.expanded_modules.insert(AccordionModule::VideoVhs);
    state.recipe.analog_video.model = spektrafilm_studio::AnalogVideoModel::NtscRs;
    state.recipe.analog_video.enabled = true;
    state.recipe.analog_video.crt.enabled = true;
    state.recipe.analog_video.crt.aperture_grille = 0.5;
    for &lang in AppLanguage::EXPLICIT {
        state.theme.language = lang;
        theme::apply_studio_theme(&ctx, &state.theme);
        let win_w = 680.0_f32;
        let win_h = 480.0_f32;
        let mut used_max_x = 0.0_f32;
        for _ in 0..3 {
            let raw_input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(win_w, win_h))),
                ..Default::default()
            };
            let _ = ctx.run(raw_input, |ctx| {
                let theme_cfg = state.theme.clone();
                let resp = egui::Area::new(egui::Id::new("glass_inspector_photo_vhs"))
                    .fixed_pos(Pos2::new(win_w - 298.0, 56.0))
                    .order(egui::Order::Middle)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(theme_cfg.c_panel_surface())
                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 10))
                            .show(ui, |ui| {
                                ui.set_max_width(268.0);
                                ui.set_width(268.0);
                                let _ = show_right_panel(ui, &mut state, None);
                                ui.min_rect().right()
                            })
                            .inner
                    });
                used_max_x = resp.inner;
            });
        }
        assert!(
            used_max_x <= win_w + 2.0,
            "lang={} Photo+VHS Video accordion overflowed: {used_max_x:.1} > {win_w:.1}",
            lang.code()
        );
    }
}

#[test]
fn test_video_transport_bar_never_overflows_across_sizes_and_languages() {
    let ctx = egui::Context::default();
    let mut state = make_all_active_test_state();

    for &lang in AppLanguage::EXPLICIT {
        state.theme.language = lang;
        theme::apply_studio_theme(&ctx, &state.theme);

        for (win_w, win_h, panel_w) in [
            (1280.0_f32, 760.0_f32, 376.0_f32),
            (780.0, 560.0, 310.0),
            (680.0, 480.0, 290.0),
        ] {
            let transport_w = (win_w - panel_w - 24.0).max(200.0);
            for playing in [false, true] {
                let mut loop_enabled = false;
                let mut used_max_x = 0.0_f32;
                let mut bar_right = 0.0_f32;

                for _ in 0..3 {
                    let raw_input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(win_w, win_h))),
                        ..Default::default()
                    };
                    let _ = ctx.run(raw_input, |ctx| {
                        let theme_cfg = state.theme.clone();
                        let resp = egui::Area::new(egui::Id::new("glass_video_transport_test"))
                            .fixed_pos(Pos2::new(8.0, win_h - 140.0))
                            .order(egui::Order::Middle)
                            .show(ctx, |ui| {
                                Frame::new()
                                    .fill(theme_cfg.c_panel_surface())
                                    .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        let inner_w = (transport_w - 26.0).max(160.0);
                                        ui.set_max_width(inner_w);
                                        ui.set_width(inner_w);
                                        let _ = spektrafilm_gui::video_transport::show_transport_bar(
                                            ui,
                                            &state,
                                            playing,
                                            &mut loop_enabled,
                                        );
                                        ui.min_rect().right()
                                    })
                                    .inner
                            });
                        bar_right = resp.response.rect.right();
                        used_max_x = resp.inner;
                    });
                }

                let limit = 8.0 + transport_w + 2.0;
                assert!(
                    bar_right <= limit,
                    "lang={} playing={playing} at {win_w}x{win_h}: transport bar right ({bar_right:.1}) exceeded {limit:.1}",
                    lang.code()
                );
                assert!(
                    used_max_x <= limit,
                    "lang={} playing={playing} at {win_w}x{win_h}: transport content right ({used_max_x:.1}) exceeded {limit:.1}",
                    lang.code()
                );
            }
        }
    }
}
