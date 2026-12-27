package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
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
import de.spektrafilm.studio.ui.theme.elevatedSurface
import de.spektrafilm.studio.ui.theme.glassBorder
import kotlin.math.roundToInt

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MatchTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onPickReferenceClick: () -> Unit,
    onExportS9LutClick: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    val ed = RecipeEditor(state.recipeJson)
    val activeFilmId = ed.getString("film_profile", default = "")
    val filmActive = ed.getBool("film_active", default = false)
    val refGradeActive = ed.getBool("reference_grade", "active", default = false)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 1. Reference photo loader card
        StudioCard(
            title = tr("match.card_ref_title"),
            subtitle = tr("match.card_ref_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Button(
                    onClick = onPickReferenceClick,
                    enabled = !state.referenceMatchBusy,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.accent,
                        contentColor = Color(0xFF100F0D)
                    )
                ) {
                    Text(tr("match.load_ref_btn"))
                }
                if (state.referenceCachedPath != null) {
                    PillChip(
                        label = tr("match.rematch_btn"),
                        selected = false,
                        enabled = !state.referenceMatchBusy,
                        onClick = { vm.rerunReferenceMatch() }
                    )
                }
                if (state.referenceMatchReport != null || state.referenceCachedPath != null) {
                    PillChip(
                        label = tr("match.clear_ref_btn"),
                        selected = false,
                        enabled = !state.referenceMatchBusy,
                        onClick = { vm.clearReferenceMatch() }
                    )
                }
            }

            if (state.referenceMatchBusy) {
                Spacer(Modifier.height(8.dp))
                LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth(),
                    color = palette.accent,
                    trackColor = palette.card
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = tr("match.analyzing"),
                    color = palette.accent,
                    fontSize = 11.5.sp
                )
            }

            val thumb = state.referenceThumbBitmap
            if (thumb != null) {
                Spacer(Modifier.height(8.dp))
                val imageBmp = remember(thumb) { thumb.asImageBitmap() }
                Image(
                    bitmap = imageBmp,
                    contentDescription = tr("match.card_ref_title"),
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .widthIn(max = 220.dp)
                        .heightIn(max = 136.dp)
                        .clip(RoundedCornerShape(6.dp))
                )
            }

            val report = state.referenceMatchReport
            if (report != null) {
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "${report.signature.referenceName} (${report.signature.sourceWidth}×${report.signature.sourceHeight} · ${report.elapsedMs} ms)",
                    color = palette.textMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            } else if (!state.referenceMatchBusy) {
                Spacer(Modifier.height(6.dp))
                Text(
                    text = tr("match.empty_hint"),
                    color = palette.textMuted,
                    fontSize = 11.5.sp
                )
            }
        }

        val report = state.referenceMatchReport ?: return

        // 2. Detected analog signature badges
        StudioCard(title = tr("match.card_traits_title")) {
            val sig = report.signature
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                if (sig.isMonochrome) {
                    TraitBadge(tr("match.trait_bw"), Color(0xFFA8AEB8))
                } else {
                    TraitBadge(tr("match.trait_color"), palette.accent)
                }
                val softKey = when {
                    sig.sharpnessScore < 0.42f -> "match.trait_soft_high"
                    sig.sharpnessScore < 0.68f -> "match.trait_soft_med"
                    else -> "match.trait_soft_low"
                }
                TraitBadge(tr(softKey), Color(0xFF7AA8D6))
                val grainKey = when {
                    sig.grainRmsLuma > 0.038f -> "match.trait_grain_high"
                    sig.grainRmsLuma > 0.018f -> "match.trait_grain_med"
                    else -> "match.trait_grain_low"
                }
                TraitBadge(tr(grainKey), Color(0xFFBA9870))
                if (sig.halationDetected) {
                    TraitBadge(tr("match.trait_halation"), Color(0xFFDC6C4E))
                }
                if (sig.blackLift > 0.055f) {
                    TraitBadge(tr("match.trait_lifted"), Color(0xFF9A92BC))
                }
            }
        }

        // 3. Top-3 clickable matched film cards
        StudioCard(
            title = tr("match.card_top3_title"),
            subtitle = tr("match.card_top3_sub")
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                report.candidates.forEachIndexed { idx, cand ->
                    val selected = state.selectedMatchIndex == idx && filmActive && activeFilmId == cand.filmId
                    Surface(
                        color = if (selected) palette.accent.copy(alpha = 0.16f) else palette.elevatedSurface(tactile),
                        shape = RoundedCornerShape(8.dp),
                        border = BorderStroke(
                            width = if (selected) 1.2.dp else 1.dp,
                            color = if (selected) palette.accent else palette.glassBorder(tactile)
                        ),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { vm.applyMatchCandidate(idx) }
                    ) {
                        Column(modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween
                            ) {
                                Text(
                                    text = "#${cand.rank} ${cand.filmName}",
                                    color = palette.textPrimary,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 12.5.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                                Text(
                                    text = "${cand.scorePct.roundToInt()}%",
                                    color = if (selected) palette.accent else palette.textMuted,
                                    fontFamily = FontFamily.Monospace,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 12.sp
                                )
                            }
                            val sub = if (cand.scanFilm) {
                                tr("match.badge_direct_scan")
                            } else {
                                cand.printName ?: cand.printProfile.orEmpty()
                            }
                            if (sub.isNotBlank()) {
                                Text(
                                    text = sub,
                                    color = palette.textMuted,
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }
            }
        }

        // 4. Live transfer controls & quick export actions
        StudioCard(title = tr("match.card_controls_title")) {
            val ctrl = state.referenceControls
            StudioSlider(
                label = tr("match.color_fidelity"),
                value = ctrl.colorFidelity * 100f,
                valueRange = 0f..100f,
                defaultValue = 45f,
                unit = " %",
                decimals = 0,
                onValueChange = { pct ->
                    vm.updateReferenceControls(ctrl.copy(colorFidelity = (pct / 100f).coerceIn(0f, 1f)))
                }
            )
            Spacer(Modifier.height(4.dp))
            StudioToggleRow(
                label = tr("match.apply_softness"),
                checked = ctrl.applySoftness,
                onCheckedChange = { on -> vm.updateReferenceControls(ctrl.copy(applySoftness = on)) }
            )
            if (ctrl.applySoftness) {
                StudioSlider(
                    label = tr("match.softness_amount"),
                    value = ctrl.softnessAmount * 100f,
                    valueRange = 0f..150f,
                    defaultValue = 100f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct ->
                        vm.updateReferenceControls(ctrl.copy(softnessAmount = (pct / 100f).coerceIn(0f, 1.5f)))
                    }
                )
            }
            Spacer(Modifier.height(4.dp))
            StudioToggleRow(
                label = tr("match.apply_grain_halation"),
                checked = ctrl.applyGrainHalation,
                onCheckedChange = { on -> vm.updateReferenceControls(ctrl.copy(applyGrainHalation = on)) }
            )
            if (ctrl.applyGrainHalation) {
                StudioSlider(
                    label = tr("match.grain_halation_amount"),
                    value = ctrl.grainHalationAmount * 100f,
                    valueRange = 0f..150f,
                    defaultValue = 100f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct ->
                        vm.updateReferenceControls(
                            ctrl.copy(grainHalationAmount = (pct / 100f).coerceIn(0f, 1.5f))
                        )
                    }
                )
            }
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = tr("match.save_preset_btn"),
                    selected = false,
                    onClick = { vm.saveCurrentPreset() }
                )
                PillChip(
                    label = tr("match.export_lut_btn"),
                    selected = false,
                    onClick = onExportS9LutClick
                )
                if (refGradeActive) {
                    PillChip(
                        label = tr("match.disable_grade_btn"),
                        selected = false,
                        onClick = { vm.clearReferenceGrade() }
                    )
                }
            }
        }
    }
}

@Composable
private fun TraitBadge(text: String, tint: Color) {
    Box(
        modifier = Modifier
            .background(tint.copy(alpha = 0.16f), RoundedCornerShape(5.dp))
            .border(1.dp, tint.copy(alpha = 0.45f), RoundedCornerShape(5.dp))
            .padding(horizontal = 6.dp, vertical = 2.dp)
    ) {
        Text(
            text = text,
            color = tint,
            fontSize = 10.sp,
            fontWeight = FontWeight.Bold
        )
    }
}
