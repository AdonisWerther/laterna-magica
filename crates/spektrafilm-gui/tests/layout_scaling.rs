use egui::{CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Vec2};
use spektrafilm_gui::panels::show_right_panel;
use spektrafilm_gui::state::{InspectorTab, StudioAppState};
use spektrafilm_gui::theme;
use spektrafilm_studio::{AppLanguage, UserStore};

fn make_test_state() -> StudioAppState {
    let tmp = std::env::temp_dir().join(format!("laterna_layout_test_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, Vec::new(), Vec::new());
    // Enable active features so sliders, combos, and wrapped chip rows are all rendered
    state.recipe.paper_frame.active = true;
    state.recipe.vintage_bokeh.active = true;
    state.recipe.chromatic_aberration.active = true;
    state.recipe.analog_defects.light_leaks.active = true;
    state.recipe.analog_defects.scratches.active = true;
    state
}

#[test]
fn test_right_inspector_never_overflows_window_across_all_tabs_and_sizes() {
    let ctx = egui::Context::default();
    let mut state = make_test_state();
    theme::apply_studio_theme(&ctx, &state.theme);

    // Test standard desktop (1280x760), half-screen (780x560), and minimum window (680x480)
    // in both Classic Docked and Variante A Glass modes across all 5 languages (DE/EN/FR/ES/IT).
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
                            let resp = egui::SidePanel::right("controls_panel")
                                .frame(
                                    Frame::new()
                                        .fill(theme_cfg.c_panel_surface())
                                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                                        .corner_radius(CornerRadius::ZERO)
                                        .inner_margin(Margin::symmetric(10, 10)),
                                )
                                .resizable(true)
                                .default_width(panel_w.clamp(panel_min, panel_max))
                                .min_width(panel_min)
                                .max_width(panel_max)
                                .show(ctx, |ui| {
                                    let _ = show_right_panel(ui, &mut state);
                                    ui.min_rect().right()
                                });
                            panel_right = resp.response.rect.right();
                            used_max_x = resp.inner;
                        });
                    }

                    assert!(
                        panel_right <= win_w + 1.0,
                        "lang={} glass={glass_ui} Tab {:?} at {win_w}x{win_h}: SidePanel right ({panel_right:.1}) exceeded window width ({win_w:.1})",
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
