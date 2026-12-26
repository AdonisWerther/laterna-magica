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
        // 1. Export Settings (100% Original Resolution, Adobe RGB / sRGB + ICC)
        StudioCard(
            title = "Export & Farbraum (100% Originalauflösung)",
            subtitle = "Kein Downscaling — speichert mit eingebettetem Adobe RGB (1998) oder sRGB ICC-Profil in Pictures/SpektrafilmStudio."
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
                    "jpeg" to "JPEG (.jpg)",
                    "png8" to "PNG 8-Bit",
                    "png16" to "PNG 16-Bit",
                    "tiff16" to "TIFF 16-Bit"
                )) {
                    PillChip(
                        label = label,
                        selected = fmt == id,
                        onClick = { vm.editRecipe { it.setString(id, "export", "format") } }
                    )
                }
            }
            if (fmt == "jpeg") {
                Spacer(Modifier.height(6.dp))
                StudioSlider(
                    label = "JPEG-Qualität",
                    value = ed.getInt("export", "jpeg_quality", default = 95).toFloat(),
                    valueRange = 75f..100f,
                    defaultValue = 95f,
                    unit = " %",
                    decimals = 0,
                    onValueChange = { v ->
                        vm.editRecipe { it.setInt(v.roundToInt().coerceIn(75, 100), "export", "jpeg_quality") }
                    }
                )
            }
        }

        // 2. Built-in Curated Starter Looks
        StudioCard(
            title = "Starter-Looks (1-Tap Vorlagen)",
            subtitle = "Polaroid 600 & SX-70, Instax Mini/Square/Wide, Super 8, 16mm, Provia Dia, KI-Kunst → Analog & mehr."
        ) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                for (look in state.catalog.starterLooks) {
                    PillChip(
                        label = look.label,
                        selected = false,
                        onClick = { vm.applyStarterLook(look) }
                    )
                }
            }
        }

        // 3. User Presets & Windows <-> Android Transfer
        StudioCard(
            title = "Eigene Presets & PC-Austausch",
            subtitle = "Kompatibel mit Laterna Magica für Windows (.sfpreset.zip)."
        ) {
            val currentName = ed.getString("name", default = "Mein Analog-Look")
            OutlinedTextField(
                value = currentName,
                onValueChange = { txt -> vm.editRecipe { it.setString(txt, "name") } },
                label = { Text("Look-Name") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth()
            )
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(label = "Preset speichern", selected = true, onClick = { vm.saveCurrentPreset() })
                PillChip(label = ".sfpreset.zip importieren…", selected = false, onClick = onImportPresetBundleClick)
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
            title = "Spektrafilm-Updates & Neue Profile",
            subtitle = "Neue Film-/Papierprofile (.json) oder Release-Archive (.zip) sicher per Overlay einpflegen."
        ) {
            Text(
                text = "Aktiv: ${state.catalog.films.size} Filme · ${state.catalog.prints.size} Papiere" +
                    (state.catalog.overlaySourceLabel?.let { "\nOverlay: $it" } ?: ""),
                color = palette.textPrimary,
                fontSize = 12.sp
            )
            Spacer(Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                PillChip(
                    label = ".json / .zip laden…",
                    selected = false,
                    enabled = !state.isUpdatingSpektra,
                    onClick = onImportSpektrafilmUpdateClick
                )
                PillChip(
                    label = "GitHub prüfen (spektrafilm)",
                    selected = false,
                    enabled = !state.isUpdatingSpektra,
                    onClick = { vm.checkGithubSpektrafilmRelease("andreavolpato/spektrafilm") }
                )
                PillChip(
                    label = "GitHub prüfen (darktable)",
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
                    Text("${rel.repo} (${rel.tagName}) installieren")
                }
            }

            if (state.catalog.overlaySourceLabel != null) {
                Spacer(Modifier.height(6.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PillChip(label = "Rollback", selected = false, onClick = { vm.rollbackSpektrafilmOverlay() })
                    PillChip(label = "Standard wiederherstellen", selected = false, onClick = { vm.resetSpektrafilmOverlay() })
                }
            }
        }

        // 5. Switchable Laterna Magica Glass & Shadow Design Options
        StudioCard(
            title = "Laterna Magica Design, Glas & Schatten",
            subtitle = "Standard: Semi-transparenter Glas-Modus ohne Schatten — alle Optionen jederzeit umschaltbar."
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
                    label = if (state.glassUi) "Glas-Modus: AN" else "Glas-Modus: AUS",
                    selected = state.glassUi,
                    onClick = { vm.toggleGlassUi() }
                )
                PillChip(
                    label = if (state.tactileShadows) "Plastische Schatten: AN" else "Plastische Schatten: AUS",
                    selected = state.tactileShadows,
                    onClick = { vm.toggleTactileShadows() }
                )
                PillChip(
                    label = if (state.canvasCardShadow) "Bild-Kartenschatten: AN" else "Bild-Kartenschatten: AUS",
                    selected = state.canvasCardShadow,
                    onClick = { vm.toggleCanvasCardShadow() }
                )
            }
            if (state.glassUi) {
                Spacer(Modifier.height(8.dp))
                StudioSlider(
                    label = "Glas-Deckkraft",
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
