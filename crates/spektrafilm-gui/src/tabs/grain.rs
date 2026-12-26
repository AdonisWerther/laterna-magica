use egui::Ui;
use spektrafilm_studio::tr;

use crate::components::{section_card, studio_slider_f32, studio_slider_f64};
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    section_card(
        ui,
        &theme,
        tr(lang, "grain.card_main_title"),
        Some(tr(lang, "grain.card_main_sub")),
        |ui| {
            let gr = &mut state.recipe.runtime.film_render.grain;
            changed |= ui.checkbox(&mut gr.active, tr(lang, "grain.active")).changed();

            if gr.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    tr(lang, "grain.agx_area"),
                    &mut gr.agx_particle_area_um2,
                    0.04..=1.5,
                    0.2,
                    2,
                    " µm²",
                    tr(lang, "grain.agx_area_tip"),
                );

                let mut chroma_pct = state.recipe.grain_style.color_saturation * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.chroma"),
                    &mut chroma_pct,
                    0.0..=150.0,
                    100.0,
                    0,
                    " %",
                    tr(lang, "grain.chroma_tip"),
                ) {
                    state.recipe.grain_style.color_saturation = chroma_pct / 100.0;
                    changed = true;
                }

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.blur"),
                    &mut gr.blur,
                    0.0..=2.0,
                    0.75,
                    2,
                    " px",
                    tr(lang, "grain.blur_tip"),
                );

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.dye_clouds"),
                    &mut gr.blur_dye_clouds_um,
                    0.0..=4.0,
                    1.6,
                    2,
                    " µm",
                    tr(lang, "grain.dye_clouds_tip"),
                );

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.mult_usm"),
                    &mut gr.mult_usm[1],
                    0.0..=2.5,
                    1.1,
                    2,
                    "×",
                    tr(lang, "grain.mult_usm_tip"),
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.mult_usm_radius"),
                    &mut gr.mult_usm[0],
                    0.2..=2.0,
                    0.7,
                    2,
                    " px",
                    tr(lang, "grain.mult_usm_radius_tip"),
                );

                changed |= ui
                    .checkbox(&mut gr.sublayers_active, tr(lang, "grain.sublayers"))
                    .changed();
                if gr.sublayers_active {
                    let mut sub = gr.n_sub_layers as f32;
                    if studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "grain.sublayer_count"),
                        &mut sub,
                        1.0..=3.0,
                        1.0,
                        0,
                        "",
                        tr(lang, "grain.sublayer_count_tip"),
                    ) {
                        gr.n_sub_layers = sub.round().clamp(1.0, 3.0) as u32;
                        changed = true;
                    }
                }
            }
        },
    );

    if state.recipe.runtime.film_render.grain.active {
        section_card(
            ui,
            &theme,
            tr(lang, "grain.card_dist_title"),
            Some(tr(lang, "grain.card_dist_sub")),
            |ui| {
                let gr = &mut state.recipe.runtime.film_render.grain;

                let mut avg_u = ((gr.uniformity[0] + gr.uniformity[1] + gr.uniformity[2]) / 3.0) as f32;
                if studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.uniformity"),
                    &mut avg_u,
                    0.50..=1.0,
                    0.976,
                    3,
                    "",
                    tr(lang, "grain.uniformity_tip"),
                ) {
                    gr.uniformity = [avg_u as f64; 3];
                    changed = true;
                }

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.micro_strength"),
                    &mut gr.micro_structure[0],
                    0.0..=1.0,
                    0.2,
                    2,
                    "",
                    tr(lang, "grain.micro_strength_tip"),
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "grain.micro_size"),
                    &mut gr.micro_structure[1],
                    5.0..=100.0,
                    30.0,
                    0,
                    " µm",
                    tr(lang, "grain.micro_size_tip"),
                );

                egui::CollapsingHeader::new(tr(lang, "grain.rgb_header"))
                    .id_salt("grain_rgb_channels")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "grain.scale_red"), &mut gr.agx_particle_scale[0], 0.2..=5.0, 1.6, 2, "×", "");
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "grain.scale_green"), &mut gr.agx_particle_scale[1], 0.2..=5.0, 1.6, 2, "×", "");
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "grain.scale_blue"), &mut gr.agx_particle_scale[2], 0.2..=6.0, 3.2, 2, "×", "");
                    });
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
