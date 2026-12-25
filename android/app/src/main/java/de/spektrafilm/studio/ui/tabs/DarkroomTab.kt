package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DarkroomTab(state: StudioUiState, vm: StudioViewModel) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)
    val filmId = ed.getString("film_profile", default = "kodak_portra_400")
    val isPositive = state.catalog.films.firstOrNull { it.id == filmId }?.isPositive == true
    val forcePrintPos = ed.getBool("force_print_positive", default = false)
    val scanFilm = ed.getBool("scan_film", default = false)
    val printingActive = if (isPositive) forcePrintPos else !scanFilm

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = "Dunkelkammer-Papier & Vergrößerer",
            subtitle = "Farbvergrößerer mit dichroischen CMY-Filtern und echten Fotopapier-Profilen."
        ) {
            if (isPositive) {
                Text(
                    text = "Aktiver Film ist ein Diafilm (Positiv) — wird direkt positiv gescannt.",
                    color = palette.secondary,
                    fontSize = 11.5.sp
                )
                StudioToggleRow(
                    label = "Experten Cross-Process (auf Negativpapier abziehen)",
                    checked = forcePrintPos,
                    onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "force_print_positive") } }
                )
            } else {
                StudioToggleRow(
                    label = "Negativ direkt scannen (ohne Fotopapier)",
                    checked = scanFilm,
                    onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "scan_film") } }
                )
            }

            if (printingActive) {
                Spacer(Modifier.height(6.dp))
                val curPaper = ed.getString("print_profile", default = "")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    PillChip(
                        label = "Auto (Standard)",
                        selected = curPaper.isBlank(),
                        onClick = { vm.editRecipe { it.setString(null, "print_profile") } }
                    )
                    for (p in state.catalog.prints) {
                        PillChip(
                            label = p.displayName,
                            selected = curPaper == p.id,
                            onClick = { vm.editRecipe { it.setString(p.id, "print_profile") } }
                        )
                    }
                }

                Spacer(Modifier.height(8.dp))
                val curIllu = ed.getString("runtime", "enlarger", "illuminant", default = "TH-KG3")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for (illu in listOf("TH-KG3", "D50", "D55", "D65")) {
                        PillChip(
                            label = "Licht: $illu",
                            selected = curIllu == illu,
                            onClick = { vm.editRecipe { it.setString(illu, "runtime", "enlarger", "illuminant") } }
                        )
                    }
                }

                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = "Print-Belichtung",
                    value = ed.getFloat("runtime", "enlarger", "print_exposure", default = 1f),
                    valueRange = 0.3f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "print_exposure") } }
                )
                StudioSlider(
                    label = "Wärme (Y-Filter)",
                    value = ed.getFloat("runtime", "enlarger", "y_filter_shift", default = 0f),
                    valueRange = -40f..40f,
                    defaultValue = 0f,
                    unit = " CC",
                    decimals = 1,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "y_filter_shift") } }
                )
                StudioSlider(
                    label = "Tint (M-Filter)",
                    value = ed.getFloat("runtime", "enlarger", "m_filter_shift", default = 0f),
                    valueRange = -40f..40f,
                    defaultValue = 0f,
                    unit = " CC",
                    decimals = 1,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "m_filter_shift") } }
                )
                StudioSlider(
                    label = "Vergrößerer-Objektiv Blur",
                    value = ed.getFloat("runtime", "enlarger", "lens_blur", default = 0f),
                    valueRange = 0f..3f,
                    defaultValue = 0f,
                    unit = " px",
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "lens_blur") } }
                )
            }
        }

        if (printingActive) {
            StudioCard(
                title = "Vorbelichtung (Preflash) & Gradation",
                subtitle = "Papier-Preflash, Black-Blooming & Entwickler-Erschöpfung."
            ) {
                StudioSlider(
                    label = "Papier-Vorbelichtung (Preflash)",
                    value = ed.getFloat("runtime", "enlarger", "preflash_exposure", default = 0f),
                    valueRange = 0f..0.25f,
                    defaultValue = 0f,
                    decimals = 3,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "preflash_exposure") } }
                )
                val edfActive = ed.getBool("runtime", "enlarger", "diffusion_filter", "active", default = false)
                StudioToggleRow(
                    label = "Vergrößerer-Diffusion (Black-Blooming)",
                    checked = edfActive,
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "runtime", "enlarger", "diffusion_filter", "active") }
                    }
                )
                if (edfActive) {
                    StudioSlider(
                        label = "Black-Bloom Stärke",
                        value = ed.getFloat("runtime", "enlarger", "diffusion_filter", "strength", default = 0.5f),
                        valueRange = 0.05f..2f,
                        defaultValue = 0.5f,
                        onValueChange = { v ->
                            vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "diffusion_filter", "strength") }
                        }
                    )
                }

                val morphActive = ed.getBool("runtime", "print_render", "density_curves_morph", "active", default = false)
                StudioToggleRow(
                    label = "Papier-Gradations-Morphing aktiv",
                    checked = morphActive,
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "runtime", "print_render", "density_curves_morph", "active") }
                    }
                )
                if (morphActive) {
                    StudioSlider(
                        label = "Kontrast-Gradation",
                        value = ed.getFloat("runtime", "print_render", "density_curves_morph", "gamma_factor", default = 1f),
                        valueRange = 0.5f..1.8f,
                        defaultValue = 1f,
                        unit = "×",
                        onValueChange = { v ->
                            vm.editRecipe { it.setFloat(v, "runtime", "print_render", "density_curves_morph", "gamma_factor") }
                        }
                    )
                    StudioSlider(
                        label = "Entwickler-Erschöpfung",
                        value = ed.getFloat("runtime", "print_render", "density_curves_morph", "developer_exhaustion", default = 0f),
                        valueRange = 0f..1f,
                        defaultValue = 0f,
                        onValueChange = { v ->
                            vm.editRecipe { it.setFloat(v, "runtime", "print_render", "density_curves_morph", "developer_exhaustion") }
                        }
                    )
                }
            }
        }
    }
}
