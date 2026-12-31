package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
import de.spektrafilm.studio.ui.i18n.trCatalog
import de.spektrafilm.studio.ui.i18n.trFmt
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

private val DIFFUSION_FAMILIES = listOf(
    "black_pro_mist" to "Black Pro Mist",
    "pro_mist" to "Pro Mist",
    "glimmerglass" to "Glimmerglass",
    "cinebloom" to "CineBloom"
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OpticsTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onPickDepthMapClick: () -> Unit
) {
    val ed = RecipeEditor(state.recipeJson)
    val palette = LocalDarkroomPalette.current

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (ed.getString("mode", default = "spektrafilm") == "lut_plus_analog_optics") {
            StudioCard(title = tr("optics.exp_card_title")) {
                StudioSlider(
                    label = tr("optics.exp_label"),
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
            title = tr("optics.hal_card_title"),
            subtitle = tr("optics.hal_card_sub")
        ) {
            val halActive = ed.getBool("runtime", "film_render", "halation", "active", default = true)
            val halAmt = ed.getFloat("runtime", "film_render", "halation", "halation_amount", default = 1f)
            val halScale = ed.getFloat("runtime", "film_render", "halation", "halation_spatial_scale", default = 1f)
            if (state.catalog.halationPresets.isNotEmpty()) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for (preset in state.catalog.halationPresets) {
                        val pActive = preset.rawJson.optBoolean("active", true)
                        val pAmt = preset.rawJson.optDouble("halation_amount", 1.0).toFloat()
                        val pScale = preset.rawJson.optDouble("halation_spatial_scale", 1.5).toFloat()
                        val sel = if (pActive) {
                            halActive && kotlin.math.abs(halAmt - pAmt) < 0.05f && kotlin.math.abs(halScale - pScale) < 0.1f
                        } else {
                            !halActive
                        }
                        PillChip(
                            label = trCatalog("catalog.halation.${preset.id}.label", preset.label),
                            selected = sel,
                            onClick = { vm.applyHalationPreset(preset) }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
            }
            StudioToggleRow(
                label = tr("optics.hal_active"),
                checked = halActive,
                onCheckedChange = { b ->
                    vm.editRecipe { it.setBool(b, "runtime", "film_render", "halation", "active") }
                }
            )
            if (halActive) {
                StudioSlider(
                    label = tr("optics.hal_amount"),
                    value = halAmt,
                    valueRange = 0f..4f,
                    defaultValue = 1.5f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_amount") }
                    }
                )
                StudioSlider(
                    label = tr("optics.hal_radius"),
                    value = halScale,
                    valueRange = 0.2f..6f,
                    defaultValue = 2.2f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_spatial_scale") }
                    }
                )
                StudioSlider(
                    label = tr("optics.hal_boost"),
                    value = ed.getFloat("runtime", "film_render", "halation", "boost_ev", default = 0f),
                    valueRange = 0f..4f,
                    defaultValue = 1.2f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "boost_ev") }
                    }
                )
                StudioSlider(
                    label = tr("optics.hal_protect"),
                    value = ed.getFloat("runtime", "film_render", "halation", "protect_ev", default = 2.2f),
                    valueRange = 0.5f..5f,
                    defaultValue = 2.2f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "protect_ev") }
                    }
                )
                StudioSlider(
                    label = tr("optics.hal_scatter"),
                    value = ed.getFloat("runtime", "film_render", "halation", "scatter_amount", default = 1f),
                    valueRange = 0f..2.5f,
                    defaultValue = 1f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "scatter_amount") }
                    }
                )
            }
        }

        // 2. Camera Diffusion Filters
        StudioCard(
            title = tr("optics.diff_card_title"),
            subtitle = tr("optics.diff_card_sub")
        ) {
            val dfActive = ed.getBool("runtime", "camera", "diffusion_filter", "active", default = false)
            StudioToggleRow(
                label = tr("optics.diff_active"),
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
                    label = tr("optics.diff_strength"),
                    value = ed.getFloat("runtime", "camera", "diffusion_filter", "strength", default = 0.5f),
                    valueRange = 0.05f..2f,
                    defaultValue = 0.5f,
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "camera", "diffusion_filter", "strength") }
                    }
                )
                StudioSlider(
                    label = tr("optics.diff_warmth"),
                    value = ed.getFloat("runtime", "camera", "diffusion_filter", "halo_warmth", default = 0f),
                    valueRange = -1f..1.5f,
                    defaultValue = 0f,
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "camera", "diffusion_filter", "halo_warmth") }
                    }
                )
            }
        }

        // 3. Lens Optics & Smartphone / AI Art Softening
        StudioCard(
            title = tr("optics.lens_card_title"),
            subtitle = tr("optics.lens_card_sub")
        ) {
            StudioSlider(
                label = tr("optics.lens_blur"),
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
                label = tr("optics.pre_blur"),
                value = ed.getFloat("preconditioning", "softening_sigma", default = 0f),
                valueRange = 0f..2.5f,
                defaultValue = 0f,
                unit = " px",
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "preconditioning", "softening_sigma") }
                }
            )
            StudioSlider(
                label = tr("optics.headroom"),
                value = ed.getFloat("preconditioning", "highlight_headroom", default = 0f),
                valueRange = 0f..1f,
                defaultValue = 0f,
                onValueChange = { v ->
                    vm.editRecipe { it.setFloat(v, "preconditioning", "highlight_headroom") }
                }
            )
        }

        // 4. Vintage & Swirly Bokeh
        StudioCard(
            title = tr("optics.bokeh_card_title"),
            subtitle = tr("optics.bokeh_card_sub")
        ) {
            val bkActive = ed.getBool("vintage_bokeh", "active", default = false)
            val curStyle = ed.getString("vintage_bokeh", "style", default = "helios_swirl")
            val depthSrc = ed.getString("vintage_bokeh", "depth_source", default = "radial_zone")

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.bokehPresets) {
                    val pActive = preset.paramsJson.optBoolean("active", true)
                    val pStyle = preset.paramsJson.optString("style", "")
                    val isSelected = if (pActive) {
                        bkActive && curStyle == pStyle
                    } else {
                        !bkActive
                    }
                    PillChip(
                        label = trCatalog("catalog.bokeh.${preset.id}.label", preset.label),
                        selected = isSelected,
                        onClick = { vm.applyBokehPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            StudioToggleRow(
                label = tr("optics.bokeh_active"),
                checked = bkActive,
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "vintage_bokeh", "active") } }
            )

            if (bkActive) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillChip(
                        label = if (state.focusPickMode) tr("optics.focus_tap_active") else tr("optics.focus_tap_btn"),
                        selected = state.focusPickMode,
                        onClick = { vm.toggleFocusPickMode() }
                    )
                    PillChip(
                        label = if (state.showFocusOverlay) tr("optics.focus_ring_on") else tr("optics.focus_ring_off"),
                        selected = state.showFocusOverlay,
                        onClick = { vm.setShowFocusOverlay(!state.showFocusOverlay) }
                    )
                }
                Spacer(Modifier.height(6.dp))

                StudioSlider(
                    label = tr("optics.bokeh_strength"),
                    value = ed.getFloat("vintage_bokeh", "blur_strength", default = 0.016f),
                    valueRange = 0f..0.04f,
                    defaultValue = 0.016f,
                    decimals = 3,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "blur_strength") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_swirl"),
                    value = ed.getFloat("vintage_bokeh", "swirl_amount", default = 0.78f),
                    valueRange = 0f..1f,
                    defaultValue = 0.78f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "swirl_amount") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_ring"),
                    value = ed.getFloat("vintage_bokeh", "ring_strength", default = 0.15f),
                    valueRange = -0.5f..1f,
                    defaultValue = 0.15f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "ring_strength") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_highlight"),
                    value = ed.getFloat("vintage_bokeh", "highlight_boost", default = 0.65f),
                    valueRange = 0f..2f,
                    defaultValue = 0.65f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "highlight_boost") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_focus_radius"),
                    value = ed.getFloat("vintage_bokeh", "focus_radius", default = 0.24f),
                    valueRange = 0f..0.85f,
                    defaultValue = 0.24f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_radius") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_falloff"),
                    value = ed.getFloat("vintage_bokeh", "falloff", default = 0.32f),
                    valueRange = 0.05f..0.90f,
                    defaultValue = 0.32f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "falloff") } }
                )

                if (depthSrc == "external_map") {
                    StudioSlider(
                        label = tr("optics.bokeh_focus_depth"),
                        value = ed.getFloat("vintage_bokeh", "focus_depth", default = 0.35f),
                        valueRange = 0f..1f,
                        defaultValue = 0.35f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_depth") } }
                    )
                    StudioToggleRow(
                        label = tr("optics.bokeh_invert_depth"),
                        checked = ed.getBool("vintage_bokeh", "invert_depth", default = false),
                        onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "vintage_bokeh", "invert_depth") } }
                    )
                } else {
                    StudioSlider(
                        label = tr("optics.bokeh_focus_x"),
                        value = ed.getFloat("vintage_bokeh", "focus_x", default = 0.5f),
                        valueRange = 0f..1f,
                        defaultValue = 0.5f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_x") } }
                    )
                    StudioSlider(
                        label = tr("optics.bokeh_focus_y"),
                        value = ed.getFloat("vintage_bokeh", "focus_y", default = 0.5f),
                        valueRange = 0f..1f,
                        defaultValue = 0.5f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_y") } }
                    )
                }

                StudioSlider(
                    label = tr("optics.bokeh_zone_aspect"),
                    value = ed.getFloat("vintage_bokeh", "zone_aspect", default = 1.0f),
                    valueRange = 0.3f..3.0f,
                    defaultValue = 1.0f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "zone_aspect") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_zone_angle"),
                    value = ed.getFloat("vintage_bokeh", "zone_angle_deg", default = 0f),
                    valueRange = -90f..90f,
                    defaultValue = 0f,
                    unit = "°",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "zone_angle_deg") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_anamorphic"),
                    value = ed.getFloat("vintage_bokeh", "anamorphic_squeeze", default = 1.0f),
                    valueRange = 1.0f..2.2f,
                    defaultValue = 1.0f,
                    unit = "×",
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "anamorphic_squeeze") } }
                )
                StudioSlider(
                    label = tr("optics.bokeh_vignette"),
                    value = ed.getFloat("vintage_bokeh", "optical_vignette", default = 0.12f),
                    valueRange = 0f..0.6f,
                    defaultValue = 0.12f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "optical_vignette") } }
                )

                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillChip(
                        label = tr("optics.depth_load_btn"),
                        selected = false,
                        onClick = onPickDepthMapClick
                    )
                    if (state.depthMapName != null) {
                        PillChip(
                            label = tr("optics.depth_clear_btn"),
                            selected = false,
                            onClick = { vm.clearDepthMap() }
                        )
                    }
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    text = state.depthMapName?.let { trFmt("optics.depth_active_label", "name" to it) }
                        ?: tr("optics.depth_hint"),
                    color = if (state.depthMapName != null) palette.accent else palette.textMuted,
                    fontSize = 11.sp
                )
            }
        }

        // 5. Realistic Chromatic Aberration
        StudioCard(
            title = tr("optics.ca_card_title"),
            subtitle = tr("optics.ca_card_sub")
        ) {
            val caActive = ed.getBool("chromatic_aberration", "active", default = false)
            val caPresetId = ed.getString("chromatic_aberration", "preset_id", default = "neutral")

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (preset in state.catalog.caPresets) {
                    val pAct = preset.paramsJson.optBoolean("active", false)
                    PillChip(
                        label = trCatalog("catalog.ca.${preset.id}.label", preset.label),
                        selected = caPresetId == preset.id && caActive == pAct,
                        onClick = { vm.applyCaPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            StudioToggleRow(
                label = tr("optics.ca_active"),
                checked = caActive,
                onCheckedChange = { b ->
                    vm.editRecipe {
                        it.setBool(b, "chromatic_aberration", "active")
                        if (b && caPresetId == "neutral") it.setString("custom", "chromatic_aberration", "preset_id")
                    }
                }
            )
            if (caActive) {
                StudioSlider(
                    label = tr("optics.ca_lateral"),
                    value = ed.getFloat("chromatic_aberration", "lateral_strength", default = 0.35f),
                    valueRange = 0f..1f,
                    defaultValue = 0.35f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "lateral_strength")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_red_cyan"),
                    value = ed.getFloat("chromatic_aberration", "red_cyan", default = 0.85f),
                    valueRange = -1f..1f,
                    defaultValue = 0.85f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "red_cyan")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_blue_yellow"),
                    value = ed.getFloat("chromatic_aberration", "blue_yellow", default = -0.95f),
                    valueRange = -1f..1f,
                    defaultValue = -0.95f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "blue_yellow")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_radial_power"),
                    value = ed.getFloat("chromatic_aberration", "radial_power", default = 2.0f),
                    valueRange = 1f..3f,
                    defaultValue = 2.0f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "radial_power")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_axial"),
                    value = ed.getFloat("chromatic_aberration", "axial_strength", default = 0.25f),
                    valueRange = 0f..1f,
                    defaultValue = 0.25f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "axial_strength")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_threshold"),
                    value = ed.getFloat("chromatic_aberration", "axial_threshold", default = 0.45f),
                    valueRange = 0.15f..0.95f,
                    defaultValue = 0.45f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "axial_threshold")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )
                StudioSlider(
                    label = tr("optics.ca_balance"),
                    value = ed.getFloat("chromatic_aberration", "axial_purple_green", default = -0.25f),
                    valueRange = -1f..1f,
                    defaultValue = -0.25f,
                    onValueChange = { v ->
                        vm.editRecipe {
                            it.setFloat(v, "chromatic_aberration", "axial_purple_green")
                            it.setString("custom", "chromatic_aberration", "preset_id")
                        }
                    }
                )

                var showOpticalCenter by remember { mutableStateOf(false) }
                Spacer(Modifier.height(4.dp))
                val oc = tr("optics.ca_center_short")
                PillChip(
                    label = if (showOpticalCenter) "$oc ▲" else "$oc ▼",
                    selected = showOpticalCenter,
                    onClick = { showOpticalCenter = !showOpticalCenter }
                )
                if (showOpticalCenter) {
                    Spacer(Modifier.height(4.dp))
                    StudioSlider(
                        label = tr("optics.ca_center_x"),
                        value = ed.getFloat("chromatic_aberration", "center_x", default = 0.5f),
                        valueRange = 0.3f..0.7f,
                        defaultValue = 0.5f,
                        onValueChange = { v ->
                            vm.editRecipe {
                                it.setFloat(v, "chromatic_aberration", "center_x")
                                it.setString("custom", "chromatic_aberration", "preset_id")
                            }
                        }
                    )
                    StudioSlider(
                        label = tr("optics.ca_center_y"),
                        value = ed.getFloat("chromatic_aberration", "center_y", default = 0.5f),
                        valueRange = 0.3f..0.7f,
                        defaultValue = 0.5f,
                        onValueChange = { v ->
                            vm.editRecipe {
                                it.setFloat(v, "chromatic_aberration", "center_y")
                                it.setString("custom", "chromatic_aberration", "preset_id")
                            }
                        }
                    )
                }
            }
        }

        // 6. Creative Optics (Vignette, Soft Focus / Pro-Mist, Blur Vignette)
        StudioCard(
            title = "Kreative Optik",
            subtitle = "Vignette, Orton/Soft-Focus & Randunschärfe"
        ) {
            val coActive = ed.getBool("creative_optics", "active", default = false)
            StudioToggleRow(
                label = "Kreative Optik aktiv",
                checked = coActive,
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "creative_optics", "active") } }
            )
            if (coActive) {
                StudioSlider(
                    label = "Vignette",
                    value = ed.getFloat("creative_optics", "vignette_amount", default = 0f) * 100f,
                    valueRange = -100f..100f,
                    defaultValue = 0f,
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "creative_optics", "vignette_amount") } }
                )
                StudioSlider(
                    label = "Mittelpunkt",
                    value = ed.getFloat("creative_optics", "vignette_midpoint", default = 0.5f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 50f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "creative_optics", "vignette_midpoint") } }
                )
                StudioSlider(
                    label = "Weichheit",
                    value = ed.getFloat("creative_optics", "vignette_feather", default = 0.6f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 60f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "creative_optics", "vignette_feather") } }
                )
                StudioSlider(
                    label = "Soft Focus",
                    value = ed.getFloat("creative_optics", "soft_focus_amount", default = 0f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 0f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "creative_optics", "soft_focus_amount") } }
                )
                StudioSlider(
                    label = "Soft-Focus Radius",
                    value = ed.getFloat("creative_optics", "soft_focus_radius", default = 0.014f),
                    valueRange = 0.004f..0.045f,
                    defaultValue = 0.014f,
                    decimals = 3,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "creative_optics", "soft_focus_radius") } }
                )
                StudioSlider(
                    label = "Blur-Vignette",
                    value = ed.getFloat("creative_optics", "blur_vignette_amount", default = 0f) * 100f,
                    valueRange = 0f..100f,
                    defaultValue = 0f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v / 100f, "creative_optics", "blur_vignette_amount") } }
                )
            }
        }

        // 7. Optical UV / IR Cut Filters
        StudioCard(
            title = "UV / IR-Sperrfilter",
            subtitle = "Spektrale Bandbegrenzung vor der Emulsion"
        ) {
            val uvStr = ed.getArrayFloat(0, "runtime", "camera", "filter_uv", default = 0f)
            val uvCut = ed.getArrayFloat(1, "runtime", "camera", "filter_uv", default = 410f)
            val irStr = ed.getArrayFloat(0, "runtime", "camera", "filter_ir", default = 0f)
            val irCut = ed.getArrayFloat(1, "runtime", "camera", "filter_ir", default = 675f)
            StudioSlider(
                label = "UV-Stärke",
                value = uvStr,
                valueRange = 0f..1f,
                defaultValue = 0f,
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(0, v, "runtime", "camera", "filter_uv") } }
            )
            StudioSlider(
                label = "UV-Grenze",
                value = uvCut,
                valueRange = 360f..450f,
                defaultValue = 410f,
                unit = " nm",
                decimals = 0,
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(1, v, "runtime", "camera", "filter_uv") } }
            )
            StudioSlider(
                label = "IR-Stärke",
                value = irStr,
                valueRange = 0f..1f,
                defaultValue = 0f,
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(0, v, "runtime", "camera", "filter_ir") } }
            )
            StudioSlider(
                label = "IR-Grenze",
                value = irCut,
                valueRange = 620f..720f,
                defaultValue = 675f,
                unit = " nm",
                decimals = 0,
                onValueChange = { v -> vm.editRecipe { it.setArrayFloat(1, v, "runtime", "camera", "filter_ir") } }
            )
        }
    }
}
