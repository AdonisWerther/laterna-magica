package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.components.StudioToggleRow
import kotlin.math.roundToInt

@Composable
fun GrainTab(state: StudioUiState, vm: StudioViewModel) {
    val ed = RecipeEditor(state.recipeJson)
    val grainActive = ed.getBool("runtime", "film_render", "grain", "active", default = true)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = "Physikalisches AgX-Filmkorn",
            subtitle = "Skaliert automatisch mit dem gewählten Filmformat (8mm–8×10\")."
        ) {
            StudioToggleRow(
                label = "Filmkorn aktiv",
                checked = grainActive,
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "film_render", "grain", "active") }
                }
            )

            if (grainActive) {
                StudioSlider(
                    label = "AgX-Kristallgröße",
                    value = ed.getFloat("runtime", "film_render", "grain", "agx_particle_area_um2", default = 0.2f),
                    valueRange = 0.04f..1.5f,
                    defaultValue = 0.2f,
                    unit = " µm²",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "grain", "agx_particle_area_um2") }
                    }
                )
                StudioSlider(
                    label = "Korn-Farbsättigung (Chroma)",
                    value = ed.getFloat("grain_style", "color_saturation", default = 1f) * 100f,
                    valueRange = 0f..150f,
                    defaultValue = 100f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct ->
                        vm.editRecipe { it.setFloat(pct / 100f, "grain_style", "color_saturation") }
                    }
                )
                StudioSlider(
                    label = "Korn-Weichheit (Blur)",
                    value = ed.getFloat("runtime", "film_render", "grain", "blur", default = 0.65f),
                    valueRange = 0f..2f,
                    defaultValue = 0.65f,
                    unit = " px",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "grain", "blur") }
                    }
                )
                StudioSlider(
                    label = "Farbwolken-Weichheit (8mm/16mm)",
                    value = ed.getFloat("runtime", "film_render", "grain", "blur_dye_clouds_um", default = 1.6f),
                    valueRange = 0f..4f,
                    defaultValue = 1.6f,
                    unit = " µm",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "grain", "blur_dye_clouds_um") }
                    }
                )
                StudioSlider(
                    label = "Acutance-Schärfung (Mult-USM)",
                    value = ed.getArrayFloat(1, "runtime", "film_render", "grain", "mult_usm", default = 1.1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1.1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setArrayFloat(1, v, "runtime", "film_render", "grain", "mult_usm") }
                    }
                )
                StudioToggleRow(
                    label = "Emulsions-Sublayers (Fein/Mittel/Grob)",
                    checked = ed.getBool("runtime", "film_render", "grain", "sublayers_active", default = true),
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "runtime", "film_render", "grain", "sublayers_active") }
                    }
                )
                StudioSlider(
                    label = "Sublayer-Anzahl",
                    value = ed.getInt("runtime", "film_render", "grain", "n_sub_layers", default = 1).toFloat(),
                    valueRange = 1f..3f,
                    defaultValue = 1f,
                    decimals = 0,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setInt(v.roundToInt().coerceIn(1, 3), "runtime", "film_render", "grain", "n_sub_layers")
                        }
                    }
                )
            }
        }

        if (grainActive) {
            StudioCard(
                title = "Verteilung & Mikrostruktur",
                subtitle = "Schatten-/Lichter-Ruhe und organisches Clumping."
            ) {
                val u0 = ed.getArrayFloat(0, "runtime", "film_render", "grain", "uniformity", default = 0.97f)
                StudioSlider(
                    label = "Uniformität (Lichter-Ruhe)",
                    value = u0,
                    valueRange = 0.5f..1f,
                    defaultValue = 0.97f,
                    decimals = 2,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setArrayFloat(0, v, "runtime", "film_render", "grain", "uniformity")
                            it.setArrayFloat(1, v, "runtime", "film_render", "grain", "uniformity")
                            it.setArrayFloat(2, v, "runtime", "film_render", "grain", "uniformity")
                        }
                    }
                )
                StudioSlider(
                    label = "Mikrostruktur-Stärke",
                    value = ed.getArrayFloat(0, "runtime", "film_render", "grain", "micro_structure", default = 0.2f),
                    valueRange = 0f..1f,
                    defaultValue = 0.2f,
                    onValueChange = { v ->
                        vm.editRecipe { it.setArrayFloat(0, v, "runtime", "film_render", "grain", "micro_structure") }
                    }
                )
                StudioSlider(
                    label = "Mikrostruktur-Größe",
                    value = ed.getArrayFloat(1, "runtime", "film_render", "grain", "micro_structure", default = 30f),
                    valueRange = 5f..100f,
                    defaultValue = 30f,
                    unit = " µm",
                    decimals = 0,
                    onValueChange = { v ->
                        vm.editRecipe { it.setArrayFloat(1, v, "runtime", "film_render", "grain", "micro_structure") }
                    }
                )
            }
        }
    }
}
