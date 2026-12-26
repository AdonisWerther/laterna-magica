package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.components.StudioToggleRow
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trCatalog

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ScannerTab(state: StudioUiState, vm: StudioViewModel) {
    val ed = RecipeEditor(state.recipeJson)
    val curPreset = ed.getString("scanner_fx", "preset_id", default = "neutral")

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 1. Lab Scanner Presets
        StudioCard(
            title = tr("scanner.card_preset_title"),
            subtitle = tr("scanner.card_preset_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.scannerPresets) {
                    PillChip(
                        label = trCatalog("catalog.scanner.${preset.id}.short", preset.label),
                        selected = curPreset == preset.id,
                        onClick = { vm.applyScannerPreset(preset) }
                    )
                }
            }
        }

        // 2. Scan Blur & USM
        StudioCard(
            title = tr("scanner.card_optics_title"),
            subtitle = tr("scanner.card_optics_sub")
        ) {
            StudioSlider(
                label = tr("scanner.lens_blur"),
                value = ed.getFloat("runtime", "scanner", "lens_blur", default = 0f),
                valueRange = 0f..3f,
                defaultValue = 0f,
                unit = " px",
                onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "scanner", "lens_blur") } }
            )
            StudioSlider(
                label = tr("scanner.usm_radius"),
                value = ed.getArrayFloat(0, "runtime", "scanner", "unsharp_mask", default = 0.7f),
                valueRange = 0f..2.5f,
                defaultValue = 0.7f,
                unit = " px",
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(0, v, "runtime", "scanner", "unsharp_mask") } }
            )
            StudioSlider(
                label = tr("scanner.usm_amount"),
                value = ed.getArrayFloat(1, "runtime", "scanner", "unsharp_mask", default = 0.7f),
                valueRange = 0f..2f,
                defaultValue = 0.7f,
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(1, v, "runtime", "scanner", "unsharp_mask") } }
            )
        }

        // 3. Scanner Photonic Light Noise & Glare
        StudioCard(
            title = tr("scanner.card_noise_title"),
            subtitle = tr("scanner.card_noise_sub")
        ) {
            StudioSlider(
                label = tr("scanner.light_noise"),
                value = ed.getFloat("scanner_fx", "light_noise_amount", default = 0f) * 100f,
                valueRange = 0f..100f,
                defaultValue = 0f,
                unit = " %",
                decimals = 0,
                onValueChange = { pct ->
                    vm.editRecipe {
                        it.setFloat(pct / 100f, "scanner_fx", "light_noise_amount")
                        it.setString("custom", "scanner_fx", "preset_id")
                    }
                }
            )
            StudioSlider(
                label = tr("scanner.shadow_noise"),
                value = ed.getFloat("scanner_fx", "shadow_noise_amount", default = 0f) * 100f,
                valueRange = 0f..100f,
                defaultValue = 0f,
                unit = " %",
                decimals = 0,
                onValueChange = { pct ->
                    vm.editRecipe {
                        it.setFloat(pct / 100f, "scanner_fx", "shadow_noise_amount")
                        it.setString("custom", "scanner_fx", "preset_id")
                    }
                }
            )
            StudioSlider(
                label = tr("scanner.chroma_noise"),
                value = ed.getFloat("scanner_fx", "chroma_noise_ratio", default = 0.3f) * 100f,
                valueRange = 0f..100f,
                defaultValue = 30f,
                unit = " %",
                decimals = 0,
                onValueChange = { pct ->
                    vm.editRecipe { it.setFloat(pct / 100f, "scanner_fx", "chroma_noise_ratio") }
                }
            )

            val glareActive = ed.getBool("runtime", "print_render", "glare", "active", default = true)
            StudioToggleRow(
                label = tr("scanner.glare_active"),
                checked = glareActive,
                onCheckedChange = { b ->
                    vm.editRecipe {
                        it.setBool(b, "runtime", "film_render", "glare", "active")
                        it.setBool(b, "runtime", "print_render", "glare", "active")
                    }
                }
            )
            if (glareActive) {
                StudioSlider(
                    label = tr("scanner.glare_pct"),
                    value = ed.getFloat("runtime", "print_render", "glare", "percent", default = 0.03f),
                    valueRange = 0f..0.5f,
                    defaultValue = 0.03f,
                    unit = " %",
                    decimals = 3,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "runtime", "film_render", "glare", "percent")
                            it.setFloat(v, "runtime", "print_render", "glare", "percent")
                        }
                    }
                )
                StudioSlider(
                    label = tr("scanner.glare_rough"),
                    value = ed.getFloat("runtime", "print_render", "glare", "roughness", default = 0.7f),
                    valueRange = 0f..2f,
                    defaultValue = 0.7f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "runtime", "film_render", "glare", "roughness")
                            it.setFloat(v, "runtime", "print_render", "glare", "roughness")
                        }
                    }
                )
                StudioSlider(
                    label = tr("scanner.glare_blur"),
                    value = ed.getFloat("runtime", "print_render", "glare", "blur", default = 0.5f),
                    valueRange = 0f..5f,
                    defaultValue = 0.5f,
                    unit = " px",
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "runtime", "film_render", "glare", "blur")
                            it.setFloat(v, "runtime", "print_render", "glare", "blur")
                        }
                    }
                )
            }
        }

        // 4. White & Black Calibration
        StudioCard(title = tr("scanner.card_cal_title")) {
            StudioToggleRow(
                label = tr("scanner.white_cal"),
                checked = ed.getBool("runtime", "scanner", "white_correction", default = false),
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "runtime", "scanner", "white_correction") } }
            )
            StudioToggleRow(
                label = tr("scanner.black_cal"),
                checked = ed.getBool("runtime", "scanner", "black_correction", default = false),
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "runtime", "scanner", "black_correction") } }
            )
        }
    }
}
