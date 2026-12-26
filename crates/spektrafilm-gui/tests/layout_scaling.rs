use egui::{CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Vec2};
use spektrafilm_gui::panels::show_right_panel;
use spektrafilm_gui::state::{InspectorTab, StudioAppState};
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
    state.recipe.paper_frame.active = true;
    state.recipe.vintage_bokeh.active = true;
    state.recipe.vintage_bokeh.depth_source = DepthSource::ExternalMap;
    state.depth_map_name = Some("portrait_depth_map_01.png".to_string());
    state.recipe.chromatic_aberration.active = true;
    state.recipe.analog_defects.light_leaks.active = true;
    state.recipe.analog_defects.scratches.active = true;
    state.recipe.lut.lut_id = Some("lumix_s9_sample".to_string());
    state.recipe.lut.lut_name = Some("Lumix_S9_RealTime_Teal_Amber.cube".to_string());
    state
}

#[test]
fn test_right_inspector_never_overflows_window_across_all_tabs_and_sizes() {
    let ctx = egui::Context::default();
    let mut state = make_all_active_test_state();
    theme::apply_studio_theme(&ctx, &state.theme);

    // Test standard desktop (1280x760), half-screen (780x560), and minimum window (680x480)
    // in both Classic Docked SidePanel and Variante A floating Glass inspector across all 5 languages.
    for &lang in AppLanguage::EXPLICIT {
        state.theme.language = lang;
        for glass_ui in [false, true] {
            state.theme.glass_ui = glass_ui;
            theme::apply_studio_theme(&ctx, &state.theme);

            for (win_w, win_h, panel_w) in [
                (1280.0_f32, 760.0_f32, 376.0_f32),
                (780.0, 560.0, 310.0),
                (680.0, 480.0, 290.0),
            ] {
                for &tab in InspectorTab::ALL {
                    state.active_tab = tab;

                    let mut used_max_x = 0.0_f32;
                    let mut panel_right = 0.0_f32;

                    // Run 3 frames so egui settles panel sizes & scroll areas
                    for _ in 0..3 {
                        let raw_input = egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(win_w, win_h))),
                            ..Default::default()
                        };
                        let _ = ctx.run(raw_input, |ctx| {
                            let theme_cfg = state.theme.clone();
                            let panel_min = 250.0_f32.min(win_w * 0.45);
                            let panel_max = (win_w * 0.45).clamp(panel_min, 480.0);
                            let panel_default = panel_w.clamp(panel_min, panel_max);

                            if glass_ui {
                                let insp_top = 56.0_f32;
                                let insp_h = (win_h - insp_top - 42.0).max(120.0);
                                let insp_w = panel_default;
                                let insp_x = (win_w - insp_w - 8.0).max(8.0);
                                let resp = egui::Area::new(egui::Id::new("glass_inspector"))
                                    .fixed_pos(Pos2::new(insp_x, insp_top))
                                    .order(egui::Order::Middle)
                                    .show(ctx, |ui| {
                                        Frame::new()
                                            .fill(theme_cfg.c_panel_surface())
                                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                                            .corner_radius(CornerRadius::same(
                                                theme_cfg.corner_radius.saturating_add(4),
                                            ))
                                            .inner_margin(Margin::symmetric(10, 10))
                                            .show(ui, |ui| {
                                                let inner_w = (insp_w - 22.0).max(180.0);
                                                let inner_h = (insp_h - 22.0).max(80.0);
                                                ui.set_max_width(inner_w);
                                                ui.set_width(inner_w);
                                                ui.set_min_height(inner_h);
                                                ui.set_max_height(inner_h);
                                                let _ = show_right_panel(ui, &mut state);
                                                ui.min_rect().right()
                                            })
                                            .inner
                                    });
                                panel_right = resp.response.rect.right();
                                used_max_x = resp.inner;
                            } else {
                                let resp = egui::SidePanel::right("controls_panel")
                                    .frame(
                                        Frame::new()
                                            .fill(theme_cfg.c_panel_surface())
                                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                                            .corner_radius(CornerRadius::ZERO)
                                            .inner_margin(Margin::symmetric(10, 10)),
                                    )
                                    .resizable(true)
                                    .default_width(panel_default)
                                    .min_width(panel_min)
                                    .max_width(panel_max)
                                    .show(ctx, |ui| {
                                        let _ = show_right_panel(ui, &mut state);
                                        ui.min_rect().right()
                                    });
                                panel_right = resp.response.rect.right();
                                used_max_x = resp.inner;
                            }
                        });
                    }

                    assert!(
                        panel_right <= win_w + 1.0,
                        "lang={} glass={glass_ui} Tab {:?} at {win_w}x{win_h}: panel right ({panel_right:.1}) exceeded window width ({win_w:.1})",
                        lang.code(),
                        tab
                    );
                    assert!(
                        used_max_x <= win_w + 2.0,
                        "lang={} glass={glass_ui} Tab {:?} at {win_w}x{win_h}: inspector content right ({used_max_x:.1}) overflowed window right ({win_w:.1}, panel_right={panel_right:.1})",
                        lang.code(),
                        tab
                    );
                }
            }
        }
    }
}
