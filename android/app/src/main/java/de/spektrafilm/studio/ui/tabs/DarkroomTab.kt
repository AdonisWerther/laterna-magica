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
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trFmt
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
    val directNegScan = ed.getBool("direct_negative_scan", default = false)
    val printingActive = if (isPositive) forcePrintPos else (!scanFilm && !directNegScan)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = tr("darkroom.card_print_title"),
            subtitle = tr("darkroom.card_print_sub")
        ) {
            if (isPositive) {
                Text(
                    text = tr("darkroom.slide_hint"),
                    color = palette.secondary,
                    fontSize = 11.5.sp
                )
                StudioToggleRow(
                    label = tr("darkroom.force_print_positive"),
                    checked = forcePrintPos,
                    onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "force_print_positive") } }
                )
            } else {
                StudioToggleRow(
                    label = tr("darkroom.scan_direct"),
                    checked = scanFilm,
                    onCheckedChange = { b ->
                        vm.editRecipe {
                            it.setBool(b, "scan_film")
                            if (b) it.setBool(false, "direct_negative_scan")
                        }
                    }
                )
                StudioToggleRow(
                    label = "Negativ-Scan direkt invertieren",
                    checked = directNegScan,
                    onCheckedChange = { b ->
                        vm.editRecipe {
                            it.setBool(b, "direct_negative_scan")
                            if (b) it.setBool(false, "scan_film")
                        }
                    }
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
                        label = tr("darkroom.paper_auto_short"),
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
                            label = trFmt("darkroom.illuminant_short", "id" to illu),
                            selected = curIllu == illu,
                            onClick = { vm.editRecipe { it.setString(illu, "runtime", "enlarger", "illuminant") } }
                        )
                    }
                }

                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = tr("darkroom.print_exp"),
                    value = ed.getFloat("runtime", "enlarger", "print_exposure", default = 1f),
                    valueRange = 0.3f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "print_exposure") } }
                )
                StudioSlider(
                    label = tr("darkroom.y_filter"),
                    value = ed.getFloat("runtime", "enlarger", "y_filter_shift", default = 0f),
                    valueRange = -40f..40f,
                    defaultValue = 0f,
                    unit = " CC",
                    decimals = 1,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "y_filter_shift") } }
                )
                StudioSlider(
                    label = tr("darkroom.m_filter"),
                    value = ed.getFloat("runtime", "enlarger", "m_filter_shift", default = 0f),
                    valueRange = -40f..40f,
                    defaultValue = 0f,
                    unit = " CC",
                    decimals = 1,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "m_filter_shift") } }
                )
                StudioSlider(
                    label = tr("darkroom.enlarger_blur"),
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
                title = tr("darkroom.card_preflash_title"),
                subtitle = tr("darkroom.card_preflash_sub")
            ) {
                StudioSlider(
                    label = tr("darkroom.preflash"),
                    value = ed.getFloat("runtime", "enlarger", "preflash_exposure", default = 0f),
                    valueRange = 0f..0.25f,
                    defaultValue = 0f,
                    decimals = 3,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "runtime", "enlarger", "preflash_exposure") } }
                )
                val edfActive = ed.getBool("runtime", "enlarger", "diffusion_filter", "active", default = false)
                StudioToggleRow(
                    label = tr("darkroom.enlarger_diff"),
                    checked = edfActive,
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "runtime", "enlarger", "diffusion_filter", "active") }
                    }
                )
                if (edfActive) {
                    StudioSlider(
                        label = tr("darkroom.black_bloom"),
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
                    label = tr("darkroom.morph_active"),
                    checked = morphActive,
                    onCheckedChange = { b ->
                        vm.editRecipe { it.setBool(b, "runtime", "print_render", "density_curves_morph", "active") }
                    }
                )
                if (morphActive) {
                    StudioSlider(
                        label = tr("darkroom.morph_contrast"),
                        value = ed.getFloat("runtime", "print_render", "density_curves_morph", "gamma_factor", default = 1f),
                        valueRange = 0.5f..1.8f,
                        defaultValue = 1f,
                        unit = "×",
                        onValueChange = { v ->
                            vm.editRecipe { it.setFloat(v, "runtime", "print_render", "density_curves_morph", "gamma_factor") }
                        }
                    )
                    StudioSlider(
                        label = tr("darkroom.exhaustion"),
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

        // 3. Darkroom Split/Paper Toning (pointwise, LUT-compatible)
        if (state.catalog.toningPresets.isNotEmpty()) {
            StudioCard(
                title = "Dunkelkammer-Tonung",
                subtitle = "Sepia, Selen, Cyanotypie & benutzerdefinierte RGB-Gains"
            ) {
                val tonActive = ed.getBool("darkroom_toning", "active", default = false)
                val tonPresetId = ed.getString("darkroom_toning", "preset_id", default = "off")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for (tp in state.catalog.toningPresets) {
                        val sel = if (tp.id == "off") !tonActive else (tonActive && tonPresetId == tp.id)
                        PillChip(
                            label = tp.label,
                            selected = sel,
                            onClick = { vm.applyToningPreset(tp) }
                        )
                    }
                }
                if (tonActive) {
                    Spacer(Modifier.height(6.dp))
                    StudioSlider(
                        label = "Tonungs-Stärke",
                        value = ed.getFloat("darkroom_toning", "strength", default = 0.65f) * 100f,
                        valueRange = 0f..100f,
                        defaultValue = 65f,
                        unit = " %",
                        decimals = 0,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "darkroom_toning", "strength") } }
                    )
                    for ((idx, ch) in listOf(0 to "R", 1 to "G", 2 to "B")) {
                        StudioSlider(
                            label = "Schatten $ch",
                            value = ed.getArrayFloat(idx, "darkroom_toning", "shadow_tint", default = 1f),
                            valueRange = 0.1f..1.4f,
                            defaultValue = 1f,
                            onValueChange = { v ->
                                vm.editRecipe {
                                    it.setArrayFloat(idx, v, "darkroom_toning", "shadow_tint")
                                    it.setString("custom", "darkroom_toning", "preset_id")
                                }
                            }
                        )
                    }
                    for ((idx, ch) in listOf(0 to "R", 1 to "G", 2 to "B")) {
                        StudioSlider(
                            label = "Lichter $ch",
                            value = ed.getArrayFloat(idx, "darkroom_toning", "highlight_tint", default = 1f),
                            valueRange = 0.1f..1.4f,
                            defaultValue = 1f,
                            onValueChange = { v ->
                                vm.editRecipe {
                                    it.setArrayFloat(idx, v, "darkroom_toning", "highlight_tint")
                                    it.setString("custom", "darkroom_toning", "preset_id")
                                }
                            }
                        )
                    }
                }
            }
        }
    }
}
