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
                            label = preset.label,
                            selected = sel,
                            onClick = { vm.applyHalationPreset(preset) }
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
            }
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
                    value = halAmt,
                    valueRange = 0f..4f,
                    defaultValue = 1.5f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_amount") }
                    }
                )
                StudioSlider(
                    label = "Halation-Radius",
                    value = halScale,
                    valueRange = 0.2f..6f,
                    defaultValue = 2.2f,
                    unit = "×",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "halation_spatial_scale") }
                    }
                )
                StudioSlider(
                    label = "Spitzlicht-Boost (JPG/PNG)",
                    value = ed.getFloat("runtime", "film_render", "halation", "boost_ev", default = 0f),
                    valueRange = 0f..4f,
                    defaultValue = 1.2f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "boost_ev") }
                    }
                )
                StudioSlider(
                    label = "Spitzlicht-Schwelle",
                    value = ed.getFloat("runtime", "film_render", "halation", "protect_ev", default = 2.2f),
                    valueRange = 0.5f..5f,
                    defaultValue = 2.2f,
                    unit = " EV",
                    onValueChange = { v ->
                        vm.editRecipe { it.setFloat(v, "runtime", "film_render", "halation", "protect_ev") }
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

        // 4. Vintage & Swirly Bokeh
        StudioCard(
            title = "Vintage & Swirly Bokeh",
            subtitle = "Helios 44-2 Katzenaugen-Swirl, Petzval, Trioplan Seifenblasen & Anamorph."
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
                        label = preset.label,
                        selected = isSelected,
                        onClick = { vm.applyBokehPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            StudioToggleRow(
                label = "Vintage Bokeh aktiv",
                checked = bkActive,
                onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "vintage_bokeh", "active") } }
            )

            if (bkActive) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillChip(
                        label = if (state.focusPickMode) "Tippe im Bild…" else "Fokuspunkt tippen",
                        selected = state.focusPickMode,
                        onClick = { vm.toggleFocusPickMode() }
                    )
                    PillChip(
                        label = if (state.showFocusOverlay) "Fokus-Ring an" else "Fokus-Ring aus",
                        selected = state.showFocusOverlay,
                        onClick = { vm.setShowFocusOverlay(!state.showFocusOverlay) }
                    )
                }
                Spacer(Modifier.height(6.dp))

                StudioSlider(
                    label = "Bokeh-Stärke (Radius)",
                    value = ed.getFloat("vintage_bokeh", "blur_strength", default = 0.016f),
                    valueRange = 0f..0.04f,
                    defaultValue = 0.016f,
                    decimals = 3,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "blur_strength") } }
                )
                StudioSlider(
                    label = "Swirl / Katzenauge",
                    value = ed.getFloat("vintage_bokeh", "swirl_amount", default = 0.78f),
                    valueRange = 0f..1f,
                    defaultValue = 0.78f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "swirl_amount") } }
                )
                StudioSlider(
                    label = "Ring / Seifenblase",
                    value = ed.getFloat("vintage_bokeh", "ring_strength", default = 0.15f),
                    valueRange = -0.5f..1f,
                    defaultValue = 0.15f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "ring_strength") } }
                )
                StudioSlider(
                    label = "Highlight-Glanz",
                    value = ed.getFloat("vintage_bokeh", "highlight_boost", default = 0.65f),
                    valueRange = 0f..2f,
                    defaultValue = 0.65f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "highlight_boost") } }
                )
                StudioSlider(
                    label = "Scharfer Kern (Radius)",
                    value = ed.getFloat("vintage_bokeh", "focus_radius", default = 0.24f),
                    valueRange = 0f..0.85f,
                    defaultValue = 0.24f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_radius") } }
                )
                StudioSlider(
                    label = "Übergang (Falloff)",
                    value = ed.getFloat("vintage_bokeh", "falloff", default = 0.32f),
                    valueRange = 0.05f..0.90f,
                    defaultValue = 0.32f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "falloff") } }
                )

                if (depthSrc == "external_map") {
                    StudioSlider(
                        label = "Fokus-Tiefe (Depth Map)",
                        value = ed.getFloat("vintage_bokeh", "focus_depth", default = 0.35f),
                        valueRange = 0f..1f,
                        defaultValue = 0.35f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_depth") } }
                    )
                    StudioToggleRow(
                        label = "Tiefenkarte invertieren (Portrait/Disparity)",
                        checked = ed.getBool("vintage_bokeh", "invert_depth", default = false),
                        onCheckedChange = { b -> vm.editRecipe { it.setBool(b, "vintage_bokeh", "invert_depth") } }
                    )
                } else {
                    StudioSlider(
                        label = "Fokuspunkt X",
                        value = ed.getFloat("vintage_bokeh", "focus_x", default = 0.5f),
                        valueRange = 0f..1f,
                        defaultValue = 0.5f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_x") } }
                    )
                    StudioSlider(
                        label = "Fokuspunkt Y",
                        value = ed.getFloat("vintage_bokeh", "focus_y", default = 0.5f),
                        valueRange = 0f..1f,
                        defaultValue = 0.5f,
                        onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "focus_y") } }
                    )
                }

                StudioSlider(
                    label = "Zonen-Form (Aspect)",
                    value = ed.getFloat("vintage_bokeh", "zone_aspect", default = 1.0f),
                    valueRange = 0.3f..3.0f,
                    defaultValue = 1.0f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "zone_aspect") } }
                )
                StudioSlider(
                    label = "Zonen-Neigung",
                    value = ed.getFloat("vintage_bokeh", "zone_angle_deg", default = 0f),
                    valueRange = -90f..90f,
                    defaultValue = 0f,
                    unit = "°",
                    decimals = 0,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "zone_angle_deg") } }
                )
                StudioSlider(
                    label = "Anamorph-Stretch",
                    value = ed.getFloat("vintage_bokeh", "anamorphic_squeeze", default = 1.0f),
                    valueRange = 1.0f..2.2f,
                    defaultValue = 1.0f,
                    unit = "×",
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "anamorphic_squeeze") } }
                )
                StudioSlider(
                    label = "Optische Vignette",
                    value = ed.getFloat("vintage_bokeh", "optical_vignette", default = 0.12f),
                    valueRange = 0f..0.6f,
                    defaultValue = 0.12f,
                    onValueChange = { v -> vm.editRecipe { it.setFloat(v, "vintage_bokeh", "optical_vignette") } }
                )

                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillChip(
                        label = "Tiefenkarte laden…",
                        selected = false,
                        onClick = onPickDepthMapClick
                    )
                    if (state.depthMapName != null) {
                        PillChip(
                            label = "Entfernen",
                            selected = false,
                            onClick = { vm.clearDepthMap() }
                        )
                    }
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    text = state.depthMapName?.let { "Aktive Tiefenkarte: $it" }
                        ?: "Optional: Graustufen-Tiefenkarte (.png/.jpg). Schnittstelle für spätere KI-Tiefenkarte vorbereitet.",
                    color = if (state.depthMapName != null) palette.accent else palette.textMuted,
                    fontSize = 11.sp
                )
            }
        }

        // 5. Realistic Chromatic Aberration (7-Tap Spectral Lateral + Longitudinal LoCA)
        StudioCard(
            title = "Chromatic Aberration (Spektral & LoCA)",
            subtitle = "7-Tap spektrale Lateral-Dispersion & kantenabhängige Purple/Green-Fringes."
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
                        label = preset.label,
                        selected = caPresetId == preset.id && caActive == pAct,
                        onClick = { vm.applyCaPreset(preset) }
                    )
                }
            }
            Spacer(Modifier.height(6.dp))

            StudioToggleRow(
                label = "Chromatic Aberration aktiv",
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
                    label = "Laterale Stärke (Spektral)",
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
                    label = "Rot / Cyan Versatz",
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
                    label = "Blau / Gelb Versatz",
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
                    label = "Randabfall (Exponent)",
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
                    label = "Longitudinale Fringes (LoCA)",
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
                    label = "Kanten-Schwellwert",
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
                    label = "Purple ↔ Grün Balance",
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
                PillChip(
                    label = if (showOpticalCenter) "Optisches Zentrum ▲" else "Optisches Zentrum ▼",
                    selected = showOpticalCenter,
                    onClick = { showOpticalCenter = !showOpticalCenter }
                )
                if (showOpticalCenter) {
                    Spacer(Modifier.height(4.dp))
                    StudioSlider(
                        label = "Optisches Zentrum X",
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
                        label = "Optisches Zentrum Y",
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
    }
}
