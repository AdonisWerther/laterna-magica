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
    }
}
