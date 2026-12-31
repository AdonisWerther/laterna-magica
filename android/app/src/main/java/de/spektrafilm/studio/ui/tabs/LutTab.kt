package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.StudioCard
import de.spektrafilm.studio.ui.components.StudioSlider
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LutTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onImportLutClick: () -> Unit,
    onExportS9LutClick: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)
    val mode = ed.getString("mode", default = "spektrafilm")
    val lutId = ed.getString("lut", "lut_id", default = "")

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = tr("lut.card_mode_title"),
            subtitle = tr("lut.card_mode_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for ((id, key) in listOf(
                    "spektrafilm" to "app.mode_spektrafilm_only",
                    "spektrafilm_plus_lut" to "app.mode_film_lut",
                    "lut_plus_analog_optics" to "app.mode_lut_optics_full"
                )) {
                    PillChip(
                        label = tr(key),
                        selected = mode == id,
                        onClick = { vm.editRecipe { it.setString(id, "mode") } }
                    )
                }
            }
            Spacer(Modifier.height(8.dp))
            Text("Eingangsfarbraum (Override)", color = palette.textMuted, fontSize = 11.5.sp)
            Spacer(Modifier.height(4.dp))
            val csOverride = ed.getString("input_color_space_override", default = "")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for ((id, label) in listOf(
                    "" to "Auto",
                    "adobe_rgb" to "Adobe RGB",
                    "display_p3" to "Display P3",
                    "srgb" to "sRGB"
                )) {
                    PillChip(
                        label = label,
                        selected = csOverride == id,
                        onClick = {
                            vm.editRecipe {
                                it.setString(id.ifEmpty { null }, "input_color_space_override")
                            }
                        }
                    )
                }
            }
        }

        StudioCard(
            title = tr("lut.card_main_title"),
            subtitle = tr("lut.card_main_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Button(
                    onClick = onImportLutClick,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.accent,
                        contentColor = Color(0xFF100F0D)
                    )
                ) {
                    Text(tr("lut.import_mobile_btn"))
                }
                PillChip(
                    label = tr("lut.export_s9_mobile_btn"),
                    selected = false,
                    onClick = onExportS9LutClick
                )
            }

            if (state.catalog.luts.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    PillChip(
                        label = tr("lut.none_short"),
                        selected = lutId.isBlank(),
                        onClick = {
                            vm.editRecipe {
                                it.setString(null, "lut", "lut_id")
                                it.setString(null, "lut", "lut_name")
                            }
                        }
                    )
                    for (lut in state.catalog.luts) {
                        PillChip(
                            label = "${lut.displayName} (${lut.size}³)",
                            selected = lutId == lut.id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(lut.id, "lut", "lut_id")
                                    it.setString(lut.displayName, "lut", "lut_name")
                                    it.setString(lut.detectedSpace, "lut", "input_space")
                                    if (it.getString("mode", default = "spektrafilm") == "spektrafilm") {
                                        it.setString("spektrafilm_plus_lut", "mode")
                                    }
                                }
                            }
                        )
                    }
                }
            } else {
                Spacer(Modifier.height(6.dp))
                Text(
                    text = tr("lut.empty_mobile_hint"),
                    color = palette.textMuted,
                    fontSize = 11.5.sp
                )
            }

            if (mode != "spektrafilm") {
                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = tr("lut.strength"),
                    value = ed.getFloat("lut", "strength", default = 1f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 100f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct -> vm.editRecipe { it.setFloat(pct / 100f, "lut", "strength") } }
                )

                val curSpace = ed.getString("lut", "input_space", default = "srgb")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in listOf(
                        "srgb" to "sRGB",
                        "adobe_rgb" to "Adobe RGB",
                        "display_p3" to "Display P3",
                        "v_log" to "V-Log",
                        "s_log3" to "S-Log3",
                        "c_log3" to "C-Log3",
                        "n_log" to "N-Log",
                        "f_log2" to "F-Log2",
                        "apple_log" to "Apple Log"
                    )) {
                        PillChip(
                            label = label,
                            selected = curSpace.equals(id, ignoreCase = true) || curSpace.replace("_", "").equals(id.replace("_", ""), ignoreCase = true),
                            onClick = { vm.editRecipe { it.setString(id, "lut", "input_space") } }
                        )
                    }
                }

                if (mode == "spektrafilm_plus_lut") {
                    Spacer(Modifier.height(6.dp))
                    val placement = ed.getString("lut", "placement", default = "post_film")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PillChip(
                            label = tr("lut.pos_post"),
                            selected = placement == "post_film",
                            onClick = { vm.editRecipe { it.setString("post_film", "lut", "placement") } }
                        )
                        PillChip(
                            label = tr("lut.pos_pre"),
                            selected = placement == "pre_film",
                            onClick = { vm.editRecipe { it.setString("pre_film", "lut", "placement") } }
                        )
                    }
                }
            }
        }
    }
}
