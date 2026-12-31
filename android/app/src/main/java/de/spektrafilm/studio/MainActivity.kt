package de.spektrafilm.studio

import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.viewmodel.compose.viewModel
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.ui.AndroidStudioTab
import de.spektrafilm.studio.ui.StudioUiState
import de.spektrafilm.studio.ui.StudioViewModel
import de.spektrafilm.studio.ui.components.ASCII_LOGO_COMPACT
import de.spektrafilm.studio.ui.components.EngravedDivider
import de.spektrafilm.studio.ui.components.LiveRgbHistogram
import de.spektrafilm.studio.ui.components.PillChip
import de.spektrafilm.studio.ui.components.S9LutExportDialog
import de.spektrafilm.studio.ui.components.TactileAccentButton
import de.spektrafilm.studio.ui.components.ZoomableCompareCanvas
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.tabs.DarkroomTab
import de.spektrafilm.studio.ui.tabs.DefectsTab
import de.spektrafilm.studio.ui.tabs.DoubleExposureTab
import de.spektrafilm.studio.ui.tabs.FilmTab
import de.spektrafilm.studio.ui.tabs.FrameTab
import de.spektrafilm.studio.ui.tabs.GrainTab
import de.spektrafilm.studio.ui.tabs.LutTab
import de.spektrafilm.studio.ui.tabs.MatchTab
import de.spektrafilm.studio.ui.tabs.OpticsTab
import de.spektrafilm.studio.ui.tabs.ScannerTab
import de.spektrafilm.studio.ui.tabs.SetupTab
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import de.spektrafilm.studio.ui.theme.LocalTactileOptions
import de.spektrafilm.studio.ui.theme.RainbowTabAccents
import de.spektrafilm.studio.ui.theme.SpektrafilmStudioTheme
import de.spektrafilm.studio.ui.theme.TactileDisplayOptions
import de.spektrafilm.studio.ui.theme.glassBorder
import de.spektrafilm.studio.ui.theme.panelSurface
import de.spektrafilm.studio.ui.theme.topBarSurface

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
                    canvasCardShadow = state.canvasCardShadow,
                    glassUi = state.glassUi,
                    glassOpacity = state.glassOpacity
                ),
                appLang = state.resolvedLanguage
            ) {
                SpektrafilmStudioScreen(state = state, vm = vm)
            }
        }
    }
}

@Composable
private fun SpektrafilmStudioScreen(state: StudioUiState, vm: StudioViewModel) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current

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

    val referencePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.analyzeReferenceUri(uri) }

    val secondExposurePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri -> if (uri != null) vm.loadSecondExposureUri(uri) }

    val s9LutCreateLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri -> if (uri != null) vm.exportLumixS9LutToUri(uri) }

    val ed = if (state.recipeJson.length > 2) RecipeEditor(state.recipeJson) else null
    val filmActive = ed?.getBool("film_active", default = true) ?: false
    val activeFilmId = ed?.getString("film_profile", default = "kodak_portra_400") ?: "kodak_portra_400"
    val activeFilmName = if (!filmActive) {
        tr("app.original")
    } else {
        state.catalog.films.firstOrNull { it.id == activeFilmId }?.displayName ?: activeFilmId
    }
    val activeMm = ed?.getFloat("runtime", "camera", "film_format_mm", default = 36f) ?: 36f
    val activeCs = ed?.getString("export", "output_color_space", default = "adobe_rgb") ?: "adobe_rgb"
    val activeMode = ed?.getString("mode", default = "spektrafilm") ?: "spektrafilm"
    val paperFrameActive = ed?.getBool("paper_frame", "active", default = false) ?: false

    val bokehActive = ed?.getBool("vintage_bokeh", "active", default = false) ?: false
    val focusX = ed?.getFloat("vintage_bokeh", "focus_x", default = 0.5f) ?: 0.5f
    val focusY = ed?.getFloat("vintage_bokeh", "focus_y", default = 0.5f) ?: 0.5f
    val focusRadius = ed?.getFloat("vintage_bokeh", "focus_radius", default = 0.24f) ?: 0.24f
    val zoneAspect = ed?.getFloat("vintage_bokeh", "zone_aspect", default = 1.0f) ?: 1.0f
    val zoneAngleDeg = ed?.getFloat("vintage_bokeh", "zone_angle_deg", default = 0f) ?: 0f
    val isExternalDepth = ed?.getString("vintage_bokeh", "depth_source", default = "radial_zone") == "external_map"

    val hudText = buildString {
        append(activeFilmName)
        append(" · %.1fmm".format(activeMm))
        if (state.imageWidth > 0) append(" · ${state.imageWidth}×${state.imageHeight}")
        if (state.lastRenderMs > 0) append(" · ${state.lastRenderMs}ms")
    }

    val openPhoto = {
        photoPicker.launch(
            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
        )
    }

    @Composable
    fun TopBarContent() {
        Row(
            modifier = Modifier
                .fillMaxWidth()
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
                    text = when (activeCs) {
                        "display_p3" -> "Display P3 · 100%"
                        "srgb" -> "sRGB · 100%"
                        else -> "Adobe RGB · 100%"
                    },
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
                PillChip(label = tr("app.photo"), selected = false, onClick = openPhoto)
                PillChip(
                    label = tr("app.raw"),
                    selected = false,
                    onClick = { rawOrAnyImagePicker.launch(arrayOf("*/*")) }
                )
                PillChip(
                    label = "⟳",
                    selected = false,
                    enabled = state.originalBitmap != null,
                    onClick = { vm.rotate90("cw") }
                )
                TactileAccentButton(
                    label = if (state.isExporting) "…" else "100%",
                    enabled = state.originalBitmap != null && !state.isExporting,
                    onClick = { vm.exportFullResToGallery() }
                )
            }
        }
    }

    @Composable
    fun StatusBanners() {
        if (state.isExporting) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.panelSurface(tactile))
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
                PillChip(label = tr("app.cancel"), selected = false, onClick = { vm.cancelExport() })
            }
        }
        state.errorMessage?.let { err ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xE03A1A1A))
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(text = err, color = Color(0xFFFFB0B0), fontSize = 11.5.sp, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(8.dp))
                PillChip(label = tr("app.ok"), selected = false, onClick = { vm.clearError() })
            }
        }
    }

    @Composable
    fun TabStrip(showCollapseToggle: Boolean) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 10.dp, vertical = 7.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (showCollapseToggle) {
                PillChip(
                    label = if (state.inspectorCollapsed) tr("app.panel_show_mobile") else "⌄",
                    selected = !state.inspectorCollapsed,
                    onClick = { vm.toggleInspectorCollapsed() }
                )
            }
            if (state.canUndo) {
                PillChip(label = "↶", selected = false, onClick = { vm.undo() })
            }
            if (state.canRedo) {
                PillChip(label = "↷", selected = false, onClick = { vm.redo() })
            }
            for (tab in AndroidStudioTab.entries) {
                val disabled = activeMode == "lut_plus_analog_optics" &&
                    (tab == AndroidStudioTab.Film || tab == AndroidStudioTab.Darkroom)
                val tabColor = when (tab) {
                    AndroidStudioTab.Film -> RainbowTabAccents.Film
                    AndroidStudioTab.Optics -> RainbowTabAccents.Optics
                    AndroidStudioTab.Grain -> RainbowTabAccents.Grain
                    AndroidStudioTab.Match -> RainbowTabAccents.Match
                    AndroidStudioTab.Double -> RainbowTabAccents.Double
                    AndroidStudioTab.Darkroom -> RainbowTabAccents.Darkroom
                    AndroidStudioTab.Frame -> RainbowTabAccents.Frame
                    AndroidStudioTab.Scanner -> RainbowTabAccents.Scanner
                    AndroidStudioTab.Defects -> RainbowTabAccents.Defects
                    AndroidStudioTab.Lut -> RainbowTabAccents.Lut
                    AndroidStudioTab.Setup -> RainbowTabAccents.Setup
                }
                PillChip(
                    label = tr(tab.key),
                    selected = state.activeTab == tab,
                    enabled = !disabled,
                    accentOverride = tabColor,
                    onClick = {
                        vm.selectTab(tab)
                        if (state.inspectorCollapsed) vm.toggleInspectorCollapsed()
                    }
                )
            }
        }
    }

    @Composable
    fun InspectorBody(modifier: Modifier = Modifier) {
        Box(modifier = modifier) {
            if (!state.initialized) {
                Text(
                    text = state.statusMessage,
                    color = palette.textMuted,
                    modifier = Modifier.align(Alignment.Center)
                )
            } else {
                val activeTabAccent = when (state.activeTab) {
                    AndroidStudioTab.Film -> RainbowTabAccents.Film
                    AndroidStudioTab.Optics -> RainbowTabAccents.Optics
                    AndroidStudioTab.Grain -> RainbowTabAccents.Grain
                    AndroidStudioTab.Match -> RainbowTabAccents.Match
                    AndroidStudioTab.Double -> RainbowTabAccents.Double
                    AndroidStudioTab.Darkroom -> RainbowTabAccents.Darkroom
                    AndroidStudioTab.Frame -> RainbowTabAccents.Frame
                    AndroidStudioTab.Scanner -> RainbowTabAccents.Scanner
                    AndroidStudioTab.Defects -> RainbowTabAccents.Defects
                    AndroidStudioTab.Lut -> RainbowTabAccents.Lut
                    AndroidStudioTab.Setup -> RainbowTabAccents.Setup
                }
                CompositionLocalProvider(
                    LocalDarkroomPalette provides palette.copy(accent = activeTabAccent)
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(12.dp)
                    ) {
                        state.histogram?.let { hist ->
                            LiveRgbHistogram(
                                data = hist,
                                modifier = Modifier.padding(bottom = 10.dp)
                            )
                        }
                        when (state.activeTab) {
                            AndroidStudioTab.Film -> FilmTab(state, vm)
                            AndroidStudioTab.Match -> MatchTab(
                                state = state,
                                vm = vm,
                                onPickReferenceClick = { referencePicker.launch(arrayOf("image/*")) },
                                onExportS9LutClick = { vm.openS9LutDialog() }
                            )
                            AndroidStudioTab.Double -> DoubleExposureTab(
                                state = state,
                                vm = vm,
                                onPickSecondExposureClick = { secondExposurePicker.launch(arrayOf("image/*")) }
                            )
                            AndroidStudioTab.Optics -> OpticsTab(
                                state = state,
                                vm = vm,
                                onPickDepthMapClick = { depthMapPicker.launch(arrayOf("image/*")) }
                            )
                            AndroidStudioTab.Grain -> GrainTab(state, vm)
                            AndroidStudioTab.Darkroom -> DarkroomTab(state, vm)
                            AndroidStudioTab.Frame -> FrameTab(state, vm)
                            AndroidStudioTab.Scanner -> ScannerTab(state, vm)
                            AndroidStudioTab.Defects -> DefectsTab(state, vm)
                            AndroidStudioTab.Lut -> LutTab(
                                state = state,
                                vm = vm,
                                onImportLutClick = { lutPicker.launch(arrayOf("*/*")) },
                                onExportS9LutClick = { vm.openS9LutDialog() }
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

    if (state.glassUi) {
        // === VARIANTE A (Default): Full-Bleed Canvas + Semi-Transparent Floating Smoked-Glass UI ===
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .background(palette.canvas)
                .statusBarsPadding()
                .navigationBarsPadding()
        ) {
            val sheetHeight = if (state.inspectorCollapsed) 52.dp else maxHeight * 0.53f

            // 0. Blurred ambient photo backdrop matching Laterna Magica v1.2.0 smoked-glass spec
            val ambientBmp = state.previewBitmap ?: state.originalBitmap
            if (ambientBmp != null) {
                val ambMod = Modifier
                    .fillMaxSize()
                    .alpha(0.14f)
                    .let { if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) it.blur(26.dp) else it }
                Image(
                    bitmap = ambientBmp.asImageBitmap(),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = ambMod
                )
            }

            // 1. Edge-to-edge full-screen photo canvas behind floating smoked-glass overlays
            ZoomableCompareCanvas(
                processed = state.previewBitmap ?: state.originalBitmap,
                original = state.originalBitmap,
                isRendering = state.isRendering,
                hudText = hudText,
                onPickImageClick = openPhoto,
                safeTopPadding = 66.dp,
                safeBottomPadding = sheetHeight + 10.dp,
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
                modifier = Modifier.fillMaxSize()
            )

            // 2. Floating smoked-glass top bar + optional progress/error banners
            Column(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Surface(
                    color = palette.topBarSurface(tactile),
                    shape = RoundedCornerShape(14.dp),
                    border = BorderStroke(1.dp, palette.glassBorder(tactile)),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    TopBarContent()
                }
                StatusBanners()
            }

            // 3. Floating smoked-glass bottom inspector sheet (collapsible for full-bleed photo view)
            Surface(
                color = palette.panelSurface(tactile),
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, palette.glassBorder(tactile)),
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 6.dp)
                    .height(sheetHeight)
            ) {
                Column(modifier = Modifier.fillMaxSize()) {
                    TabStrip(showCollapseToggle = true)
                    if (!state.inspectorCollapsed) {
                        HorizontalDivider(color = palette.glassBorder(tactile))
                        InspectorBody(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f)
                        )
                    }
                }
            }
        }
    } else {
        // === CLASSIC DOCKED LAYOUT ===
        Column(
            modifier = Modifier
                .fillMaxSize()
                .background(palette.canvas)
                .statusBarsPadding()
                .navigationBarsPadding()
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.topBar)
            ) {
                TopBarContent()
            }
            EngravedDivider()
            StatusBanners()

            ZoomableCompareCanvas(
                processed = state.previewBitmap ?: state.originalBitmap,
                original = state.originalBitmap,
                isRendering = state.isRendering,
                hudText = hudText,
                onPickImageClick = openPhoto,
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
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.topBar)
            ) {
                TabStrip(showCollapseToggle = false)
            }
            HorizontalDivider(color = palette.border)

            InspectorBody(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(0.55f)
                    .background(palette.panel)
            )
        }
    }

    if (state.showS9LutDialog) {
        S9LutExportDialog(
            selectedSpace = state.s9ExportSpace,
            selectedOutputSpace = state.s9ExportOutputSpace,
            selectedFormat = state.s9ExportFormat,
            selectedSize = state.s9ExportSize,
            onSelectSpace = { vm.setS9ExportSpace(it) },
            onSelectOutputSpace = { vm.setS9ExportOutputSpace(it) },
            onSelectFormat = { vm.setS9ExportFormat(it) },
            onSelectSize = { vm.setS9ExportSize(it) },
            onDismiss = { vm.dismissS9LutDialog() },
            onConfirmSave = {
                s9LutCreateLauncher.launch(vm.suggestedS9LutFilename())
            }
        )
    }
}
