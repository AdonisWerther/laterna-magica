use egui::Ui;
use spektrafilm_studio::{scanner_presets, tr, tr_catalog};

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    // 1. Lab Scanner Quick Presets
    section_card(
        ui,
        &theme,
        tr(lang, "scanner.card_preset_title"),
        Some(tr(lang, "scanner.card_preset_sub")),
        |ui| {
            let presets = scanner_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.scanner_fx.preset_id == preset.id;
                    let short = tr_catalog(lang, &format!("catalog.scanner.{}.short", preset.id), &preset.label);
                    let lbl = tr_catalog(lang, &format!("catalog.scanner.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.scanner.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &short, active)
                        .on_hover_text(format!("{lbl}\n{desc}"))
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });
        },
    );

    // 2. Scanner Optics: Blur & Unsharp Mask
    section_card(
        ui,
        &theme,
        tr(lang, "scanner.card_optics_title"),
        Some(tr(lang, "scanner.card_optics_sub")),
        |ui| {
            let sc = &mut state.recipe.runtime.scanner;
            changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.lens_blur"), &mut sc.lens_blur, 0.0..=3.0, 0.0, 2, " px", tr(lang, "scanner.lens_blur_tip"));
            changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.usm_radius"), &mut sc.unsharp_mask[0], 0.0..=2.5, 0.7, 2, " px", tr(lang, "scanner.usm_radius_tip"));
            changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.usm_amount"), &mut sc.unsharp_mask[1], 0.0..=2.0, 0.7, 2, "", tr(lang, "scanner.usm_amount_tip"));
        },
    );

    // 3. Scanner Photonic Light Noise & Viewing Glare
    section_card(
        ui,
        &theme,
        tr(lang, "scanner.card_noise_title"),
        Some(tr(lang, "scanner.card_noise_sub")),
        |ui| {
            let fx = &mut state.recipe.scanner_fx;
            let mut light_pct = fx.light_noise_amount * 100.0;
            if studio_slider_f32(ui, &theme, tr(lang, "scanner.light_noise"), &mut light_pct, 0.0..=100.0, 0.0, 0, " %", tr(lang, "scanner.light_noise_tip")) {
                fx.light_noise_amount = light_pct / 100.0;
                fx.preset_id = "custom".to_string();
                changed = true;
            }

            let mut shadow_pct = fx.shadow_noise_amount * 100.0;
            if studio_slider_f32(ui, &theme, tr(lang, "scanner.shadow_noise"), &mut shadow_pct, 0.0..=100.0, 0.0, 0, " %", tr(lang, "scanner.shadow_noise_tip")) {
                fx.shadow_noise_amount = shadow_pct / 100.0;
                fx.preset_id = "custom".to_string();
                changed = true;
            }

            let mut chroma_pct = fx.chroma_noise_ratio * 100.0;
            if studio_slider_f32(ui, &theme, tr(lang, "scanner.chroma_noise"), &mut chroma_pct, 0.0..=100.0, 30.0, 0, " %", tr(lang, "scanner.chroma_noise_tip")) {
                fx.chroma_noise_ratio = chroma_pct / 100.0;
                changed = true;
            }

            ui.separator();

            let mut glare_active = state.recipe.runtime.print_render.glare.active;
            let mut glare_pct = state.recipe.runtime.print_render.glare.percent;
            let mut glare_rough = state.recipe.runtime.print_render.glare.roughness;
            let mut glare_blur = state.recipe.runtime.print_render.glare.blur;
            let mut glare_changed = false;

            glare_changed |= ui.checkbox(&mut glare_active, tr(lang, "scanner.glare_active")).changed();
            if glare_active {
                glare_changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.glare_pct"), &mut glare_pct, 0.0..=0.5, 0.03, 3, " %", tr(lang, "scanner.glare_pct_tip"));
                glare_changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.glare_rough"), &mut glare_rough, 0.0..=2.0, 0.7, 2, "", tr(lang, "scanner.glare_rough_tip"));
                glare_changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.glare_blur"), &mut glare_blur, 0.0..=5.0, 0.5, 2, " px", tr(lang, "scanner.glare_blur_tip"));
            }
            if glare_changed {
                for g in [
                    &mut state.recipe.runtime.film_render.glare,
                    &mut state.recipe.runtime.print_render.glare,
                ] {
                    g.active = glare_active;
                    g.percent = glare_pct;
                    g.roughness = glare_rough;
                    g.blur = glare_blur;
                }
                changed = true;
            }
        },
    );

    // 4. Scanner White & Black Point Calibration
    section_card(
        ui,
        &theme,
        tr(lang, "scanner.card_cal_title"),
        Some(tr(lang, "scanner.card_cal_sub")),
        |ui| {
            let sc = &mut state.recipe.runtime.scanner;
            changed |= ui.checkbox(&mut sc.white_correction, tr(lang, "scanner.white_cal")).changed();
            if sc.white_correction {
                changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.white_level"), &mut sc.white_level, 0.80..=1.0, 0.98, 3, "", tr(lang, "scanner.white_level_tip"));
            }
            changed |= ui.checkbox(&mut sc.black_correction, tr(lang, "scanner.black_cal")).changed();
            if sc.black_correction {
                changed |= studio_slider_f32(ui, &theme, tr(lang, "scanner.black_level"), &mut sc.black_level, 0.0..=0.15, 0.01, 3, "", tr(lang, "scanner.black_level_tip"));
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
}
