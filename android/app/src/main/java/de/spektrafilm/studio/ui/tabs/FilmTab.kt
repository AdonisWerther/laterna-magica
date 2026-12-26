package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.FilmBadge
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.components.StudioToggleRow
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import kotlin.math.abs

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FilmTab(state: StudioUiState, vm: StudioViewModel) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)
    val filmActive = ed.getBool("film_active", default = true)
    val selectedFilmId = ed.getString("film_profile", default = "kodak_portra_400")
    val activeFilm = if (filmActive) state.catalog.films.firstOrNull { it.id == selectedFilmId } else null

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 1. Film stock catalog with category chips & badges
        StudioCard(
            title = "Filmmaterial (Emulsion)",
            subtitle = "Gemessene spektrale Filmprofile — Diafilme scannen automatisch positiv."
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (cat in listOf("Alle", "Farbnegativ", "Dia", "Kino", "S/W")) {
                    PillChip(
                        label = cat,
                        selected = state.filmCategoryFilter == cat,
                        onClick = { vm.selectFilmCategory(cat) }
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            StudioToggleRow(
                label = "Sample-Profile ([APPROX], z. B. CineStill / LomoChrome) anzeigen",
                checked = state.showApproximateFilms,
                onCheckedChange = { vm.setShowApproximateFilms(it) }
            )
            Spacer(Modifier.height(6.dp))

            val filtered = state.catalog.films.filter {
                (state.showApproximateFilms || !it.isApproximate) &&
                    (state.filmCategoryFilter == "Alle" || it.category == state.filmCategoryFilter)
            }
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = "Kein Film (Original)",
                    selected = !filmActive,
                    onClick = { vm.selectFilmStock("none") }
                )
                for (film in filtered) {
                    val approxTag = if (film.isApproximate) " [APPROX]" else ""
                    val overrideTag = if (film.isUserOverride) " ★" else ""
                    val label = "${film.displayName}$approxTag$overrideTag"
                    PillChip(
                        label = label,
                        selected = filmActive && film.id == selectedFilmId,
                        onClick = { vm.selectFilmStock(film.id) }
                    )
                }
            }

            if (activeFilm != null) {
                Spacer(Modifier.height(8.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    FilmBadge(activeFilm.badge)
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = if (activeFilm.isPositive) {
                            "Diafilm aktiv — direkter Positiv-Scan (keine Invertierung)"
                        } else {
                            activeFilm.displayName
                        },
                        color = if (activeFilm.isPositive) Color(0xFF68C6E8) else palette.textMuted,
                        fontSize = 11.5.sp
                    )
                }
            }
        }

        // 2. All 12 Physical Film Formats (8mm to 8x10") + continuous mm slider
        StudioCard(
            title = "Filmformat (8mm bis 8×10\")",
            subtitle = "Skaliert Korn, Halation, Streuung & Optik physikalisch nach Bildbreite in mm."
        ) {
            val currentMm = ed.getFloat("runtime", "camera", "film_format_mm", default = 36f)
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (fmt in state.catalog.formats) {
                    PillChip(
                        label = fmt.shortLabel,
                        selected = abs(currentMm - fmt.widthMm) < 0.35f,
                        onClick = {
                            vm.editRecipe {
                                it.setFloat(fmt.widthMm, "runtime", "camera", "film_format_mm")
                                it.setFloat(fmt.recommendedLensBlurUm, "runtime", "camera", "lens_blur_um")
                                if (fmt.widthMm < 15f) {
                                    it.setArrayFloat(0, 0.55f, "runtime", "scanner", "unsharp_mask")
                                    it.setArrayFloat(1, 0.25f, "runtime", "scanner", "unsharp_mask")
                                }
                            }
                        }
                    )
                }
            }
            Spacer(Modifier.height(8.dp))
            StudioSlider(
                label = "Bildbreite (stufenlos)",
                value = currentMm,
                valueRange = 4.5f..240f,
                defaultValue = 36f,
                unit = " mm",
                decimals = 1,
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "runtime", "camera", "film_format_mm") }
                }
            )
        }

        // 3. Camera Exposure, Auto-EV & Push/Pull Gamma
        StudioCard(title = "Belichtung & Push/Pull") {
            StudioSlider(
                label = "Belichtungskorrektur",
                value = ed.getFloat("runtime", "camera", "exposure_compensation_ev", default = 0f),
                valueRange = -4f..4f,
                defaultValue = 0f,
                unit = " EV",
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "runtime", "camera", "exposure_compensation_ev") }
                }
            )
            StudioToggleRow(
                label = "Auto-Belichtung (Kamera-Messung)",
                checked = ed.getBool("runtime", "camera", "auto_exposure", default = true),
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "camera", "auto_exposure") }
                }
            )
            StudioSlider(
                label = "Push / Pull Gamma",
                value = ed.getFloat("runtime", "film_render", "density_curve_gamma", default = 1f),
                valueRange = 0.5f..1.8f,
                defaultValue = 1f,
                unit = "×",
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "runtime", "film_render", "density_curve_gamma") }
                }
            )
        }

        // 4. Chemical DIR Couplers
        StudioCard(
            title = "DIR-Koppler (Chemie & Acutance)",
            subtitle = "Farbreinheit (Interlayer) und chemische Kantenschärfe (Same-Layer)."
        ) {
            val dirActive = ed.getBool("runtime", "film_render", "dir_couplers", "active", default = true)
            StudioToggleRow(
                label = "DIR-Koppler aktiv",
                checked = dirActive,
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "film_render", "dir_couplers", "active") }
                }
            )
            if (dirActive) {
                StudioSlider(
                    label = "Gesamtstärke",
                    value = ed.getFloat("runtime", "film_render", "dir_couplers", "amount", default = 1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "dir_couplers", "amount") }
                    }
                )
                StudioSlider(
                    label = "Interlayer (Farbtrennung)",
                    value = ed.getFloat("runtime", "film_render", "dir_couplers", "inhibition_interlayer", default = 1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "dir_couplers", "inhibition_interlayer") }
                    }
                )
                StudioSlider(
                    label = "Same-Layer (Mikrokontrast)",
                    value = ed.getFloat("runtime", "film_render", "dir_couplers", "inhibition_samelayer", default = 1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "dir_couplers", "inhibition_samelayer") }
                    }
                )
            }
        }
    }
}
