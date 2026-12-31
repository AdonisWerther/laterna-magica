package de.spektrafilm.studio.ui.tabs

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextField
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
import de.spektrafilm.studio.ui.i18n.AppLanguage
import de.spektrafilm.studio.ui.i18n.StudioI18n
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trCatalog
import de.spektrafilm.studio.ui.i18n.trFmt
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import de.spektrafilm.studio.ui.theme.StudioPalettes
import kotlin.math.roundToInt

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SetupTab(
    state: StudioUiState,
    vm: StudioViewModel,
    onImportPresetBundleClick: () -> Unit,
    onImportSpektrafilmUpdateClick: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val ed = RecipeEditor(state.recipeJson)

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // 0. Language Selector (Auto OS Language + DE / EN / FR / ES / IT)
        StudioCard(
            title = tr("setup.lang_card_title"),
            subtitle = tr("setup.lang_card_sub")
        ) {
            val osUpper = StudioI18n.detectOsLanguage().uppercase()
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = trFmt("setup.lang_auto", "code" to osUpper),
                    selected = state.languagePref == AppLanguage.AUTO,
                    onClick = { vm.selectLanguage(AppLanguage.AUTO) }
                )
                for (lang in AppLanguage.EXPLICIT) {
                    PillChip(
                        label = lang.autonym,
                        selected = state.languagePref == lang,
                        onClick = { vm.selectLanguage(lang) }
                    )
                }
            }
        }

        // 1. Export Settings (100% Original Resolution, Adobe RGB / Display P3 / sRGB + ICC)
        StudioCard(
            title = tr("setup.export_mobile_title"),
            subtitle = tr("setup.export_mobile_sub")
        ) {
            val cs = ed.getString("export", "output_color_space", default = "adobe_rgb")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = "Adobe RGB (1998)",
                    selected = cs == "adobe_rgb",
                    onClick = { vm.editRecipe { it.setString("adobe_rgb", "export", "output_color_space") } }
                )
                PillChip(
                    label = "Display P3",
                    selected = cs == "display_p3",
                    onClick = { vm.editRecipe { it.setString("display_p3", "export", "output_color_space") } }
                )
                PillChip(
                    label = "sRGB",
                    selected = cs == "srgb",
                    onClick = { vm.editRecipe { it.setString("srgb", "export", "output_color_space") } }
                )
            }
            Spacer(Modifier.height(6.dp))
            val fmt = ed.getString("export", "format", default = "jpeg")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for ((id, label) in listOf(
                    "jpeg" to "JPEG",
                    "png8" to "PNG 8",
                    "png16" to "PNG 16",
                    "tiff8" to "TIFF 8",
                    "tiff16" to "TIFF 16",
                    "webp" to "WebP",
                    "webp_lossless" to "WebP LL",
                    "exr" to "OpenEXR",
                    "bmp" to "BMP"
                )) {
                    PillChip(
                        label = label,
                        selected = fmt == id,
                        onClick = { vm.editRecipe { it.setString(id, "export", "format") } }
                    )
                }
            }
            if (fmt == "jpeg" || fmt == "webp") {
                Spacer(Modifier.height(6.dp))
                StudioSlider(
                    label = tr("export.jpeg_quality"),
                    value = ed.getInt("export", "jpeg_quality", default = 95).toFloat(),
                    valueRange = 50f..100f,
                    defaultValue = 95f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v ->
                        vm.editRecipe { it.setInt(v.roundToInt().coerceIn(50, 100), "export", "jpeg_quality") }
                    }
                )
            }
        }

        // 2. Built-in Curated Starter Looks
        StudioCard(
            title = tr("setup.starter_title"),
            subtitle = tr("setup.starter_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (look in state.catalog.starterLooks) {
                    PillChip(
                        label = trCatalog("catalog.starter.${look.id}.label", look.label),
                        selected = false,
                        onClick = { vm.applyStarterLook(look) }
                    )
                }
            }
        }

        // 3. User Presets & Windows <-> Android Transfer
        StudioCard(
            title = tr("setup.presets_title"),
            subtitle = tr("setup.presets_sub")
        ) {
            val currentName = ed.getString("name", default = tr("setup.look_name_default"))
            OutlinedTextField(
                value = currentName,
                onValueChange = { txt -> vm.editRecipe { it.setString(txt, "name") } },
                label = { Text(tr("setup.look_name")) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(label = tr("setup.preset_save"), selected = true, onClick = { vm.saveCurrentPreset() })
                PillChip(label = tr("setup.bundle_import_mobile"), selected = false, onClick = onImportPresetBundleClick)
            }
            if (state.catalog.presets.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for (p in state.catalog.presets) {
                        PillChip(label = p.name, selected = false, onClick = { vm.loadPreset(p.id) })
                    }
                }
            }
        }

        // 4. Spektrafilm Version & Profile Updater
        StudioCard(
            title = tr("setup.updater_title"),
            subtitle = tr("setup.updater_sub")
        ) {
            Text(
                text = trFmt(
                    "setup.updater_counts_mobile",
                    "films" to state.catalog.films.size.toString(),
                    "papers" to state.catalog.prints.size.toString()
                ) + (state.catalog.overlaySourceLabel?.let { "\n" + trFmt("setup.updater_last", "source" to it) } ?: ""),
                color = palette.textPrimary,
                fontSize = 12.sp
            )
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = tr("setup.updater_file_mobile"),
                    selected = false,
                    enabled = !state.isUpdatingSpektra,
                    onClick = onImportSpektrafilmUpdateClick
                )
                PillChip(
                    label = tr("setup.updater_check_spektra"),
                    selected = false,
                    enabled = !state.isUpdatingSpektra,
                    onClick = { vm.checkGithubSpektrafilmRelease("andreavolpato/spektrafilm") }
                )
                PillChip(
                    label = tr("setup.updater_check_dt"),
                    selected = false,
                    enabled = !state.isUpdatingSpektra,
                    onClick = { vm.checkGithubSpektrafilmRelease("darktable-org/darktable-spektrafilm") }
                )
            }

            state.remoteRelease?.let { rel ->
                Spacer(Modifier.height(8.dp))
                Button(
                    onClick = { vm.installRemoteGithubRelease() },
                    enabled = !state.isUpdatingSpektra,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.accent,
                        contentColor = Color(0xFF100F0D)
                    )
                ) {
                    Text(trFmt("setup.updater_install_repo", "repo" to rel.repo, "tag" to rel.tagName))
                }
            }

            if (state.catalog.overlaySourceLabel != null) {
                Spacer(Modifier.height(6.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PillChip(label = tr("setup.updater_rollback"), selected = false, onClick = { vm.rollbackSpektrafilmOverlay() })
                    PillChip(label = tr("setup.updater_reset"), selected = false, onClick = { vm.resetSpektrafilmOverlay() })
                }
            }
        }

        // 5. Switchable Laterna Magica Glass & Shadow Design Options
        StudioCard(
            title = tr("setup.design_mobile_title"),
            subtitle = tr("setup.design_mobile_sub")
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (pal in StudioPalettes.All) {
                    PillChip(
                        label = pal.label,
                        selected = state.palette.id == pal.id,
                        onClick = { vm.selectPalette(pal) }
                    )
                }
            }
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = if (state.glassUi) tr("setup.glass_mode_on") else tr("setup.glass_mode_off"),
                    selected = state.glassUi,
                    onClick = { vm.toggleGlassUi() }
                )
                PillChip(
                    label = if (state.tactileShadows) tr("setup.tactile_shadows_on") else tr("setup.tactile_shadows_off"),
                    selected = state.tactileShadows,
                    onClick = { vm.toggleTactileShadows() }
                )
                PillChip(
                    label = if (state.canvasCardShadow) tr("setup.card_shadow_on") else tr("setup.card_shadow_off"),
                    selected = state.canvasCardShadow,
                    onClick = { vm.toggleCanvasCardShadow() }
                )
            }
            if (state.glassUi) {
                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = tr("setup.glass_opacity"),
                    value = state.glassOpacity * 100f,
                    valueRange = 45f..100f,
                    defaultValue = 78f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { pct -> vm.setGlassOpacity(pct / 100f) }
                )
            }
        }
    }
}
