package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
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
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import de.spektrafilm.studio.ui.theme.LocalTactileOptions
import de.spektrafilm.studio.ui.theme.glassBorder

private val OPTICAL_FILTERS = listOf(
    "none" to "double.filter_none",
    "red_25" to "double.filter_red_25",
    "orange_21" to "double.filter_orange_21",
    "yellow_8" to "double.filter_yellow_8",
    "green_11" to "double.filter_green_11",
    "cyan" to "double.filter_cyan",
    "blue_80a" to "double.filter_blue_80a",
    "magenta" to "double.filter_magenta",
    "warm_85b" to "double.filter_warm_85b",
    "cool_82c" to "double.filter_cool_82c"
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DoubleExposureTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onPickSecondExposureClick: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    val ed = RecipeEditor(state.recipeJson)

    val active = ed.getBool("double_exposure", "active", default = false)
    val presetId = ed.getString("double_exposure", "preset_id", default = "classic_in_camera")
    val mode = ed.getString("double_exposure", "mode", default = "in_camera_emulsion")
    val swapExp = ed.getBool("double_exposure", "swap_exposures", default = false)
    val autoBalance = ed.getBool("double_exposure", "auto_balance_ev", default = true)
    val exp1Ev = ed.getFloat("double_exposure", "exp1_ev", default = -1.0f)
    val exp2Ev = ed.getFloat("double_exposure", "exp2_ev", default = -1.0f)
    val sdrExpand = ed.getFloat("double_exposure", "sdr_highlight_expand", default = 0.35f)
    val intermittency = ed.getFloat("double_exposure", "intermittency_decay", default = 0.08f)
    val reciprocityP = ed.getFloat("double_exposure", "reciprocity_p", default = 1.0f)
    val clayden = ed.getFloat("double_exposure", "clayden_desensitize", default = 0.0f)
    val preFlash = ed.getFloat("double_exposure", "pre_flash_fog", default = 0.0f)
    val redscale = ed.getFloat("double_exposure", "redscale_exp2", default = 0.0f)
    val exp1Filter = ed.getString("double_exposure", "exp1_filter", default = "none")
    val exp1FilterStr = ed.getFloat("double_exposure", "exp1_filter_strength", default = 0.85f)
    val exp2Filter = ed.getString("double_exposure", "exp2_filter", default = "none")
    val exp2FilterStr = ed.getFloat("double_exposure", "exp2_filter_strength", default = 0.85f)
    val filterComp = ed.getBool("double_exposure", "filter_factor_comp", default = true)
    val secondFilmId = ed.getString("double_exposure", "second_film_profile", default = "")
    val exp2Gamma = ed.getFloat("double_exposure", "exp2_density_gamma", default = 1.0f)
    val enlargerComp = ed.getFloat("double_exposure", "darkroom_enlarger_comp_ev", default = 1.0f)
    val sandwichBal = ed.getFloat("double_exposure", "sandwich_density_balance", default = 1.0f)
    val sandwichBase = ed.getFloat("double_exposure", "sandwich_base_layers", default = 1.5f)
    val paperRatio = ed.getFloat("double_exposure", "paper_split_ratio", default = 0.5f)
    val fitMode = ed.getString("double_exposure", "fit_mode", default = "cover")
    val offsetX = ed.getFloat("double_exposure", "offset_x", default = 0f)
    val offsetY = ed.getFloat("double_exposure", "offset_y", default = 0f)
    val scale = ed.getFloat("double_exposure", "scale", default = 1f)
    val rotation = ed.getFloat("double_exposure", "rotation_deg", default = 0f)
    val exp2Soft = ed.getFloat("double_exposure", "exp2_softness_sigma", default = 0f)
    val flipH = ed.getBool("double_exposure", "flip_horizontal", default = false)
    val flipV = ed.getBool("double_exposure", "flip_vertical", default = false)
    val splitzerMode = ed.getString("double_exposure", "splitzer_mode", default = "off")
    val splitzerPos = ed.getFloat("double_exposure", "splitzer_position", default = 0.5f)
    val splitzerFeather = ed.getFloat("double_exposure", "splitzer_feather", default = 0.08f)
    val splitzerSwap = ed.getBool("double_exposure", "splitzer_swap", default = false)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 1. 2nd Exposure, physical mode & presets
        StudioCard(title = tr("double.mode_title")) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Button(
                    onClick = onPickSecondExposureClick,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.accent,
                        contentColor = Color(0xFF100F0D)
                    )
                ) {
                    Text(tr("double.load_exp2"))
                }
                if (state.secondExposureName != null) {
                    PillChip(
                        label = tr("double.clear"),
                        selected = false,
                        onClick = { vm.clearSecondExposure() }
                    )
                    PillChip(
                        label = tr("double.swap_exposures"),
                        selected = swapExp,
                        onClick = { vm.editRecipe { it.setBool(!swapExp, "double_exposure", "swap_exposures") } }
                    )
                }
            }

            state.secondExposureThumbBitmap?.let { bmp ->
                Spacer(Modifier.height(8.dp))
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    border = BorderStroke(1.dp, palette.glassBorder(tactile))
                ) {
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = null,
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 150.dp)
                            .clip(RoundedCornerShape(6.dp))
                    )
                }
            }

            if (state.secondExposureName != null) {
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "${state.secondExposureName} (${state.secondExposureWidth}×${state.secondExposureHeight})",
                    color = palette.textMuted,
                    fontSize = 11.sp
                )
            } else {
                Spacer(Modifier.height(6.dp))
                Text(
                    text = tr("double.hint_no_exp2"),
                    color = palette.textMuted,
                    fontSize = 11.sp
                )
            }

            Spacer(Modifier.height(6.dp))
            StudioToggleRow(
                label = tr("double.active"),
                checked = active,
                onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "active") } }
            )

            Spacer(Modifier.height(6.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                listOf(
                    "in_camera_emulsion" to "double.mode_in_camera",
                    "negative_sandwich" to "double.mode_sandwich",
                    "paper_split_print" to "double.mode_paper_split"
                ).forEach { (id, key) ->
                    PillChip(
                        label = tr(key),
                        selected = mode == id,
                        onClick = { vm.editRecipe { it.setString(id, "double_exposure", "mode") } }
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            val descKey = when (mode) {
                "negative_sandwich" -> "double.mode_sandwich_desc"
                "paper_split_print" -> "double.mode_paper_split_desc"
                else -> "double.mode_in_camera_desc"
            }
            Text(text = tr(descKey), color = palette.textMuted, fontSize = 11.sp)

            if (state.catalog.doubleExposurePresets.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                Text(text = tr("double.preset_label"), color = palette.textMuted, fontSize = 11.sp)
                Spacer(Modifier.height(4.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    state.catalog.doubleExposurePresets.forEach { preset ->
                        val pLabel = tr("catalog.double_preset.${preset.id}.label").ifBlank { preset.label }
                        PillChip(
                            label = pLabel,
                            selected = presetId == preset.id,
                            onClick = {
                                vm.editRecipe { r ->
                                    val o = preset.rawJson
                                    r.setString(preset.id, "double_exposure", "preset_id")
                                    r.setString(o.optString("mode", "in_camera_emulsion"), "double_exposure", "mode")
                                    r.setFloat(o.optDouble("exp1_ev", -1.0).toFloat(), "double_exposure", "exp1_ev")
                                    r.setFloat(o.optDouble("exp2_ev", -1.0).toFloat(), "double_exposure", "exp2_ev")
                                    r.setFloat(o.optDouble("sdr_highlight_expand", 0.35).toFloat(), "double_exposure", "sdr_highlight_expand")
                                    r.setFloat(o.optDouble("intermittency_decay", 0.08).toFloat(), "double_exposure", "intermittency_decay")
                                    r.setFloat(o.optDouble("reciprocity_p", 1.0).toFloat(), "double_exposure", "reciprocity_p")
                                    r.setFloat(o.optDouble("clayden_desensitize", 0.0).toFloat(), "double_exposure", "clayden_desensitize")
                                    r.setFloat(o.optDouble("pre_flash_fog", 0.0).toFloat(), "double_exposure", "pre_flash_fog")
                                    r.setFloat(o.optDouble("redscale_exp2", 0.0).toFloat(), "double_exposure", "redscale_exp2")
                                    r.setString(o.optString("exp1_filter", "none"), "double_exposure", "exp1_filter")
                                    r.setFloat(o.optDouble("exp1_filter_strength", 0.85).toFloat(), "double_exposure", "exp1_filter_strength")
                                    r.setString(o.optString("exp2_filter", "none"), "double_exposure", "exp2_filter")
                                    r.setFloat(o.optDouble("exp2_filter_strength", 0.85).toFloat(), "double_exposure", "exp2_filter_strength")
                                    r.setBool(o.optBoolean("filter_factor_comp", true), "double_exposure", "filter_factor_comp")
                                    r.setFloat(o.optDouble("sandwich_density_balance", 1.0).toFloat(), "double_exposure", "sandwich_density_balance")
                                    r.setFloat(o.optDouble("sandwich_base_layers", 1.5).toFloat(), "double_exposure", "sandwich_base_layers")
                                    r.setFloat(o.optDouble("darkroom_enlarger_comp_ev", 1.0).toFloat(), "double_exposure", "darkroom_enlarger_comp_ev")
                                    r.setFloat(o.optDouble("paper_split_ratio", 0.5).toFloat(), "double_exposure", "paper_split_ratio")
                                    r.setString(o.optString("splitzer_mode", "off"), "double_exposure", "splitzer_mode")
                                    r.setFloat(o.optDouble("splitzer_position", 0.5).toFloat(), "double_exposure", "splitzer_position")
                                    r.setFloat(o.optDouble("splitzer_feather", 0.08).toFloat(), "double_exposure", "splitzer_feather")
                                    r.setBool(o.optBoolean("flip_horizontal", false), "double_exposure", "flip_horizontal")
                                    r.setFloat(o.optDouble("exp2_softness_sigma", 0.0).toFloat(), "double_exposure", "exp2_softness_sigma")
                                    if (state.secondExposureName != null) {
                                        r.setBool(true, "double_exposure", "active")
                                    }
                                }
                            }
                        )
                    }
                }
            }
        }

        // 2. Radiometry & exposure
        StudioCard(title = tr("double.radiometry_title")) {
            StudioToggleRow(
                label = tr("double.auto_balance"),
                checked = autoBalance,
                onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "auto_balance_ev") } }
            )
            StudioSlider(tr("double.exp1_ev"), exp1Ev, -3f..2f, -1.0f, " EV") { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "exp1_ev") }
            }
            StudioSlider(tr("double.exp2_ev"), exp2Ev, -3f..2f, -1.0f, " EV") { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "exp2_ev") }
            }
            StudioSlider(tr("double.sdr_expand"), sdrExpand, 0f..1f, 0.35f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "sdr_highlight_expand") }
            }
        }

        // 3. Emulsion & latent-image chemistry
        StudioCard(title = tr("double.chem_title")) {
            StudioSlider(tr("double.intermittency"), intermittency, 0f..0.65f, 0.08f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "intermittency_decay") }
            }
            StudioSlider(tr("double.reciprocity_p"), reciprocityP, 0.75f..1f, 1.0f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "reciprocity_p") }
            }
            StudioSlider(tr("double.clayden"), clayden, 0f..0.85f, 0.0f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "clayden_desensitize") }
            }
            StudioSlider(tr("double.preflash_fog"), preFlash, 0f..0.08f, 0.0f, decimals = 3) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "pre_flash_fog") }
            }
            StudioSlider(tr("double.redscale_exp2"), redscale, 0f..1f, 0.0f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "redscale_exp2") }
            }
        }

        // 4. Spectral optical filters
        StudioCard(title = tr("double.filters_title")) {
            Text(text = tr("double.exp1_filter"), color = palette.textMuted, fontSize = 11.sp)
            Spacer(Modifier.height(4.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                OPTICAL_FILTERS.forEach { (id, key) ->
                    PillChip(
                        label = tr(key),
                        selected = exp1Filter == id,
                        onClick = { vm.editRecipe { it.setString(id, "double_exposure", "exp1_filter") } }
                    )
                }
            }
            if (exp1Filter != "none") {
                StudioSlider(tr("double.filter_strength"), exp1FilterStr, 0f..1f, 0.85f) { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "exp1_filter_strength") }
                }
            }
            Spacer(Modifier.height(8.dp))
            Text(text = tr("double.exp2_filter"), color = palette.textMuted, fontSize = 11.sp)
            Spacer(Modifier.height(4.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                OPTICAL_FILTERS.forEach { (id, key) ->
                    PillChip(
                        label = tr(key),
                        selected = exp2Filter == id,
                        onClick = { vm.editRecipe { it.setString(id, "double_exposure", "exp2_filter") } }
                    )
                }
            }
            if (exp2Filter != "none") {
                StudioSlider(tr("double.filter_strength"), exp2FilterStr, 0f..1f, 0.85f) { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "exp2_filter_strength") }
                }
            }
            Spacer(Modifier.height(6.dp))
            StudioToggleRow(
                label = tr("double.filter_comp"),
                checked = filterComp,
                onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "filter_factor_comp") } }
            )
        }

        // 5. Darkroom controls (Modes B & C)
        if (mode == "negative_sandwich" || mode == "paper_split_print") {
            StudioCard(title = tr("double.darkroom_title")) {
                Text(text = tr("double.second_film"), color = palette.textMuted, fontSize = 11.sp)
                Spacer(Modifier.height(4.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    PillChip(
                        label = tr("double.second_film_same"),
                        selected = secondFilmId.isBlank(),
                        onClick = { vm.editRecipe { it.setNull("double_exposure", "second_film_profile") } }
                    )
                    state.catalog.films.forEach { f ->
                        PillChip(
                            label = f.displayName,
                            selected = secondFilmId == f.id,
                            onClick = { vm.editRecipe { it.setString(f.id, "double_exposure", "second_film_profile") } }
                        )
                    }
                }
                StudioSlider(tr("double.exp2_gamma"), exp2Gamma, 0.65f..1.45f, 1.0f) { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "exp2_density_gamma") }
                }
                StudioSlider(tr("double.enlarger_comp"), enlargerComp, -2f..3f, 1.0f, " EV") { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "darkroom_enlarger_comp_ev") }
                }
                if (mode == "negative_sandwich") {
                    StudioSlider(tr("double.sandwich_balance"), sandwichBal, 0.25f..1.75f, 1.0f) { v ->
                        vm.editRecipe { it.setFloat(v, "double_exposure", "sandwich_density_balance") }
                    }
                    StudioSlider(tr("double.sandwich_base_layers"), sandwichBase, 1f..2f, 1.5f) { v ->
                        vm.editRecipe { it.setFloat(v, "double_exposure", "sandwich_base_layers") }
                    }
                } else {
                    StudioSlider(tr("double.paper_split_ratio"), paperRatio, 0.1f..0.9f, 0.5f) { v ->
                        vm.editRecipe { it.setFloat(v, "double_exposure", "paper_split_ratio") }
                    }
                }
            }
        }

        // 6. Alignment, film slip & optical Splitzer
        StudioCard(title = tr("double.align_title")) {
            Text(text = tr("double.fit_label"), color = palette.textMuted, fontSize = 11.sp)
            Spacer(Modifier.height(4.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                listOf(
                    "cover" to "double.fit_cover",
                    "contain" to "double.fit_contain",
                    "stretch" to "double.fit_stretch"
                ).forEach { (id, key) ->
                    PillChip(
                        label = tr(key),
                        selected = fitMode == id,
                        onClick = { vm.editRecipe { it.setString(id, "double_exposure", "fit_mode") } }
                    )
                }
            }
            StudioSlider(tr("double.offset_x"), offsetX, -0.5f..0.5f, 0.0f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "offset_x") }
            }
            StudioSlider(tr("double.offset_y"), offsetY, -0.5f..0.5f, 0.0f) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "offset_y") }
            }
            StudioSlider(tr("double.scale"), scale, 0.5f..2f, 1.0f, "×") { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "scale") }
            }
            StudioSlider(tr("double.rotation"), rotation, -180f..180f, 0.0f, "°", decimals = 1) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "rotation_deg") }
            }
            StudioSlider(tr("double.exp2_softness"), exp2Soft, 0f..8f, 0.0f, " px", decimals = 1) { v ->
                vm.editRecipe { it.setFloat(v, "double_exposure", "exp2_softness_sigma") }
            }
            StudioToggleRow(
                label = tr("double.flip_h"),
                checked = flipH,
                onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "flip_horizontal") } }
            )
            StudioToggleRow(
                label = tr("double.flip_v"),
                checked = flipV,
                onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "flip_vertical") } }
            )
            Spacer(Modifier.height(6.dp))
            Text(text = tr("double.splitzer_mode"), color = palette.textMuted, fontSize = 11.sp)
            Spacer(Modifier.height(4.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                listOf(
                    "off" to "double.splitzer_off",
                    "left_right" to "double.splitzer_lr",
                    "top_bottom" to "double.splitzer_tb",
                    "diagonal" to "double.splitzer_diag",
                    "radial_center" to "double.splitzer_radial"
                ).forEach { (id, key) ->
                    PillChip(
                        label = tr(key),
                        selected = splitzerMode == id,
                        onClick = { vm.editRecipe { it.setString(id, "double_exposure", "splitzer_mode") } }
                    )
                }
            }
            if (splitzerMode != "off") {
                StudioSlider(tr("double.splitzer_pos"), splitzerPos, 0.1f..0.9f, 0.5f) { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "splitzer_position") }
                }
                StudioSlider(tr("double.splitzer_feather"), splitzerFeather, 0f..0.45f, 0.08f) { v ->
                    vm.editRecipe { it.setFloat(v, "double_exposure", "splitzer_feather") }
                }
                StudioToggleRow(
                    label = tr("double.splitzer_swap"),
                    checked = splitzerSwap,
                    onCheckedChange = { v -> vm.editRecipe { it.setBool(v, "double_exposure", "splitzer_swap") } }
                )
            }
            Spacer(Modifier.height(6.dp))
            PillChip(
                label = tr("double.reset_align"),
                selected = false,
                onClick = {
                    vm.editRecipe { r ->
                        r.setFloat(0f, "double_exposure", "offset_x")
                        r.setFloat(0f, "double_exposure", "offset_y")
                        r.setFloat(1f, "double_exposure", "scale")
                        r.setFloat(0f, "double_exposure", "rotation_deg")
                        r.setBool(false, "double_exposure", "flip_horizontal")
                        r.setBool(false, "double_exposure", "flip_vertical")
                        r.setFloat(0f, "double_exposure", "exp2_softness_sigma")
                        r.setString("off", "double_exposure", "splitzer_mode")
                    }
                }
            )
        }
    }
}
