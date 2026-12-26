package de.spektrafilm.studio

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.viewmodel.compose.viewModel
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.AndroidStudioTab
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.ASCII_LOGO_COMPACT
import de.spektrafilm.studio.ui.components.EngravedDivider
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.TactileAccentButton
import de.spektrafilm.studio.ui.components.ZoomableCompareCanvas
import de.spektrafilm.studio.ui.tabs.DarkroomTab
import de.spektrafilm.studio.ui.tabs.DefectsTab
import de.spektrafilm.studio.ui.tabs.FilmTab
import de.spektrafilm.studio.ui.tabs.FrameTab
import de.spektrafilm.studio.ui.tabs.GrainTab
import de.spektrafilm.studio.ui.tabs.LutTab
import de.spektrafilm.studio.ui.tabs.OpticsTab
import de.spektrafilm.studio.ui.tabs.ScannerTab
import de.spektrafilm.studio.ui.tabs.SetupTab
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import de.spektrafilm.studio.ui.theme.SpektrafilmStudioTheme
import de.spektrafilm.studio.ui.theme.TactileDisplayOptions
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val vm: StudioViewModel = viewModel()
            val state by vm.state.collectAsState()

            SpektrafilmStudioTheme(
                palette = state.palette,
                tactileOptions = TactileDisplayOptions(
                    tactileShadows = state.tactileShadows,
                    canvasCardShadow = state.canvasCardShadow
                )
            ) {
                SpektrafilmStudioScreen(state = state, vm = vm)
            }
        }
    }
}

@Composable
private fun SpektrafilmStudioScreen(state: StudioUiState, vm: StudioViewModel) {
    val palette = LocalDarkroomPalette.current

    // Photo picker (JPG/PNG) + fallback document picker for RAW (.RW2/.DNG)
    val photoPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.PickVisualMedia()
    ) { uri -> if (uri != null) vm.loadImageUri(uri) }

    val rawOrAnyImagePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.loadImageUri(uri) }

    val lutPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.importLutUri(uri) }

    val presetBundlePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.importPresetBundleUri(uri) }

    val spektraUpdatePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.importSpektrafilmUpdateUri(uri) }

    val depthMapPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.loadDepthMapUri(uri) }

    val ed = if (state.recipeJson.length > 2) RecipeEditor(state.recipeJson) else null
    val filmActive = ed?.getBool("film_active", default = true) ?: false
    val activeFilmId = ed?.getString("film_profile", default = "kodak_portra_400") ?: "kodak_portra_400"
    val activeFilmName = if (!filmActive) {
        "Original"
    } else {
        state.catalog.films.firstOrNull { it.id == activeFilmId }?.displayName ?: activeFilmId
    }
    val activeMm = ed?.getFloat("runtime", "camera", "film_format_mm", default = 36f) ?: 36f
    val activeCs = ed?.getString("export", "output_color_space", default = "adobe_rgb") ?: "adobe_rgb"
    val activeMode = ed?.getString("mode", default = "spektrafilm") ?: "spektrafilm"
    val paperFrameActive = ed?.getBool("paper_frame", "active", default = false) ?: false

    val hudText = buildString {
        append(activeFilmName)
        append(" · %.1fmm".format(activeMm))
        if (state.imageWidth > 0) append(" · ${state.imageWidth}×${state.imageHeight}")
        if (state.lastRenderMs > 0) append(" · ${state.lastRenderMs}ms")
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.canvas)
            .statusBarsPadding()
            .navigationBarsPadding()
    ) {
        // 1. Compact Laterna Magica Tactile Top Bar (guaranteed overflow-safe on 360-412 dp phones)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.topBar)
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    Text(
                        text = ASCII_LOGO_COMPACT,
                        color = palette.accent,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1
                    )
                    Text(
                        text = "LATERNA MAGICA",
                        color = palette.textPrimary,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 0.8.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                Text(
                    text = if (activeCs == "adobe_rgb") "Adobe RGB · 100%" else "sRGB · 100%",
                    color = palette.textMuted,
                    fontSize = 10.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                PillChip(
                    label = "Foto",
                    selected = false,
                    onClick = {
                        photoPicker.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
                        )
                    }
                )
                PillChip(
                    label = "RAW",
                    selected = false,
                    onClick = { rawOrAnyImagePicker.launch(arrayOf("*/*")) }
                )
                TactileAccentButton(
                    label = if (state.isExporting) "…" else "100%",
                    enabled = state.originalBitmap != null && !state.isExporting,
                    onClick = { vm.exportFullResToGallery() }
                )
            }
        }
        EngravedDivider()

        // Export progress bar + Cancel button when exporting full-res
        if (state.isExporting) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.panel)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                LinearProgressIndicator(
                    progress = { state.exportProgress },
                    color = palette.accent,
                    trackColor = palette.elevated,
                    modifier = Modifier.weight(1f)
                )
                Spacer(Modifier.width(10.dp))
                PillChip(label = "Abbrechen", selected = false, onClick = { vm.cancelExport() })
            }
        }

        // Error banner if present
        state.errorMessage?.let { err ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xFF3A1A1A))
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(text = err, color = Color(0xFFFFB0B0), fontSize = 11.5.sp, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(8.dp))
                PillChip(label = "OK", selected = false, onClick = { vm.clearError() })
            }
        }

        // 2. Top Half: Interactive Zoomable / Press-and-Hold Compare Preview Canvas
        val bokehActive = ed?.getBool("vintage_bokeh", "active", default = false) ?: false
        val focusX = ed?.getFloat("vintage_bokeh", "focus_x", default = 0.5f) ?: 0.5f
        val focusY = ed?.getFloat("vintage_bokeh", "focus_y", default = 0.5f) ?: 0.5f
        val focusRadius = ed?.getFloat("vintage_bokeh", "focus_radius", default = 0.24f) ?: 0.24f
        val zoneAspect = ed?.getFloat("vintage_bokeh", "zone_aspect", default = 1.0f) ?: 1.0f
        val zoneAngleDeg = ed?.getFloat("vintage_bokeh", "zone_angle_deg", default = 0f) ?: 0f
        val isExternalDepth = ed?.getString("vintage_bokeh", "depth_source", default = "radial_zone") == "external_map"

        ZoomableCompareCanvas(
            processed = state.previewBitmap ?: state.originalBitmap,
            original = state.originalBitmap,
            isRendering = state.isRendering,
            hudText = hudText,
            onPickImageClick = {
                photoPicker.launch(
                    PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
                )
            },
            paperFrameActive = paperFrameActive,
            bokehActive = bokehActive,
            focusPickMode = state.focusPickMode,
            showFocusOverlay = state.showFocusOverlay,
            focusX = focusX,
            focusY = focusY,
            focusRadius = focusRadius,
            zoneAspect = zoneAspect,
            zoneAngleDeg = zoneAngleDeg,
            isExternalDepth = isExternalDepth,
            onPickFocusPoint = { u, v -> vm.pickFocusPoint(u, v) },
            modifier = Modifier
                .fillMaxWidth()
                .weight(0.45f)
        )

        HorizontalDivider(color = palette.border)

        // 3. Modular 9-Tab Studio Navigation Strip + quick Undo/Redo & Shadow toggle
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.topBar)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 10.dp, vertical = 7.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (state.canUndo) {
                PillChip(label = "↶", selected = false, onClick = { vm.undo() })
            }
            if (state.canRedo) {
                PillChip(label = "↷", selected = false, onClick = { vm.redo() })
            }
            PillChip(
                label = "Schatten",
                selected = state.tactileShadows,
                onClick = { vm.toggleAllShadowsQuick() }
            )
            for (tab in AndroidStudioTab.entries) {
                val disabled = activeMode == "lut_plus_analog_optics" &&
                    (tab == AndroidStudioTab.Film || tab == AndroidStudioTab.Darkroom)
                PillChip(
                    label = tab.label,
                    selected = state.activeTab == tab,
                    enabled = !disabled,
                    onClick = { vm.selectTab(tab) }
                )
            }
        }
        HorizontalDivider(color = palette.border)

        // 4. Bottom Half: Active Tab Controls (Scrollable)
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(0.55f)
                .background(palette.panel)
        ) {
            if (!state.initialized) {
                Text(
                    text = state.statusMessage,
                    color = palette.textMuted,
                    modifier = Modifier.align(Alignment.Center)
                )
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .padding(12.dp)
                ) {
                    when (state.activeTab) {
                        AndroidStudioTab.Film -> FilmTab(state, vm)
                        AndroidStudioTab.Optics -> OpticsTab(
                            state = state,
                            vm = vm,
                            onPickDepthMapClick = {
                                depthMapPicker.launch(arrayOf("image/*"))
                            }
                        )
                        AndroidStudioTab.Grain -> GrainTab(state, vm)
                        AndroidStudioTab.Darkroom -> DarkroomTab(state, vm)
                        AndroidStudioTab.Frame -> FrameTab(state, vm)
                        AndroidStudioTab.Scanner -> ScannerTab(state, vm)
                        AndroidStudioTab.Defects -> DefectsTab(state, vm)
                        AndroidStudioTab.Lut -> LutTab(
                            state = state,
                            vm = vm,
                            onImportLutClick = { lutPicker.launch(arrayOf("*/*")) }
                        )
                        AndroidStudioTab.Setup -> SetupTab(
                            state = state,
                            vm = vm,
                            onImportPresetBundleClick = { presetBundlePicker.launch(arrayOf("*/*")) },
                            onImportSpektrafilmUpdateClick = { spektraUpdatePicker.launch(arrayOf("*/*")) }
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    Text(
                        text = state.statusMessage,
                        color = palette.textMuted,
                        fontSize = 11.sp
                    )
                    Spacer(Modifier.height(16.dp))
                }
            }
        }
    }
}
