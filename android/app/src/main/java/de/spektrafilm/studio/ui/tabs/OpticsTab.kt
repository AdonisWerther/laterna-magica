package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.components.StudioToggleRow

private val DIFFUSION_FAMILIES = listOf(
    "black_pro_mist" to "Black Pro Mist",
    "pro_mist" to "Pro Mist",
    "glimmerglass" to "Glimmerglass",
    "cinebloom" to "CineBloom"
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OpticsTab(state: StudioUiState, vm: StudioViewModel) {
    val ed = RecipeEditor(state.recipeJson)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (ed.getString("mode", default = "spektrafilm") == "lut_plus_analog_optics") {
            StudioCard(title = "Belichtung (LUT + Optik)") {
                StudioSlider(
                    label = "Belichtung",
                    value = ed.getFloat("runtime", "camera", "exposure_compensation_ev", default = 0f),
                    valueRange = -3f..3f,
                    defaultValue = 0f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "camera", "exposure_compensation_ev") }
                    }
                )
            }
        }

        // 1. Halation & Emulsion Scatter
        StudioCard(
            title = "Halation (Lichthof) & Streuung",
            subtitle = "Physikalische Lichthof-Reflexion & innere Emulsionsstreuung."
        ) {
            val halActive = ed.getBool("runtime", "film_render", "halation", "active", default = true)
            StudioToggleRow(
                label = "Halation & Streuung aktiv",
                checked = halActive,
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "film_render", "halation", "active") }
                }
            )
            if (halActive) {
                StudioSlider(
                    label = "Halation-Stärke",
                    value = ed.getFloat("runtime", "film_render", "halation", "halation_amount", default = 1f),
                    valueRange = 0f..3f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_amount") }
                    }
                )
                StudioSlider(
                    label = "Halation-Radius",
                    value = ed.getFloat("runtime", "film_render", "halation", "halation_spatial_scale", default = 1f),
                    valueRange = 0.2f..3f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_spatial_scale") }
                    }
                )
                StudioSlider(
                    label = "Emulsions-Streuung (Scatter)",
                    value = ed.getFloat("runtime", "film_render", "halation", "scatter_amount", default = 1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "scatter_amount") }
                    }
                )
                StudioSlider(
                    label = "Highlight-Boost",
                    value = ed.getFloat("runtime", "film_render", "halation", "boost_ev", default = 0f),
                    valueRange = 0f..3f,
                    defaultValue = 0f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "boost_ev") }
                    }
                )
            }
        }

        // 2. Camera Diffusion Filters
        StudioCard(
            title = "Kamera-Diffusionsfilter (Mist / Glow)",
            subtitle = "4 reale Filter-Familien mit 2D-PSF-Simulation."
        ) {
            val dfActive = ed.getBool("runtime", "camera", "diffusion_filter", "active", default = false)
            StudioToggleRow(
                label = "Diffusionsfilter aktiv",
                checked = dfActive,
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "camera", "diffusion_filter", "active") }
                }
            )
            if (dfActive) {
                val curFam = ed.getString("runtime", "camera", "diffusion_filter", "filter_family", default = "black_pro_mist")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in DIFFUSION_FAMILIES) {
                        PillChip(
                            label = label,
                            selected = curFam == id,
                            onClick = {
                                vm.editRecipe { it.setString(id, "runtime", "camera", "diffusion_filter", "filter_family") }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                StudioSlider(
                    label = "Filterstärke (Stop)",
                    value = ed.getFloat("runtime", "camera", "diffusion_filter", "strength", default = 0.5f),
                    valueRange = 0.05f..2f,
                    defaultValue = 0.5f,
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "camera", "diffusion_filter", "strength") }
                    }
                )
                StudioSlider(
                    label = "Halo-Wärme",
                    value = ed.getFloat("runtime", "camera", "diffusion_filter", "halo_warmth", default = 0f),
                    valueRange = -1f..1.5f,
                    defaultValue = 0f,
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "camera", "diffusion_filter", "halo_warmth") }
                    }
                )
            }
        }

        // 3. Lens Optics & S24 JPG / AI Art Softening
        StudioCard(
            title = "Objektiv-Optik & S24 / KI-Kunst Glättung",
            subtitle = "Nimmt Smartphone-JPGs und KI-Kunst die überschärfte digitale Kante."
        ) {
            StudioSlider(
                label = "Objektiv-Weichheit (Filmebene)",
                value = ed.getFloat("runtime", "camera", "lens_blur_um", default = 0f),
                valueRange = 0f..25f,
                defaultValue = 0f,
                unit = " µm",
                decimals = 1,
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "runtime", "camera", "lens_blur_um") }
                }
            )
            StudioSlider(
                label = "Digitale Entschärfung",
                value = ed.getFloat("preconditioning", "softening_sigma", default = 0f),
                valueRange = 0f..2.5f,
                defaultValue = 0f,
                unit = " px",
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "preconditioning", "softening_sigma") }
                }
            )
            StudioSlider(
                label = "Spitzlicht-Schutz (Headroom)",
                value = ed.getFloat("preconditioning", "highlight_headroom", default = 0f),
                valueRange = 0f..1f,
                defaultValue = 0f,
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "preconditioning", "highlight_headroom") }
                }
            )
        }
    }
}
