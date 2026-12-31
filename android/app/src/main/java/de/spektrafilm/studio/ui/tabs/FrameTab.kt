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
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trCatalog
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

private val FRAME_ASPECTS = listOf(
    "original" to "app.original",
    "ratio1x1" to "1:1",
    "ratio4x5" to "4:5",
    "ratio5x4" to "5:4",
    "ratio3x2" to "3:2",
    "ratio2x3" to "2:3",
    "ratio4x3" to "4:3",
    "ratio3x4" to "3:4",
    "ratio7x6" to "7:6",
    "ratio6x7" to "6:7",
    "ratio16x9" to "16:9",
    "ratio9x16" to "9:16",
    "x_pan" to "XPan",
    "ratio6x12" to "6×12",
    "ratio6x17" to "6×17",
    "din_a" to "DIN A",
    "din_a_portrait" to "DIN A Hoch",
    "cinema_academy" to "Academy",
    "cinema_flat" to "Flat 1.85",
    "cinema_scope" to "Scope 2.39",
    "polaroid600" to "Polaroid 600",
    "instax_mini" to "Instax Mini",
    "instax_square" to "Instax Square",
    "instax_wide" to "Instax Wide"
)

private val FRAME_STYLES = listOf(
    "classic" to "Klassisch",
    "negative_carrier" to "Carrier",
    "film_strip35mm" to "35mm",
    "slide_mount" to "Dia"
)

private val QUICK_FRAME_COLORS = listOf(
    "frame.color_warm_white" to Triple(247, 244, 236),
    "frame.color_pure_white" to Triple(250, 250, 248),
    "frame.color_cream" to Triple(242, 235, 220),
    "frame.color_ivory" to Triple(238, 234, 225),
    "frame.color_slate" to Triple(42, 44, 48),
    "frame.color_black" to Triple(20, 21, 23)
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
    val frameStyle = ed.getString("paper_frame", "style", default = "classic")
    val rotation = ed.getString("rotation", default = "deg0")

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 0. Non-destructive 90° Rotation Card
        StudioCard(
            title = "Rotation (90°)",
            subtitle = "Verlustfreie Drehung vor Optik, Film & Rahmen"
        ) {
            val rotLabel = when (rotation) {
                "deg90" -> "90°"
                "deg180" -> "180°"
                "deg270" -> "270°"
                else -> "0°"
            }
            Text("Aktuell: $rotLabel", color = palette.accent, fontSize = 11.5.sp)
            Spacer(Modifier.height(6.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(label = "-90°", selected = false, onClick = { vm.rotate90("ccw") })
                PillChip(label = "+90°", selected = false, onClick = { vm.rotate90("cw") })
                PillChip(label = "180°", selected = false, onClick = { vm.rotate90("180") })
                PillChip(label = "0° Reset", selected = rotation == "deg0", onClick = { vm.rotate90("reset") })
            }
        }

        StudioCard(
            title = tr("frame.card_preset_title"),
            subtitle = tr("frame.card_preset_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.framePresets) {
                    val pAct = preset.paramsJson.optBoolean("active", false)
                    PillChip(
                        label = trCatalog("catalog.frame.${preset.id}.label", preset.label),
                        selected = presetId == preset.id && active == pAct,
                        onClick = { vm.applyFramePreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            StudioToggleRow(
                label = tr("frame.active"),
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
                label = if (state.canvasCardShadow) tr("frame.preview_shadow_on") else tr("frame.preview_shadow_off"),
                selected = state.canvasCardShadow,
                onClick = { vm.toggleCanvasCardShadow() }
            )
        }

        if (active) {
            StudioCard(
                title = tr("frame.card_geom_title"),
                subtitle = tr("frame.card_geom_sub")
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in FRAME_STYLES) {
                        PillChip(
                            label = label,
                            selected = frameStyle == id,
                            onClick = {
                                vm.editRecipe {
                                    it.setString(id, "paper_frame", "style")
                                    it.setString("custom", "paper_frame", "preset_id")
                                }
                            }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, lblOrKey) in FRAME_ASPECTS) {
                        val lbl = if (lblOrKey.startsWith("app.")) tr(lblOrKey) else lblOrKey
                        PillChip(
                            label = lbl,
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
                        label = tr("frame.fit_contain"),
                        selected = fitMode == "contain",
                        onClick = {
                            vm.editRecipe {
                                it.setString("contain", "paper_frame", "fit_mode")
                                it.setString("custom", "paper_frame", "preset_id")
                            }
                        }
                    )
                    PillChip(
                        label = tr("frame.fit_cover"),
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
                    label = tr("frame.thickness"),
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
                    label = tr("frame.bottom_chin"),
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
                title = tr("frame.card_mat_title"),
                subtitle = tr("frame.card_mat_sub")
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, key) in listOf(
                        "selected_paper" to "frame.color_selected_paper",
                        "paper_tinted" to "frame.color_tinted",
                        "custom_color" to "frame.color_custom"
                    )) {
                        PillChip(
                            label = tr(key),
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
                        for ((key, rgb) in QUICK_FRAME_COLORS) {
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
                                    label = tr(key),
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
                        label = tr("frame.color_r"),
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
                        label = tr("frame.color_g"),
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
                        label = tr("frame.color_b"),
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
                Text(tr("frame.surface_label"), color = palette.textMuted, fontSize = 11.5.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, key) in listOf(
                        "baryta_fiber" to "frame.finish_baryta",
                        "rc_pearl" to "frame.finish_rc_pearl",
                        "instant_gloss" to "frame.finish_instant_gloss",
                        "matte_cotton" to "frame.finish_matte_cotton"
                    )) {
                        PillChip(
                            label = tr(key),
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
                    label = tr("frame.texture"),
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
                    label = tr("frame.inner_bevel"),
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
