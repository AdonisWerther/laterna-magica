package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.components.StudioToggleRow
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trCatalog
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

private val LEAK_EDGES = listOf(
    "right" to "defects.edge_right",
    "left" to "defects.edge_left",
    "top" to "defects.edge_top",
    "bottom" to "defects.edge_bottom",
    "corner_top_left" to "defects.edge_tl",
    "corner_bottom_right" to "defects.edge_br",
    "vertical_hinge_band" to "defects.edge_hinge",
    "sprocket_edge" to "defects.edge_sprocket"
)

private val DEFECT_POLARITIES = listOf(
    "auto" to "defects.pol_auto",
    "bright" to "defects.pol_bright",
    "dark" to "defects.pol_dark",
    "mixed" to "defects.pol_mixed"
)

private val LEAK_STYLES = listOf(
    "classic_warm" to "Classic Warm",
    "white_overexposure" to "White Burn",
    "sprocket_holes" to "Sprocket Holes",
    "prism_spectrum" to "Prism Spectrum",
    "soft_haze" to "Soft Haze"
)

private val VHS_PRESETS = listOf(
    "pristine", "good", "worn", "bad", "ruined",
    "dry-caps", "dirty-heads", "mistracked", "stretched",
    "humid-attic", "phone-buzz", "ham-radio", "am-station",
    "ground-loop", "magnet-screen", "magnet-head", "dimmer"
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DefectsTab(state: StudioUiState, vm: StudioViewModel) {
    val ed = RecipeEditor(state.recipeJson)
    val palette = LocalDarkroomPalette.current

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 1. Pre-Film Spectral Camera Light Leaks
        StudioCard(
            title = tr("defects.card_leaks_title"),
            subtitle = tr("defects.card_leaks_sub")
        ) {
            val llActive = ed.getBool("analog_defects", "light_leaks", "active", default = false)
            val llPresetId = ed.getString("analog_defects", "light_leaks", "preset_id", default = "off")
            val llEdge = ed.getString("analog_defects", "light_leaks", "edge", default = "right")

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.lightLeakPresets) {
                    val pAct = preset.paramsJson.optBoolean("active", false)
                    PillChip(
                        label = trCatalog("catalog.leak.${preset.id}.label", preset.label),
                        selected = llPresetId == preset.id && llActive == pAct,
                        onClick = { vm.applyLightLeakPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                StudioToggleRow(
                    label = tr("defects.leaks_active"),
                    checked = llActive,
                    onCheckedChange = { b ->
                        vm.editRecipe {
                            it.setBool(b, "analog_defects", "light_leaks", "active")
                            if (b && llPresetId == "off") {
                                it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                            }
                        }
                    }
                )
            }

            if (llActive) {
                PillChip(
                    label = tr("defects.reroll"),
                    selected = false,
                    onClick = { vm.randomizeLightLeakSeed() }
                )
                StudioToggleRow(
                    label = tr("defects.auto_seed"),
                    checked = ed.getBool("analog_defects", "light_leaks", "auto_randomize_seed", default = true),
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "analog_defects", "light_leaks", "auto_randomize_seed") }
                    }
                )
                Spacer(Modifier.height(6.dp))

                Text(tr("defects.edge_label"), color = palette.textMuted, fontSize = 11.5.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, key) in LEAK_EDGES) {
                        PillChip(
                            label = tr(key),
                            selected = llEdge == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "analog_defects", "light_leaks", "edge")
                                    it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                val llStyle = ed.getString("analog_defects", "light_leaks", "style", default = "classic_warm")
                Text("Lichtleck-Stil", color = palette.textMuted, fontSize = 11.5.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in LEAK_STYLES) {
                        PillChip(
                            label = label,
                            selected = llStyle == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "analog_defects", "light_leaks", "style")
                                    it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))

                StudioSlider(
                    label = tr("defects.leaks_intensity"),
                    value = ed.getFloat("analog_defects", "light_leaks", "intensity", default = 0.55f),
                    valueRange = 0f..2f,
                    defaultValue = 0.55f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "intensity")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.leaks_pos"),
                    value = ed.getFloat("analog_defects", "light_leaks", "position", default = 0.5f),
                    valueRange = 0f..1f,
                    defaultValue = 0.5f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "position")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.leaks_width"),
                    value = ed.getFloat("analog_defects", "light_leaks", "width", default = 0.28f),
                    valueRange = 0.05f..0.85f,
                    defaultValue = 0.28f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "width")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.leaks_warmth"),
                    value = ed.getFloat("analog_defects", "light_leaks", "warmth", default = -0.15f),
                    valueRange = -1f..1f,
                    defaultValue = -0.15f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "warmth")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.leaks_flare"),
                    value = ed.getFloat("analog_defects", "light_leaks", "flare_spread", default = 0.25f),
                    valueRange = 0f..1f,
                    defaultValue = 0.25f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "flare_spread")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.leaks_roughness"),
                    value = ed.getFloat("analog_defects", "light_leaks", "organic_roughness", default = 0.55f),
                    valueRange = 0f..1f,
                    defaultValue = 0.55f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "light_leaks", "organic_roughness")
                            it.setString("custom", "analog_defects", "light_leaks", "preset_id")
                        }
                    }
                )
            }
        }

        // 2. Post-Film Procedural Emulsion Scratches, Dust & Hair
        StudioCard(
            title = tr("defects.card_scratch_title"),
            subtitle = tr("defects.card_scratch_sub")
        ) {
            val scActive = ed.getBool("analog_defects", "scratches", "active", default = false)
            val scPresetId = ed.getString("analog_defects", "scratches", "preset_id", default = "off")
            val scPol = ed.getString("analog_defects", "scratches", "polarity", default = "auto")

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.scratchPresets) {
                    val pAct = preset.paramsJson.optBoolean("active", false)
                    PillChip(
                        label = trCatalog("catalog.scratch.${preset.id}.label", preset.label),
                        selected = scPresetId == preset.id && scActive == pAct,
                        onClick = { vm.applyScratchPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            StudioToggleRow(
                label = tr("defects.scratch_active"),
                checked = scActive,
                onCheckedChange = { b ->
                    vm.editRecipe {
                        it.setBool(b, "analog_defects", "scratches", "active")
                        if (b && scPresetId == "off") {
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                }
            )

            if (scActive) {
                PillChip(
                    label = tr("defects.reroll"),
                    selected = false,
                    onClick = { vm.randomizeScratchSeed() }
                )
                StudioToggleRow(
                    label = tr("defects.auto_seed"),
                    checked = ed.getBool("analog_defects", "scratches", "auto_randomize_seed", default = true),
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "analog_defects", "scratches", "auto_randomize_seed") }
                    }
                )
                Spacer(Modifier.height(6.dp))

                Text(tr("defects.polarity_label"), color = palette.textMuted, fontSize = 11.5.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, key) in DEFECT_POLARITIES) {
                        PillChip(
                            label = tr(key),
                            selected = scPol == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "analog_defects", "scratches", "polarity")
                                    it.setString("custom", "analog_defects", "scratches", "preset_id")
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))

                StudioSlider(
                    label = tr("defects.scratch_density"),
                    value = ed.getFloat("analog_defects", "scratches", "scratch_density", default = 0.30f),
                    valueRange = 0f..1f,
                    defaultValue = 0.30f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "scratch_density")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.scratch_intensity"),
                    value = ed.getFloat("analog_defects", "scratches", "scratch_intensity", default = 0.55f),
                    valueRange = 0f..1f,
                    defaultValue = 0.55f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "scratch_intensity")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.scratch_width"),
                    value = ed.getFloat("analog_defects", "scratches", "scratch_width", default = 1.0f),
                    valueRange = 0.25f..2.5f,
                    defaultValue = 1.0f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "scratch_width")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.scratch_color"),
                    value = ed.getFloat("analog_defects", "scratches", "emulsion_color_scratches", default = 0.45f),
                    valueRange = 0f..1f,
                    defaultValue = 0.45f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "emulsion_color_scratches")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.dust_density"),
                    value = ed.getFloat("analog_defects", "scratches", "dust_density", default = 0.35f),
                    valueRange = 0f..1f,
                    defaultValue = 0.35f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "dust_density")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("defects.hair_fibers"),
                    value = ed.getFloat("analog_defects", "scratches", "hair_fibers", default = 0.20f),
                    valueRange = 0f..1f,
                    defaultValue = 0.20f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "analog_defects", "scratches", "hair_fibers")
                            it.setString("custom", "analog_defects", "scratches", "preset_id")
                        }
                    }
                )
            }
        }

        // 3. Textures & Aging (Wasserflecken, Chemie-Schlieren, Knicke, Papierfaser)
        if (state.catalog.texturePresets.isNotEmpty()) {
            StudioCard(
                title = "Texturen & Alterung",
                subtitle = "B&W-sichere Wasserflecken, Knicke & Papierfaser"
            ) {
                val txActive = ed.getBool("analog_defects", "textures", "active", default = false)
                val txPresetId = ed.getString("analog_defects", "textures", "preset_id", default = "off")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for (preset in state.catalog.texturePresets) {
                        val pAct = preset.paramsJson.optBoolean("active", false)
                        PillChip(
                            label = preset.label,
                            selected = txPresetId == preset.id && txActive == pAct,
                            onClick = { vm.applyTexturePreset(preset) }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                StudioToggleRow(
                    label = "Texturen aktiv",
                    checked = txActive,
                    onCheckedChange = { b ->
                        vm.editRecipe {
                            it.setBool(b, "analog_defects", "textures", "active")
                            if (b && txPresetId == "off") it.setString("custom", "analog_defects", "textures", "preset_id")
                        }
                    }
                )
                if (txActive) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PillChip(label = tr("defects.reroll"), selected = false, onClick = { vm.randomizeTextureSeed() })
                    }
                    StudioToggleRow(
                        label = tr("defects.auto_seed"),
                        checked = ed.getBool("analog_defects", "textures", "auto_randomize_seed", default = true),
                        onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "analog_defects", "textures", "auto_randomize_seed") } }
                    )
                    StudioSlider(label = "Wasserflecken", value = ed.getFloat("analog_defects", "textures", "water_stains", default = 0f), valueRange = 0f..1f, defaultValue = 0f, onValueChange = { v -> vm.editRecipe { it.setFloat(v, "analog_defects", "textures", "water_stains") } })
                    StudioSlider(label = "Chemie-Schlieren", value = ed.getFloat("analog_defects", "textures", "chemical_stains", default = 0f), valueRange = 0f..1f, defaultValue = 0f, onValueChange = { v -> vm.editRecipe { it.setFloat(v, "analog_defects", "textures", "chemical_stains") } })
                    StudioSlider(label = "Knicke", value = ed.getFloat("analog_defects", "textures", "paper_creases", default = 0f), valueRange = 0f..1f, defaultValue = 0f, onValueChange = { v -> vm.editRecipe { it.setFloat(v, "analog_defects", "textures", "paper_creases") } })
                    StudioSlider(label = "Papierfaser", value = ed.getFloat("analog_defects", "textures", "paper_grain", default = 0f), valueRange = 0f..1f, defaultValue = 0f, onValueChange = { v -> vm.editRecipe { it.setFloat(v, "analog_defects", "textures", "paper_grain") } })
                }
            }
        }

        // 4. Unified Analog Video (VHS-Phys / ntsc-rs + CRT for Photos)
        StudioCard(
            title = "Analog-Video & VHS (Foto)",
            subtitle = "Physikalisches VHS-Phys & ntsc-rs + CRT auch für Standbilder"
        ) {
            val avEnabled = ed.getBool("analog_video", "enabled", default = false)
            val avModel = ed.getString("analog_video", "model", default = "vhs_phys")
            StudioToggleRow(
                label = "Analog-Video aktiv",
                checked = avEnabled,
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "analog_video", "enabled") } }
            )
            if (avEnabled) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PillChip(label = "VHS-Phys", selected = avModel == "vhs_phys", onClick = { vm.editRecipe { it.setString("vhs_phys", "analog_video", "model") } })
                    PillChip(label = "ntsc-rs + CRT", selected = avModel == "ntsc_rs", onClick = { vm.editRecipe { it.setString("ntsc_rs", "analog_video", "model") } })
                }
                Spacer(Modifier.height(6.dp))
                if (avModel == "vhs_phys") {
                    val vpPreset = ed.getString("analog_video", "vhs_phys", "preset", default = "worn")
                    val vpStd = ed.getString("analog_video", "vhs_phys", "standard", default = "ntsc")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (p in VHS_PRESETS) {
                            PillChip(label = p, selected = vpPreset == p, onClick = { vm.editRecipe { it.setString(p, "analog_video", "vhs_phys", "preset") } })
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for ((id, lbl) in listOf("ntsc" to "NTSC", "pal" to "PAL", "pal60" to "PAL-60")) {
                            PillChip(label = lbl, selected = vpStd == id, onClick = { vm.editRecipe { it.setString(id, "analog_video", "vhs_phys", "standard") } })
                        }
                    }
                } else {
                    val tpPreset = ed.getString("analog_video", "tape", "preset", default = "vhs_good")
                    val tpSpeed = ed.getString("analog_video", "tape", "tape_speed", default = "sp")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (p in listOf("clean", "vhs_good", "vhs_worn", "vhs_damaged")) {
                            PillChip(label = p.replace("_", " "), selected = tpPreset == p, onClick = { vm.editRecipe { it.setString(p, "analog_video", "tape", "preset") } })
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (sp in listOf("sp", "lp", "ep")) {
                            PillChip(label = sp.uppercase(), selected = tpSpeed == sp, onClick = { vm.editRecipe { it.setString(sp, "analog_video", "tape", "tape_speed") } })
                        }
                    }
                    StudioSlider(label = "Verschleiß", value = ed.getFloat("analog_video", "tape", "wear", default = 1f), valueRange = 0f..3f, defaultValue = 1f, unit = "×", onValueChange = { v -> vm.editRecipe { it.setFloat(v, "analog_video", "tape", "wear") } })
                    StudioToggleRow(label = "CRT aktiv", checked = ed.getBool("analog_video", "crt", "enabled", default = true), onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "analog_video", "crt", "enabled") } })
                    StudioSlider(label = "Scanlines", value = ed.getFloat("analog_video", "crt", "scanline_strength", default = 0.15f) * 100f, valueRange = 0f..100f, defaultValue = 15f, unit = " %", decimals = 0, onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "analog_video", "crt", "scanline_strength") } })
                    StudioSlider(label = "Wölbung", value = ed.getFloat("analog_video", "crt", "curvature", default = 0.08f) * 100f, valueRange = 0f..100f, defaultValue = 8f, unit = " %", decimals = 0, onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "analog_video", "crt", "curvature") } })
                    StudioSlider(label = "Bloom", value = ed.getFloat("analog_video", "crt", "bloom", default = 0.15f) * 100f, valueRange = 0f..100f, defaultValue = 15f, unit = " %", decimals = 0, onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "analog_video", "crt", "bloom") } })
                }
            }
        }
    }
}
