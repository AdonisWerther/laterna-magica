package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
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

private val FRAME_ASPECTS = listOf(
    "original" to "Original",
    "ratio1x1" to "1:1",
    "ratio4x5" to "4:5",
    "ratio5x4" to "5:4",
    "ratio3x2" to "3:2",
    "ratio2x3" to "2:3",
    "ratio4x3" to "4:3",
    "ratio16x9" to "16:9",
    "polaroid600" to "Polaroid 600",
    "instax_mini" to "Instax Mini",
    "instax_square" to "Instax Square",
    "instax_wide" to "Instax Wide"
)

private val QUICK_FRAME_COLORS = listOf(
    "Warmweiß" to Triple(247, 244, 236),
    "Reinweiß" to Triple(250, 250, 248),
    "Creme" to Triple(242, 235, 220),
    "Elfenbein" to Triple(238, 234, 225),
    "Schiefer" to Triple(42, 44, 48),
    "Schwarz" to Triple(20, 21, 23)
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FrameTab(state: StudioUiState, vm: StudioViewModel) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)
    val active = ed.getBool("paper_frame", "active", default = false)
    val presetId = ed.getString("paper_frame", "preset_id", default = "off")
    val aspect = ed.getString("paper_frame", "aspect_ratio", default = "original")
    val fitMode = ed.getString("paper_frame", "fit_mode", default = "contain")
    val colorMode = ed.getString("paper_frame", "color_mode", default = "selected_paper")
    val finish = ed.getString("paper_frame", "surface_finish", default = "baryta_fiber")

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        StudioCard(
            title = "Fotopapier-Rahmen & Sofortbild",
            subtitle = "Echter Fotopapier-Rand aus dem gewählten Papier oder Polaroid / Instax Format (100% Fotoauflösung)."
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.framePresets) {
                    val pAct = preset.paramsJson.optBoolean("active", false)
                    PillChip(
                        label = preset.label,
                        selected = presetId == preset.id && active == pAct,
                        onClick = { vm.applyFramePreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            StudioToggleRow(
                label = "Fotopapier-Rahmen aktiv",
                checked = active,
                onCheckedChange = { b ->
                    vm.editRecipe {
                        it.setBool(b, "paper_frame", "active")
                        if (b && presetId == "off") {
                            it.setString("custom", "paper_frame", "preset_id")
                        }
                    }
                }
            )
            PillChip(
                label = if (state.canvasCardShadow) "Vorschau-Schatten an" else "Vorschau-Schatten aus",
                selected = state.canvasCardShadow,
                onClick = { vm.toggleCanvasCardShadow() }
            )
        }

        if (active) {
            StudioCard(
                title = "Seitenformat & Randdicke",
                subtitle = "Foto wird nie herunterskaliert — Zuschneiden (Cover) oder Einpassen (Contain)."
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in FRAME_ASPECTS) {
                        PillChip(
                            label = label,
                            selected = aspect == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "paper_frame", "aspect_ratio")
                                    it.setString("custom", "paper_frame", "preset_id")
                                    when (id) {
                                        "polaroid600" -> {
                                            it.setString("cover", "paper_frame", "fit_mode")
                                            it.setFloat(0.063f, "paper_frame", "border_thickness")
                                            it.setFloat(0.190f, "paper_frame", "bottom_chin_extra")
                                            it.setString("instant_gloss", "paper_frame", "surface_finish")
                                        }
                                        "instax_mini" -> {
                                            it.setString("cover", "paper_frame", "fit_mode")
                                            it.setFloat(0.087f, "paper_frame", "border_thickness")
                                            it.setFloat(0.260f, "paper_frame", "bottom_chin_extra")
                                            it.setString("instant_gloss", "paper_frame", "surface_finish")
                                        }
                                        "instax_square" -> {
                                            it.setString("cover", "paper_frame", "fit_mode")
                                            it.setFloat(0.081f, "paper_frame", "border_thickness")
                                            it.setFloat(0.210f, "paper_frame", "bottom_chin_extra")
                                            it.setString("instant_gloss", "paper_frame", "surface_finish")
                                        }
                                        "instax_wide" -> {
                                            it.setString("cover", "paper_frame", "fit_mode")
                                            it.setFloat(0.072f, "paper_frame", "border_thickness")
                                            it.setFloat(0.210f, "paper_frame", "bottom_chin_extra")
                                            it.setString("instant_gloss", "paper_frame", "surface_finish")
                                        }
                                    }
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PillChip(
                        label = "Einpassen (Ganz)",
                        selected = fitMode == "contain",
                        onClick = {
                            vm.editRecipe {
                                it.setString("contain", "paper_frame", "fit_mode")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                    PillChip(
                        label = "Zuschneiden (Fenster)",
                        selected = fitMode == "cover",
                        onClick = {
                            vm.editRecipe {
                                it.setString("cover", "paper_frame", "fit_mode")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                }
                Spacer(Modifier.height(6.dp))

                StudioSlider(
                    label = "Randdicke (Seite & Oben)",
                    value = ed.getFloat("paper_frame", "border_thickness", default = 0.055f) * 100f,
                    valueRange = 0f..35f,
                    defaultValue = 5.5f,
                    unit = " %",
                    decimals = 1,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat((v / 100f).coerceIn(0f, 0.35f), "paper_frame", "border_thickness")
                            it.setString("custom", "paper_frame", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = "Unterer Zusatzrand",
                    value = ed.getFloat("paper_frame", "bottom_chin_extra", default = 0f) * 100f,
                    valueRange = 0f..35f,
                    defaultValue = 0f,
                    unit = " %",
                    decimals = 1,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat((v / 100f).coerceIn(0f, 0.35f), "paper_frame", "bottom_chin_extra")
                            it.setString("custom", "paper_frame", "preset_id")
                        }
                    }
                )
            }

            StudioCard(
                title = "Papier-Farbe & Oberfläche",
                subtitle = "Nutzt den gemessenen Papierweiß-Ton des aktiven Fotopapiers oder eine freie Rahmenfarbe."
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in listOf(
                        "selected_paper" to "Gewähltes Papier",
                        "paper_tinted" to "Papier getönt",
                        "custom_color" to "Freie Farbe"
                    )) {
                        PillChip(
                            label = label,
                            selected = colorMode == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "paper_frame", "color_mode")
                                    it.setString("custom", "paper_frame", "preset_id")
                                }
                            }
                        )
                    }
                }

                if (colorMode != "selected_paper") {
                    Spacer(Modifier.height(8.dp))
                    val cr = ed.getArrayInt(0, "paper_frame", "custom_color_srgb", default = 246)
                    val cg = ed.getArrayInt(1, "paper_frame", "custom_color_srgb", default = 243)
                    val cb = ed.getArrayInt(2, "paper_frame", "custom_color_srgb", default = 236)

                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        for ((name, rgb) in QUICK_FRAME_COLORS) {
                            val sel = cr == rgb.first && cg == rgb.second && cb == rgb.third
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .clickable {
                                        vm.editRecipe {
                                            it.setArrayInt(0, rgb.first, "paper_frame", "custom_color_srgb")
                                            it.setArrayInt(1, rgb.second, "paper_frame", "custom_color_srgb")
                                            it.setArrayInt(2, rgb.third, "paper_frame", "custom_color_srgb")
                                            it.setString("custom", "paper_frame", "preset_id")
                                        }
                                    }
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(16.dp)
                                        .background(Color(rgb.first, rgb.second, rgb.third), CircleShape)
                                        .border(1.5.dp, if (sel) palette.accent else palette.border, CircleShape)
                                )
                                PillChip(
                                    label = name,
                                    selected = sel,
                                    onClick = {
                                        vm.editRecipe {
                                            it.setArrayInt(0, rgb.first, "paper_frame", "custom_color_srgb")
                                            it.setArrayInt(1, rgb.second, "paper_frame", "custom_color_srgb")
                                            it.setArrayInt(2, rgb.third, "paper_frame", "custom_color_srgb")
                                            it.setString("custom", "paper_frame", "preset_id")
                                        }
                                    }
                                )
                            }
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    StudioSlider(
                        label = "Farbe Rot (R)",
                        value = cr.toFloat(),
                        valueRange = 0f..255f,
                        defaultValue = 246f,
                        decimals = 0,
                        onValueChange = { v ->
                            vm.editRecipe {
                                it.setArrayInt(0, v.toInt().coerceIn(0, 255), "paper_frame", "custom_color_srgb")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                    StudioSlider(
                        label = "Farbe Grün (G)",
                        value = cg.toFloat(),
                        valueRange = 0f..255f,
                        defaultValue = 243f,
                        decimals = 0,
                        onValueChange = { v ->
                            vm.editRecipe {
                                it.setArrayInt(1, v.toInt().coerceIn(0, 255), "paper_frame", "custom_color_srgb")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                    StudioSlider(
                        label = "Farbe Blau (B)",
                        value = cb.toFloat(),
                        valueRange = 0f..255f,
                        defaultValue = 236f,
                        decimals = 0,
                        onValueChange = { v ->
                            vm.editRecipe {
                                it.setArrayInt(2, v.toInt().coerceIn(0, 255), "paper_frame", "custom_color_srgb")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                }

                Spacer(Modifier.height(8.dp))
                Text("Papier-Oberfläche", color = palette.textMuted, fontSize = 11.5.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in listOf(
                        "baryta_fiber" to "Baryt-Faser",
                        "rc_pearl" to "PE-Perle",
                        "instant_gloss" to "Sofortbild-Glanz",
                        "matte_cotton" to "Baumwoll-Matt"
                    )) {
                        PillChip(
                            label = label,
                            selected = finish == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "paper_frame", "surface_finish")
                                    it.setString("custom", "paper_frame", "preset_id")
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                StudioSlider(
                    label = "Papierstruktur / Faser",
                    value = ed.getFloat("paper_frame", "paper_texture", default = 0.35f),
                    valueRange = 0f..1f,
                    defaultValue = 0.35f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "paper_frame", "paper_texture")
                            it.setString("custom", "paper_frame", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = "Vertiefte Bildfenster-Kante",
                    value = ed.getFloat("paper_frame", "inner_bevel", default = 0.35f),
                    valueRange = 0f..1f,
                    defaultValue = 0.35f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "paper_frame", "inner_bevel")
                            it.setString("custom", "paper_frame", "preset_id")
                        }
                    }
                )
            }
        }
    }
}
