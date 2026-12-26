use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{DepthSource, WorkflowMode, bokeh_presets, ca_presets, halation_presets};

use crate::components::{pill_button, section_card, studio_slider_f32, studio_slider_f64};
use crate::panels::PanelAction;
use crate::state::StudioAppState;

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "Tiffen Black Pro Mist"),
    ("pro_mist", "Tiffen Pro Mist (Weicher)"),
    ("glimmerglass", "Tiffen Glimmerglass (Kristallin)"),
    ("cinebloom", "Moment CineBloom (Warm/Weit)"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let mut changed = false;
    let mut action = PanelAction::None;

    if state.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
        section_card(ui, &theme, "Belichtung (LUT + Optik)", None, |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Belichtung",
                &mut state.recipe.runtime.camera.exposure_compensation_ev,
                -3.0..=3.0,
                0.0,
                2,
                " EV",
                "Lineare Belichtungskorrektur vor der Lumix-LUT.",
            );
        });
    }

    // 1. Halation & Emulsion Scatter
    section_card(
        ui,
        &theme,
        "Halation (Lichthof) & Emulsions-Streuung",
        Some("Rückreflexion heller Lichtquellen an der Filmträger-Schicht (roter/oranger Lichthof)."),
        |ui| {
            let h_presets = halation_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &h_presets {
                    let h = &state.recipe.runtime.film_render.halation;
                    let selected = if preset.active {
                        h.active
                            && (h.halation_amount - preset.halation_amount).abs() < 0.05
                            && (h.halation_spatial_scale - preset.halation_spatial_scale).abs() < 0.1
                    } else {
                        !h.active
                    };
                    if pill_button(ui, &theme, &preset.label, selected)
                        .on_hover_text(&preset.description)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);

            let hal = &mut state.recipe.runtime.film_render.halation;
            changed |= ui.checkbox(&mut hal.active, "Halation & Streuung aktiv").changed();
            if hal.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Halation-Stärke",
                    &mut hal.halation_amount,
                    0.0..=4.0,
                    1.5,
                    2,
                    "×",
                    "Intensität der rötlichen Lichthöfe um helle Lichter (z.B. CineStill/Vision3 Look).",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Halation-Radius",
                    &mut hal.halation_spatial_scale,
                    0.2..=6.0,
                    2.2,
                    2,
                    "×",
                    "Ausdehnung des Lichthofs relativ zum gewählten Filmformat (3.5–5× für CineStill-Look).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Spitzlicht-Boost (JPG/PNG)",
                    &mut hal.boost_ev,
                    0.0..=4.0,
                    1.2,
                    2,
                    " EV",
                    "Rekonstruiert reale HDR-Lichtquellen aus 8-Bit JPG/PNG-Spitzlichtern — entscheidend für sichtbare Halation!",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Spitzlicht-Schwelle",
                    &mut hal.protect_ev,
                    0.5..=5.0,
                    2.2,
                    2,
                    " EV",
                    "Ab welcher Helligkeit über Mittelgrau der Boost greift (niedriger = mehr Lichter glühen; 1.8–2.4 EV ideal für JPG/PNG).",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Emulsions-Streuung (Scatter)",
                    &mut hal.scatter_amount,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    "Feine Lichtstreuung direkt innerhalb der Emulsionsschicht (prägt die 8mm/16mm Film-Schärfe).",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Scatter-Radius",
                    &mut hal.scatter_spatial_scale,
                    0.2..=3.0,
                    1.0,
                    2,
                    "×",
                    "Räumliche Breite der inneren Emulsionsstreuung.",
                );

                egui::CollapsingHeader::new("Feinabstimmung (R/G/B & Bounces)")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Rot-Anteil (R)",
                            &mut hal.halation_strength[0],
                            0.0..=0.35,
                            0.085,
                            3,
                            "",
                            "Stärke der roten Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Grün-Anteil (G)",
                            &mut hal.halation_strength[1],
                            0.0..=0.18,
                            0.024,
                            3,
                            "",
                            "Stärke der grünen/gelblichen Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Blau-Anteil (B)",
                            &mut hal.halation_strength[2],
                            0.0..=0.10,
                            0.0,
                            3,
                            "",
                            "Stärke der blauen Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Bounce-Abfall",
                            &mut hal.halation_bounce_decay,
                            0.1..=0.95,
                            0.5,
                            2,
                            "",
                            "Abklingfaktor bei mehrfachen Träger-Reflexionen.",
                        );
                        changed |= ui
                            .checkbox(&mut hal.halation_renormalize, "Energie-Erhaltung (Renormalize)")
                            .changed();
                    });
            }
        },
    );

    // 2. Physical Camera Diffusion Filter (4 real filter families!)
    section_card(
        ui,
        &theme,
        "Kamera-Diffusionsfilter (Mist / Glow)",
        Some("Physikalische 2D-PSF-Simulation realer Vorsatzfilter vor dem Objektiv."),
        |ui| {
            let df = &mut state.recipe.runtime.camera.diffusion_filter;
            changed |= ui.checkbox(&mut df.active, "Diffusionsfilter aktiv").changed();
            if df.active {
                let current_name = DIFFUSION_FAMILIES
                    .iter()
                    .find(|(id, _)| *id == df.filter_family)
                    .map(|(_, l)| *l)
                    .unwrap_or("Tiffen Black Pro Mist");
                ui.label(RichText::new("Filtertyp").small().color(theme.c_muted()));
                ComboBox::from_id_salt("camera_diff_filter_combo")
                    .selected_text(current_name)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, label) in DIFFUSION_FAMILIES {
                            if ui.selectable_label(df.filter_family == id, label).clicked() {
                                df.filter_family = id.to_string();
                                changed = true;
                            }
                        }
                    });
                ui.add_space(4.0);
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Filterstärke (Stop)",
                    &mut df.strength,
                    0.05..=2.0,
                    0.5,
                    2,
                    "",
                    "Typische Werte: 0.125 (1/8), 0.25 (1/4), 0.5 (1/2), 1.0 (1), 2.0 (2).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Halo-Wärme",
                    &mut df.halo_warmth,
                    -1.0..=1.5,
                    0.0,
                    2,
                    "",
                    "Positive Werte verschieben den äußeren Glow ins Warme/Goldene.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Räumliche Skalierung",
                    &mut df.spatial_scale,
                    0.3..=2.5,
                    1.0,
                    2,
                    "×",
                    "Vergrößert oder verkleinert den Diffusions-Halo.",
                );

                egui::CollapsingHeader::new("Core / Halo / Bloom Feintuning")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f32(ui, &theme, "Core-Intensität", &mut df.core_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, "Halo-Intensität", &mut df.halo_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, "Bloom-Intensität", &mut df.bloom_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                    });
            }
        },
    );

    // 3. Lens Optics, UV/IR Spectral Filters & Digital/AI Pre-Conditioning
    section_card(
        ui,
        &theme,
        "Objektiv-Optik & KI-Kunst / S24 Glättung",
        Some("Nimmt überschärften Smartphone-JPGs und KI-Grafiken die digitale Härte."),
        |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Objektiv-Weichheit (Filmebene)",
                &mut state.recipe.runtime.camera.lens_blur_um,
                0.0..=25.0,
                0.0,
                1,
                " µm",
                "Physikalische Objektiv-MTF-Weichheit in Mikrometern auf dem Film (perfekt für Vintage-Look).",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Digitale Entschärfung (Pre-Blur)",
                &mut state.recipe.preconditioning.softening_sigma,
                0.0..=2.5,
                0.0,
                2,
                " px",
                "Glättet digitale Überschärfung von Samsung S24 JPGs oder KI-Bildern vor der Filmentwicklung.",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Spitzlicht-Schutz (Headroom)",
                &mut state.recipe.preconditioning.highlight_headroom,
                0.0..=1.0,
                0.0,
                2,
                "",
                "Komprimiert harte digitale Spitzlichter weich in den analogen Schulterbereich.",
            );

            egui::CollapsingHeader::new("Spektrale UV / IR Vorsatzfilter")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "UV-Filter Stärke",
                        &mut state.recipe.runtime.camera.filter_uv[0],
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        "Blockt kurzwelliges UV-Licht (reduziert Blaustich bei Dunst).",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "UV-Grenze",
                        &mut state.recipe.runtime.camera.filter_uv[1],
                        360.0..=450.0,
                        410.0,
                        0,
                        " nm",
                        "Wellenlängen-Cutoff des UV-Sperrfilters.",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "IR-Filter Stärke",
                        &mut state.recipe.runtime.camera.filter_ir[0],
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        "Blockt langwelliges Rot/Nah-Infrarot.",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "IR-Grenze",
                        &mut state.recipe.runtime.camera.filter_ir[1],
                        620.0..=720.0,
                        675.0,
                        0,
                        " nm",
                        "Wellenlängen-Cutoff des IR-Sperrfilters.",
                    );
                });
        },
    );

    // 4. Vintage & Swirly Bokeh (Helios 44-2, Petzval, Trioplan, Anamorphic, Fast 50mm)
    section_card(
        ui,
        &theme,
        "Vintage & Swirly Bokeh",
        Some("Physikalische Zweikreis-Katzenaugen-Vignettierung, Petzval-Swirl & Seifenblasen-PSF."),
        |ui| {
            let b_presets = bokeh_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &b_presets {
                    let selected = if preset.params.active {
                        state.recipe.vintage_bokeh.active
                            && state.recipe.vintage_bokeh.style == preset.params.style
                    } else {
                        !state.recipe.vintage_bokeh.active
                    };
                    if pill_button(ui, &theme, &preset.label, selected)
                        .on_hover_text(&preset.description)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        if !state.recipe.vintage_bokeh.active {
                            state.focus_pick_mode = false;
                        }
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let bk = &mut state.recipe.vintage_bokeh;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut bk.active, "Vintage Bokeh aktiv").changed() {
                    if !bk.active {
                        state.focus_pick_mode = false;
                    }
                    changed = true;
                }
                if bk.active {
                    if pill_button(
                        ui,
                        &theme,
                        if state.focus_pick_mode { "Klick im Bild…" } else { "Fokuspunkt wählen" },
                        state.focus_pick_mode,
                    )
                    .on_hover_text("Klicke ins Vorschaubild (oder jederzeit Shift+Klick), um den Fokuspunkt zu setzen")
                    .clicked()
                    {
                        state.focus_pick_mode = !state.focus_pick_mode;
                    }
                }
            });

            if bk.active {
                ui.checkbox(&mut state.show_focus_overlay, "Fokus-Zone in Vorschau anzeigen");
                ui.add_space(4.0);

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Bokeh-Stärke (Radius)",
                    &mut bk.blur_strength,
                    0.0..=0.04,
                    0.016,
                    3,
                    "",
                    "Maximaler Unschärferadius relativ zur langen Bildkante (identisch in Vorschau & 100%-Export).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Swirl / Katzenauge",
                    &mut bk.swirl_amount,
                    0.0..=1.0,
                    0.78,
                    2,
                    "",
                    "Mechanische Katzenaugen-Vignettierung & tangentialer Swirl (Helios 44-2 / Petzval).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Ring / Seifenblase",
                    &mut bk.ring_strength,
                    -0.5..=1.0,
                    0.15,
                    2,
                    "",
                    "Negativ = cremig (Fast 50mm f/1.1), 0 = neutral, +1.0 = Trioplan Seifenblasen-Ring.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Highlight-Glanz",
                    &mut bk.highlight_boost,
                    0.0..=2.0,
                    0.65,
                    2,
                    "",
                    "Hebt Spitzlichter als leuchtende Bokeh-Scheiben hervor.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Scharfer Kern (Radius)",
                    &mut bk.focus_radius,
                    0.0..=0.85,
                    0.24,
                    2,
                    "",
                    "Größe der gestochen scharfen Fokus-Zone.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Übergang (Falloff)",
                    &mut bk.falloff,
                    0.05..=0.90,
                    0.32,
                    2,
                    "",
                    "Sanftheit des Übergangs vom scharfen Kern in das Bokeh.",
                );

                if bk.depth_source == DepthSource::ExternalMap {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "Fokus-Tiefe (Depth Map)",
                        &mut bk.focus_depth,
                        0.0..=1.0,
                        0.35,
                        2,
                        "",
                        "Welche Tiefenebene der geladenen Tiefenkarte scharf bleibt (oder im Bild anklicken).",
                    );
                    changed |= ui
                        .checkbox(&mut bk.invert_depth, "Tiefenkarte invertieren (Disparity / Portrait-Map)")
                        .changed();
                } else {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "Fokuspunkt X",
                        &mut bk.focus_x,
                        0.0..=1.0,
                        0.5,
                        2,
                        "",
                        "Horizontale Fokus-Position (0 = links, 1 = rechts).",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "Fokuspunkt Y",
                        &mut bk.focus_y,
                        0.0..=1.0,
                        0.5,
                        2,
                        "",
                        "Vertikale Fokus-Position (0 = oben, 1 = unten).",
                    );
                }

                egui::CollapsingHeader::new("Erweitert & Tiefenkarte")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Zonen-Form (Aspect)",
                            &mut bk.zone_aspect,
                            0.3..=3.0,
                            1.0,
                            2,
                            "",
                            "1.0 = rund; Werte ≠ 1.0 erzeugen elliptische / Tilt-Shift-Fokuszonen.",
                        );
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Zonen-Neigung",
                            &mut bk.zone_angle_deg,
                            -90.0..=90.0,
                            0.0,
                            0,
                            "°",
                            "Drehwinkel einer elliptischen Fokus-Zone.",
                        );
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Anamorph-Stretch",
                            &mut bk.anamorphic_squeeze,
                            1.0..=2.2,
                            1.0,
                            2,
                            "×",
                            "Vertikale Streckung der Bokeh-Scheiben (1.85× für 2× Anamorphot).",
                        );
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Optische Vignette",
                            &mut bk.optical_vignette,
                            0.0..=0.6,
                            0.12,
                            2,
                            "",
                            "Sanfte physikalische Randabdunklung passend zum Katzenaugen-Bokeh.",
                        );

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill_button(ui, &theme, "Tiefenkarte laden…", false).clicked() {
                                action = PanelAction::LoadDepthMapDialog;
                            }
                            if state.depth_map_name.is_some()
                                && pill_button(ui, &theme, "Entfernen", false).clicked()
                            {
                                action = PanelAction::ClearDepthMap;
                            }
                        });
                        if let Some(ref name) = state.depth_map_name {
                            ui.label(
                                RichText::new(format!("Aktive Tiefenkarte: {name}"))
                                    .small()
                                    .color(theme.c_accent()),
                            );
                        } else {
                            ui.label(
                                RichText::new("Tiefenkarte optional (.png/.jpg Graustufen). Schnittstelle für spätere KI-Tiefenschätzung vorbereitet.")
                                    .small()
                                    .color(theme.c_muted()),
                            );
                        }
                    });
            }
        },
    );

    // 5. Realistic Chromatic Aberration (7-Tap Spectral Lateral CA + Longitudinal LoCA)
    section_card(
        ui,
        &theme,
        "Chromatic Aberration (Spektral & LoCA)",
        Some("7-Tap spektrale Lateral-Dispersion + kantenabhängiges Purple/Green-Fringing im linearen Raum."),
        |ui| {
            let c_presets = ca_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &c_presets {
                    let active = state.recipe.chromatic_aberration.preset_id == preset.id
                        && state.recipe.chromatic_aberration.active == preset.params.active;
                    if pill_button(ui, &theme, &preset.label, active)
                        .on_hover_text(&preset.description)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let ca = &mut state.recipe.chromatic_aberration;
            if ui.checkbox(&mut ca.active, "Chromatic Aberration aktiv").changed() {
                if ca.active && ca.preset_id == "neutral" {
                    ca.preset_id = "custom".to_string();
                }
                changed = true;
            }
            if ca.active {
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Laterale Stärke (Spektral)",
                    &mut ca.lateral_strength,
                    0.0..=1.0,
                    0.35,
                    2,
                    "",
                    "Radiale Prismen-Dispersion zum Bildrand (energieerhaltend, ohne billigen RGB-Split).",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Rot / Cyan Versatz",
                    &mut ca.red_cyan,
                    -1.0..=1.0,
                    0.85,
                    2,
                    "",
                    "Langwellige Rot/Cyan-Dispersion.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Blau / Gelb Versatz",
                    &mut ca.blue_yellow,
                    -1.0..=1.0,
                    -0.95,
                    2,
                    "",
                    "Kurzwellige Blau/Gelb-Dispersion.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Randabfall (Exponent)",
                    &mut ca.radial_power,
                    1.0..=3.0,
                    2.0,
                    2,
                    "",
                    "Höhere Werte konzentrieren laterale CA stärker auf die äußersten Bildecken.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Longitudinale Fringes (LoCA)",
                    &mut ca.axial_strength,
                    0.0..=1.0,
                    0.25,
                    2,
                    "",
                    "Axiale Purple/Green-Farbsäume gezielt an kontrastreichen Spitzlichtkanten.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Kanten-Schwellwert",
                    &mut ca.axial_threshold,
                    0.15..=0.95,
                    0.45,
                    2,
                    "",
                    "Helligkeitsschwelle für Spitzlicht-Fringing.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Purple ↔ Grün Balance",
                    &mut ca.axial_purple_green,
                    -1.0..=1.0,
                    -0.25,
                    2,
                    "",
                    "-1.0 = klassisches Lila/Magenta-Fringing, +1.0 = Grün/Cyan-Saum.",
                ) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }

                egui::CollapsingHeader::new("Optisches Zentrum (Dezentrierung)")
                    .default_open(false)
                    .show(ui, |ui| {
                        if studio_slider_f32(ui, &theme, "Zentrum X", &mut ca.center_x, 0.3..=0.7, 0.5, 2, "", "") {
                            ca.preset_id = "custom".to_string();
                            changed = true;
                        }
                        if studio_slider_f32(ui, &theme, "Zentrum Y", &mut ca.center_y, 0.3..=0.7, 0.5, 2, "", "") {
                            ca.preset_id = "custom".to_string();
                            changed = true;
                        }
                    });
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
    action
}
