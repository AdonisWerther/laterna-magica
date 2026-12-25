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
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LutTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onImportLutClick: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)
    val mode = ed.getString("mode", default = "spektrafilm")
    val lutId = ed.getString("lut", "lut_id", default = "")

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = "Workflow-Modus",
            subtitle = "Kombiniere deine Lumix S9 / LUMIX Lab LUT ohne Qualitätsverlust in 100% Originalauflösung."
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for ((id, label) in listOf(
                    "spektrafilm" to "Nur Spektrafilm",
                    "spektrafilm_plus_lut" to "Film + LUT",
                    "lut_plus_analog_optics" to "LUT + Analog-Optik"
                )) {
                    PillChip(
                        label = label,
                        selected = mode == id,
                        onClick = { vm.editRecipe { it.setString(id, "mode") } }
                    )
                }
            }
        }

        StudioCard(
            title = "Lumix LUT (.cube / .vlt)",
            subtitle = "Unterstützt 33³ Lumix S9 .cube-Dateien und 17³ .vlt-Dateien."
        ) {
            Button(
                onClick = onImportLutClick,
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.accent,
                    contentColor = Color(0xFF100F0D)
                )
            ) {
                Text(".cube / .vlt vom Handy laden…")
            }

            if (state.catalog.luts.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    PillChip(
                        label = "Keine LUT",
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
                    text = "Noch keine LUT importiert — lade deine .cube oder .vlt aus Downloads / LUMIX Lab.",
                    color = palette.textMuted,
                    fontSize = 11.5.sp
                )
            }

            if (mode != "spektrafilm") {
                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = "LUT-Stärke",
                    value = ed.getFloat("lut", "strength", default = 1f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 100f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct -> vm.editRecipe { it.setFloat(pct / 100f, "lut", "strength") } }
                )

                val curSpace = ed.getString("lut", "input_space", default = "Srgb")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in listOf(
                        "Srgb" to "sRGB / Standard",
                        "AdobeRgb" to "Adobe RGB",
                        "VLog" to "Panasonic V-Log"
                    )) {
                        PillChip(
                            label = label,
                            selected = curSpace.equals(id, ignoreCase = true),
                            onClick = { vm.editRecipe { it.setString(id, "lut", "input_space") } }
                        )
                    }
                }

                if (mode == "spektrafilm_plus_lut") {
                    Spacer(Modifier.height(6.dp))
                    val placement = ed.getString("lut", "placement", default = "post_film")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PillChip(
                            label = "Position: Nach Film",
                            selected = placement == "post_film",
                            onClick = { vm.editRecipe { it.setString("post_film", "lut", "placement") } }
                        )
                        PillChip(
                            label = "Position: Vor Film",
                            selected = placement == "pre_film",
                            onClick = { vm.editRecipe { it.setString("pre_film", "lut", "placement") } }
                        )
                    }
                }
            }
        }
    }
}
