use egui::Ui;
use spektrafilm_studio::scanner_presets;

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    // 1. Lab Scanner Quick Presets (Noritsu, Frontier, Flextight, Flatbed, Telecine)
    section_card(
        ui,
        &theme,
        "Labor-Scanner Simulation",
        Some("Simuliert reale Filmscanner-Optik, Mikroschärfung, Streulicht (Glare) und Scan-Lichtrauschen."),
        |ui| {
            let presets = scanner_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.scanner_fx.preset_id == preset.id;
                    let short = match preset.id.as_str() {
                        "neutral" => "Neutral",
                        "noritsu" => "Noritsu HS-1800",
                        "frontier" => "Frontier SP-3000",
                        "flextight" => "Flextight X5",
                        "flatbed" => "Epson Flachbett",
                        "telecine" => "8/16mm Telecine",
                        other => other,
                    };
                    if pill_button(ui, &theme, short, active)
                        .on_hover_text(format!("{}\n{}", preset.label, preset.description))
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
        "Scan-Unschärfe & Scanner-Schärfung (USM)",
        Some("Optische Auflösung der Scan-Linse kombiniert mit typischer Minilab-Nachschärfung."),
        |ui| {
            let sc = &mut state.recipe.runtime.scanner;
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Scan-Unschärfe (Optik-Blur)",
                &mut sc.lens_blur,
                0.0..=3.0,
                0.0,
                2,
                " px",
                "Simuliert die optische Weichheit der Scanner-Optik / Glasplatte (0 = rasiermesserscharf, 0.5–1.2 = Flachbett/Telecine).",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Scanner-USM Radius",
                &mut sc.unsharp_mask[0],
                0.0..=2.5,
                0.7,
                2,
                " px",
                "Radius der typischen Labor-Scanner-Unscharfmaskierung.",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Scanner-USM Stärke",
                &mut sc.unsharp_mask[1],
                0.0..=2.0,
                0.7,
                2,
                "",
                "Intensität der Minilab-Kantenbetonung (Noritsu/Frontier = 0.8–1.1, Flextight = 0.35).",
            );
        },
    );

    // 3. Scanner Photonic Light Noise & Viewing Glare
    section_card(
        ui,
        &theme,
        "Scan-Lichtrauschen & Streulicht (Glare)",
        Some("Photonen-Lichtrauschen & Dunkelstrom des Scan-Sensors sowie stochastisches Licht-Streulicht beim Scannen."),
        |ui| {
            let fx = &mut state.recipe.scanner_fx;
            let mut light_pct = fx.light_noise_amount * 100.0;
            if studio_slider_f32(
                ui,
                &theme,
                "Scan-Lichtrauschen (Photon-Shot)",
                &mut light_pct,
                0.0..=100.0,
                0.0,
                0,
                " %",
                "Physikalisches Photonen-Rauschen der Scanner-Lichtquelle (proportional zu √Signal).",
            ) {
                fx.light_noise_amount = light_pct / 100.0;
                fx.preset_id = "custom".to_string();
                changed = true;
            }

            let mut shadow_pct = fx.shadow_noise_amount * 100.0;
            if studio_slider_f32(
                ui,
                &theme,
                "Scan-Schattenrauschen (CCD/PMT)",
                &mut shadow_pct,
                0.0..=100.0,
                0.0,
                0,
                " %",
                "Dunkelstrom- & Ausleserauschen des Scanners in dichten Schattenbereichen.",
            ) {
                fx.shadow_noise_amount = shadow_pct / 100.0;
                fx.preset_id = "custom".to_string();
                changed = true;
            }

            let mut chroma_pct = fx.chroma_noise_ratio * 100.0;
            if studio_slider_f32(
                ui,
                &theme,
                "Farbrausch-Anteil",
                &mut chroma_pct,
                0.0..=100.0,
                30.0,
                0,
                " %",
                "0 % = reines Helligkeitsrauschen; 100 % = unabhängiges RGB-Sensorrauschen.",
            ) {
                fx.chroma_noise_ratio = chroma_pct / 100.0;
                changed = true;
            }

            ui.separator();

            // Synchronize film_render.glare and print_render.glare so glare always affects both slide & print paths!
            let mut glare_active = state.recipe.runtime.print_render.glare.active;
            let mut glare_pct = state.recipe.runtime.print_render.glare.percent;
            let mut glare_rough = state.recipe.runtime.print_render.glare.roughness;
            let mut glare_blur = state.recipe.runtime.print_render.glare.blur;
            let mut glare_changed = false;

            glare_changed |= ui
                .checkbox(&mut glare_active, "Scan- / Betrachtungs-Streulicht (Glare)")
                .changed();
            if glare_active {
                glare_changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Streulicht-Anteil",
                    &mut glare_pct,
                    0.0..=0.5,
                    0.03,
                    3,
                    " %",
                    "Hellt tiefste Schwärzen realistisch durch Oberflächen- und Scanner-Reflexion auf.",
                );
                glare_changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Streulicht-Rauheit (Lichtrauschen)",
                    &mut glare_rough,
                    0.0..=2.0,
                    0.7,
                    2,
                    "",
                    "Stochastische Variation des Streulichts (Log-Normal-Verteilung wie in Spektrafilm).",
                );
                glare_changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Streulicht-Weichheit (Blur)",
                    &mut glare_blur,
                    0.0..=5.0,
                    0.5,
                    2,
                    " px",
                    "Räumliche Glättung des zufälligen Streulicht-Feldes.",
                );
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

    // 4. Scanner White & Black Point Calibration (especially useful for slide & B&W scans)
    section_card(
        ui,
        &theme,
        "Scanner Weiß- & Schwarzpunkt-Kalibrierung",
        Some("Automatische Dichte-Kalibrierung für Diafilme und Schwarz-Weiß-Abzüge."),
        |ui| {
            let sc = &mut state.recipe.runtime.scanner;
            changed |= ui
                .checkbox(&mut sc.white_correction, "Weißpunkt-Kalibrierung aktiv")
                .changed();
            if sc.white_correction {
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Weiß-Zielwert",
                    &mut sc.white_level,
                    0.80..=1.0,
                    0.98,
                    3,
                    "",
                    "Zielhelligkeit für Film-Minimum-Dichte (Dmin).",
                );
            }
            changed |= ui
                .checkbox(&mut sc.black_correction, "Schwarzpunkt-Kalibrierung aktiv")
                .changed();
            if sc.black_correction {
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Schwarz-Zielwert",
                    &mut sc.black_level,
                    0.0..=0.15,
                    0.01,
                    3,
                    "",
                    "Zielhelligkeit für Film-Maximum-Dichte (Dmax).",
                );
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
}
