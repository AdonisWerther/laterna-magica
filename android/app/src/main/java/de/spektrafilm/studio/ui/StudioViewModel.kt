package de.spektrafilm.studio.ui

import android.app.Application
import android.graphics.Bitmap
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import de.spektrafilm.studio.NativeBridge
import de.spektrafilm.studio.data.AssetSync
import de.spektrafilm.studio.data.CatalogParser
import de.spektrafilm.studio.data.MediaExporter
import de.spektrafilm.studio.data.RawPresetDto
import de.spektrafilm.studio.data.RecipeEditor
import de.spektrafilm.studio.data.ScannerPresetDto
import de.spektrafilm.studio.data.StarterLookDto
import de.spektrafilm.studio.data.StudioCatalog
import de.spektrafilm.studio.ui.theme.DarkroomPalette
import de.spektrafilm.studio.ui.theme.StudioPalettes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File

enum class AndroidStudioTab(val label: String) {
    Film("Film"),
    Optics("Optik"),
    Grain("Korn"),
    Darkroom("Labor"),
    Frame("Rahmen"),
    Scanner("Scan"),
    Defects("Defekte"),
    Lut("LUT"),
    Setup("Setup")
}

data class StudioUiState(
    val initialized: Boolean = false,
    val catalog: StudioCatalog = StudioCatalog(),
    val recipeJson: String = "{}",
    val recipeRevision: Long = 0L,
    val activeTab: AndroidStudioTab = AndroidStudioTab.Film,
    val filmCategoryFilter: String = "Alle",
    val showApproximateFilms: Boolean = true,
    val palette: DarkroomPalette = StudioPalettes.LaternaTactile,
    val tactileShadows: Boolean = false,
    val canvasCardShadow: Boolean = false,
    val glassUi: Boolean = true,
    val glassOpacity: Float = 0.78f,
    val inspectorCollapsed: Boolean = false,
    val focusPickMode: Boolean = false,
    val showFocusOverlay: Boolean = true,
    val depthMapName: String? = null,
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val imageName: String? = null,
    val imageWidth: Int = 0,
    val imageHeight: Int = 0,
    val originalBitmap: Bitmap? = null,
    val previewBitmap: Bitmap? = null,
    val lastRenderMs: Int = 0,
    val isRendering: Boolean = false,
    val isExporting: Boolean = false,
    val exportProgress: Float = 0f,
    val isUpdatingSpektra: Boolean = false,
    val remoteRelease: MediaExporter.GithubRelease? = null,
    val statusMessage: String = "Initialisiere Laterna Magica…",
    val errorMessage: String? = null
)

class StudioViewModel(application: Application) : AndroidViewModel(application) {
    private val _state = MutableStateFlow(StudioUiState())
    val state: StateFlow<StudioUiState> = _state.asStateFlow()

    private var previewJob: Job? = null
    private val previewMaxDim = 1280
    private val undoStack = ArrayDeque<String>()
    private val redoStack = ArrayDeque<String>()
    private var lastUndoPushMs = 0L

    private val uiPrefs = application.getSharedPreferences("laterna_magica_ui", android.content.Context.MODE_PRIVATE)

    init {
        val savedPalette = StudioPalettes.byId(uiPrefs.getString("palette_id", StudioPalettes.LaternaTactile.id) ?: "")
        val savedTactile = uiPrefs.getBoolean("tactile_shadows", false)
        val savedCardShadow = uiPrefs.getBoolean("canvas_card_shadow", false)
        val savedGlassUi = uiPrefs.getBoolean("glass_ui", true)
        val savedGlassOpacity = uiPrefs.getFloat("glass_opacity", 0.78f).coerceIn(0.45f, 1.0f)
        _state.update {
            it.copy(
                palette = savedPalette,
                tactileShadows = savedTactile,
                canvasCardShadow = savedCardShadow,
                glassUi = savedGlassUi,
                glassOpacity = savedGlassOpacity
            )
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val (dataDir, userDir) = AssetSync.ensureBundledDataExtracted(ctx)
                val initJson = NativeBridge.nativeInit(dataDir.absolutePath, userDir.absolutePath)
                val catalog = CatalogParser.parseCatalog(initJson).getOrThrow()
                val defaultEd = RecipeEditor(NativeBridge.nativeDefaultRecipeJson())
                randomizeDefectSeedsInPlace(defaultEd)
                catalog to defaultEd.toJson()
            }.onSuccess { (catalog, defaultRecipe) ->
                _state.update {
                    it.copy(
                        initialized = true,
                        catalog = catalog,
                        recipeJson = defaultRecipe,
                        statusMessage = "Laterna Magica bereit (${catalog.films.size} Filme · ${catalog.prints.size} Papiere)"
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(errorMessage = "Engine-Start fehlgeschlagen: ${err.message}")
                }
            }
        }
    }

    private fun freshSeed(): Long {
        val raw = NativeBridge.nativeFreshRandomSeed() and 0x7FFF_FFFF_FFFF_FFFFL
        if (raw > 0L) return raw
        val fallback = (System.nanoTime() xor 0x517CC1B727220A95L) and 0x7FFF_FFFF_FFFF_FFFFL
        return if (fallback > 0L) fallback else 1L
    }

    private fun randomizeDefectSeedsInPlace(ed: RecipeEditor) {
        if (ed.getBool("analog_defects", "scratches", "auto_randomize_seed", default = true)) {
            ed.setLong(freshSeed(), "analog_defects", "scratches", "seed")
        }
        if (ed.getBool("analog_defects", "light_leaks", "auto_randomize_seed", default = true)) {
            ed.setLong(freshSeed(), "analog_defects", "light_leaks", "seed")
        }
        ed.setLong(freshSeed(), "scanner_fx", "seed")
    }

    fun selectTab(tab: AndroidStudioTab) {
        _state.update { it.copy(activeTab = tab) }
    }

    fun selectFilmCategory(cat: String) {
        _state.update { it.copy(filmCategoryFilter = cat) }
    }

    fun setShowApproximateFilms(show: Boolean) {
        _state.update { it.copy(showApproximateFilms = show) }
    }

    fun selectPalette(palette: DarkroomPalette) {
        uiPrefs.edit().putString("palette_id", palette.id).apply()
        _state.update { it.copy(palette = palette) }
    }

    fun toggleTactileShadows() {
        val next = !_state.value.tactileShadows
        uiPrefs.edit().putBoolean("tactile_shadows", next).apply()
        _state.update { it.copy(tactileShadows = next) }
    }

    fun toggleCanvasCardShadow() {
        val next = !_state.value.canvasCardShadow
        uiPrefs.edit().putBoolean("canvas_card_shadow", next).apply()
        _state.update { it.copy(canvasCardShadow = next) }
    }

    fun toggleAllShadowsQuick() {
        val next = !_state.value.tactileShadows
        uiPrefs.edit()
            .putBoolean("tactile_shadows", next)
            .putBoolean("canvas_card_shadow", next)
            .apply()
        _state.update { it.copy(tactileShadows = next, canvasCardShadow = next) }
    }

    fun toggleGlassUi() {
        val next = !_state.value.glassUi
        uiPrefs.edit().putBoolean("glass_ui", next).apply()
        _state.update { it.copy(glassUi = next, inspectorCollapsed = if (!next) false else it.inspectorCollapsed) }
    }

    fun setGlassOpacity(opacity: Float) {
        val clamped = opacity.coerceIn(0.45f, 1.0f)
        uiPrefs.edit().putFloat("glass_opacity", clamped).apply()
        _state.update { it.copy(glassOpacity = clamped) }
    }

    fun toggleInspectorCollapsed() {
        _state.update { it.copy(inspectorCollapsed = !it.inspectorCollapsed) }
    }

    fun clearError() {
        _state.update { it.copy(errorMessage = null) }
    }

    fun toggleFocusPickMode() {
        _state.update { it.copy(focusPickMode = !it.focusPickMode) }
    }

    fun setShowFocusOverlay(show: Boolean) {
        _state.update { it.copy(showFocusOverlay = show) }
    }

    fun pickFocusPoint(u: Float, v: Float) {
        val nu = u.coerceIn(0f, 1f)
        val nv = v.coerceIn(0f, 1f)
        val ed = RecipeEditor(_state.value.recipeJson)
        val isExternal = ed.getString("vintage_bokeh", "depth_source", default = "radial_zone") == "external_map"
        val invert = ed.getBool("vintage_bokeh", "invert_depth", default = false)
        val sampled = if (isExternal) NativeBridge.nativeSampleDepthMap(nu, nv) else -1f

        editRecipe { r ->
            r.setFloat(nu, "vintage_bokeh", "focus_x")
            r.setFloat(nv, "vintage_bokeh", "focus_y")
            if (isExternal && sampled >= 0f) {
                r.setFloat(if (invert) 1f - sampled else sampled, "vintage_bokeh", "focus_depth")
            }
        }
        _state.update { it.copy(focusPickMode = false, statusMessage = "Fokuspunkt gesetzt (%.2f, %.2f)".format(nu, nv)) }
    }

    fun applyBokehPreset(preset: RawPresetDto) {
        val pActive = preset.paramsJson.optBoolean("active", true)
        editRecipe { ed ->
            val prevFx = ed.getFloat("vintage_bokeh", "focus_x", default = 0.5f)
            val prevFy = ed.getFloat("vintage_bokeh", "focus_y", default = 0.5f)
            val prevSrc = ed.getString("vintage_bokeh", "depth_source", default = "radial_zone")
            val prevDepth = ed.getFloat("vintage_bokeh", "focus_depth", default = 0.35f)
            val prevInv = ed.getBool("vintage_bokeh", "invert_depth", default = false)
            ed.setObject(preset.paramsJson, "vintage_bokeh")
            ed.setFloat(prevFx, "vintage_bokeh", "focus_x")
            ed.setFloat(prevFy, "vintage_bokeh", "focus_y")
            ed.setString(prevSrc, "vintage_bokeh", "depth_source")
            ed.setFloat(prevDepth, "vintage_bokeh", "focus_depth")
            ed.setBool(prevInv, "vintage_bokeh", "invert_depth")
        }
        if (!pActive) {
            _state.update { it.copy(focusPickMode = false) }
        }
    }

    fun applyCaPreset(preset: RawPresetDto) {
        editRecipe { ed -> ed.setObject(preset.paramsJson, "chromatic_aberration") }
    }

    fun applyLightLeakPreset(preset: RawPresetDto) {
        editRecipe { ed ->
            val keepAuto = ed.getBool("analog_defects", "light_leaks", "auto_randomize_seed", default = true)
            val prevSeed = ed.getLong("analog_defects", "light_leaks", "seed", default = 4207L)
            ed.setObject(preset.paramsJson, "analog_defects", "light_leaks")
            ed.setBool(keepAuto, "analog_defects", "light_leaks", "auto_randomize_seed")
            ed.setLong(if (keepAuto) freshSeed() else prevSeed, "analog_defects", "light_leaks", "seed")
        }
    }

    fun applyScratchPreset(preset: RawPresetDto) {
        editRecipe { ed ->
            val keepAuto = ed.getBool("analog_defects", "scratches", "auto_randomize_seed", default = true)
            val prevSeed = ed.getLong("analog_defects", "scratches", "seed", default = 9183L)
            ed.setObject(preset.paramsJson, "analog_defects", "scratches")
            ed.setBool(keepAuto, "analog_defects", "scratches", "auto_randomize_seed")
            ed.setLong(if (keepAuto) freshSeed() else prevSeed, "analog_defects", "scratches", "seed")
        }
    }

    fun applyFramePreset(preset: RawPresetDto) {
        editRecipe { ed -> ed.setObject(preset.paramsJson, "paper_frame") }
    }

    fun randomizeLightLeakSeed() {
        editRecipe { ed ->
            ed.setLong(freshSeed(), "analog_defects", "light_leaks", "seed")
        }
    }

    fun randomizeScratchSeed() {
        editRecipe { ed ->
            ed.setLong(freshSeed(), "analog_defects", "scratches", "seed")
        }
    }

    fun loadDepthMapUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "depth_in", "depth.png")
                val resp = JSONObject(NativeBridge.nativeLoadDepthMap(cached.absolutePath))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Tiefenkarte fehlgeschlagen"))
                cached.name
            }.onSuccess { name ->
                _state.update { it.copy(depthMapName = name, statusMessage = "Tiefenkarte geladen: $name") }
                editRecipe { ed ->
                    ed.setBool(true, "vintage_bokeh", "active")
                    ed.setString("external_map", "vintage_bokeh", "depth_source")
                }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = "Tiefenkarte konnte nicht geladen werden: ${err.message}") }
            }
        }
    }

    fun clearDepthMap() {
        viewModelScope.launch(Dispatchers.IO) {
            NativeBridge.nativeClearDepthMap()
            _state.update { it.copy(depthMapName = null, statusMessage = "Tiefenkarte entfernt") }
            editRecipe { ed ->
                ed.setString("radial_zone", "vintage_bokeh", "depth_source")
            }
        }
    }

    fun undo() {
        val prev = undoStack.removeLastOrNull() ?: return
        val cur = _state.value.recipeJson
        if (cur.length >= 2) {
            redoStack.addLast(cur)
            if (redoStack.size > 50) redoStack.removeFirst()
        }
        _state.update {
            it.copy(
                recipeJson = prev,
                recipeRevision = it.recipeRevision + 1,
                canUndo = undoStack.isNotEmpty(),
                canRedo = redoStack.isNotEmpty(),
                focusPickMode = false,
                statusMessage = "Schritt rückgängig gemacht"
            )
        }
        schedulePreviewRender(immediate = true)
    }

    fun redo() {
        val next = redoStack.removeLastOrNull() ?: return
        val cur = _state.value.recipeJson
        if (cur.length >= 2) {
            undoStack.addLast(cur)
            if (undoStack.size > 50) undoStack.removeFirst()
        }
        _state.update {
            it.copy(
                recipeJson = next,
                recipeRevision = it.recipeRevision + 1,
                canUndo = undoStack.isNotEmpty(),
                canRedo = redoStack.isNotEmpty(),
                focusPickMode = false,
                statusMessage = "Schritt wiederhergestellt"
            )
        }
        schedulePreviewRender(immediate = true)
    }

    private fun pushUndoSnapshot(prevJson: String) {
        if (prevJson.length < 2) return
        val now = System.currentTimeMillis()
        // Coalesce rapid slider drags within 450 ms into a single undo step
        if (undoStack.isNotEmpty() && now - lastUndoPushMs < 450L) {
            lastUndoPushMs = now
            return
        }
        lastUndoPushMs = now
        if (undoStack.lastOrNull() != prevJson) {
            undoStack.addLast(prevJson)
            if (undoStack.size > 50) undoStack.removeFirst()
            redoStack.clear()
        }
    }

    fun editRecipe(mutator: (RecipeEditor) -> Unit) {
        val current = _state.value.recipeJson
        if (current.length < 2) return
        val editor = RecipeEditor(current)
        mutator(editor)
        val updatedJson = editor.toJson()
        if (updatedJson != current) {
            pushUndoSnapshot(current)
        }
        _state.update {
            it.copy(
                recipeJson = updatedJson,
                recipeRevision = it.recipeRevision + 1,
                canUndo = undoStack.isNotEmpty(),
                canRedo = redoStack.isNotEmpty(),
                errorMessage = null
            )
        }
        schedulePreviewRender()
    }

    fun applyHalationPreset(preset: ScannerPresetDto) {
        editRecipe { ed ->
            val o = preset.rawJson
            ed.setBool(o.optBoolean("active", true), "runtime", "film_render", "halation", "active")
            ed.setFloat(o.optDouble("halation_amount", 1.0).toFloat(), "runtime", "film_render", "halation", "halation_amount")
            ed.setFloat(o.optDouble("halation_spatial_scale", 1.5).toFloat(), "runtime", "film_render", "halation", "halation_spatial_scale")
            ed.setFloat(o.optDouble("scatter_amount", 1.0).toFloat(), "runtime", "film_render", "halation", "scatter_amount")
            ed.setFloat(o.optDouble("scatter_spatial_scale", 1.0).toFloat(), "runtime", "film_render", "halation", "scatter_spatial_scale")
            val hs = o.optJSONArray("halation_strength")
            if (hs != null && hs.length() >= 3) {
                ed.setArrayFloat(0, hs.optDouble(0, 0.05).toFloat(), "runtime", "film_render", "halation", "halation_strength")
                ed.setArrayFloat(1, hs.optDouble(1, 0.015).toFloat(), "runtime", "film_render", "halation", "halation_strength")
                ed.setArrayFloat(2, hs.optDouble(2, 0.0).toFloat(), "runtime", "film_render", "halation", "halation_strength")
            }
            ed.setFloat(o.optDouble("boost_ev", 0.0).toFloat(), "runtime", "film_render", "halation", "boost_ev")
            ed.setFloat(o.optDouble("protect_ev", 2.2).toFloat(), "runtime", "film_render", "halation", "protect_ev")
        }
    }

    fun selectFilmStock(filmId: String) {
        if (filmId.isEmpty() || filmId == "none") {
            editRecipe { ed -> ed.setBool(false, "film_active") }
            return
        }
        val info = _state.value.catalog.films.firstOrNull { it.id == filmId }
        editRecipe { ed ->
            ed.setBool(true, "film_active")
            ed.setString(filmId, "film_profile")
            ed.setString(null, "print_profile")
            ed.setString(null, "runtime", "film_render", "development_time")
            // Positive slide films (Provia, Velvia, Ektachrome, Kodachrome, Tri-X) scan directly!
            if (info?.isPositive == true) {
                ed.setBool(true, "scan_film")
                ed.setBool(false, "force_print_positive")
            } else {
                ed.setBool(false, "scan_film")
            }
            // Authentic per-stock antihalation baseline
            if (ed.getBool("runtime", "film_render", "halation", "active", default = true)) {
                when (info?.antihalation?.lowercase()) {
                    "no", "none" -> {
                        ed.setFloat(2.2f, "runtime", "film_render", "halation", "halation_amount")
                        ed.setFloat(3.8f, "runtime", "film_render", "halation", "halation_spatial_scale")
                        ed.setArrayFloat(0, 0.19f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(1, 0.050f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(2, 0.004f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setFloat(2.0f, "runtime", "film_render", "halation", "boost_ev")
                        ed.setFloat(2.1f, "runtime", "film_render", "halation", "protect_ev")
                    }
                    "weak" -> {
                        ed.setFloat(1.5f, "runtime", "film_render", "halation", "halation_amount")
                        ed.setFloat(2.2f, "runtime", "film_render", "halation", "halation_spatial_scale")
                        ed.setArrayFloat(0, 0.085f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(1, 0.024f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(2, 0.0f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setFloat(1.3f, "runtime", "film_render", "halation", "boost_ev")
                        ed.setFloat(2.2f, "runtime", "film_render", "halation", "protect_ev")
                    }
                    else -> {
                        ed.setFloat(1.0f, "runtime", "film_render", "halation", "halation_amount")
                        ed.setFloat(1.6f, "runtime", "film_render", "halation", "halation_spatial_scale")
                        ed.setArrayFloat(0, 0.055f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(1, 0.016f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setArrayFloat(2, 0.0f, "runtime", "film_render", "halation", "halation_strength")
                        ed.setFloat(0.8f, "runtime", "film_render", "halation", "boost_ev")
                        ed.setFloat(2.4f, "runtime", "film_render", "halation", "protect_ev")
                    }
                }
            }
        }
    }

    fun applyScannerPreset(preset: ScannerPresetDto) {
        editRecipe { ed ->
            val o = preset.rawJson
            ed.setFloat(o.optDouble("lens_blur", 0.0).toFloat(), "runtime", "scanner", "lens_blur")
            val usm = o.optJSONArray("unsharp_mask")
            if (usm != null && usm.length() >= 2) {
                ed.setArrayFloat(0, usm.optDouble(0, 0.7).toFloat(), "runtime", "scanner", "unsharp_mask")
                ed.setArrayFloat(1, usm.optDouble(1, 0.7).toFloat(), "runtime", "scanner", "unsharp_mask")
            }
            ed.setBool(o.optBoolean("white_correction", false), "runtime", "scanner", "white_correction")
            ed.setBool(o.optBoolean("black_correction", false), "runtime", "scanner", "black_correction")
            ed.setFloat(o.optDouble("white_level", 0.98).toFloat(), "runtime", "scanner", "white_level")
            ed.setFloat(o.optDouble("black_level", 0.01).toFloat(), "runtime", "scanner", "black_level")

            val ga = o.optBoolean("glare_active", true)
            val gp = o.optDouble("glare_percent", 0.03).toFloat()
            val gr = o.optDouble("glare_roughness", 0.7).toFloat()
            val gb = o.optDouble("glare_blur", 0.5).toFloat()
            for (stage in listOf("film_render", "print_render")) {
                ed.setBool(ga, "runtime", stage, "glare", "active")
                ed.setFloat(gp, "runtime", stage, "glare", "percent")
                ed.setFloat(gr, "runtime", stage, "glare", "roughness")
                ed.setFloat(gb, "runtime", stage, "glare", "blur")
            }

            val fx = o.optJSONObject("scanner_fx")
            if (fx != null) {
                ed.setString(fx.optString("preset_id", preset.id), "scanner_fx", "preset_id")
                ed.setFloat(fx.optDouble("light_noise_amount", 0.0).toFloat(), "scanner_fx", "light_noise_amount")
                ed.setFloat(fx.optDouble("shadow_noise_amount", 0.0).toFloat(), "scanner_fx", "shadow_noise_amount")
                ed.setFloat(fx.optDouble("chroma_noise_ratio", 0.3).toFloat(), "scanner_fx", "chroma_noise_ratio")
            }
        }
    }

    fun applyStarterLook(look: StarterLookDto) {
        val current = _state.value.recipeJson
        pushUndoSnapshot(current)
        val currentCs = RecipeEditor(current).getString("export", "output_color_space", default = "adobe_rgb")
        val next = RecipeEditor(look.recipeJson).apply {
            setString(currentCs, "export", "output_color_space")
            randomizeDefectSeedsInPlace(this)
        }
        _state.update {
            it.copy(
                recipeJson = next.toJson(),
                recipeRevision = it.recipeRevision + 1,
                canUndo = undoStack.isNotEmpty(),
                canRedo = redoStack.isNotEmpty(),
                focusPickMode = false,
                statusMessage = "Starter-Look geladen: ${look.label}",
                errorMessage = null
            )
        }
        schedulePreviewRender(immediate = true)
    }

    fun loadImageUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            _state.update { it.copy(isRendering = true, statusMessage = "Lade Foto…", errorMessage = null) }
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "input", "photo.jpg")
                val cs = RecipeEditor(_state.value.recipeJson)
                    .getString("export", "output_color_space", default = "adobe_rgb")
                val metaJson = NativeBridge.nativeLoadImage(cached.absolutePath, previewMaxDim, cs)
                val root = JSONObject(metaJson)
                if (!root.optBoolean("ok", false)) {
                    error(root.optString("error", "Laden fehlgeschlagen"))
                }
                val data = root.getJSONObject("data")
                val w = data.getInt("width")
                val h = data.getInt("height")
                val orig = NativeBridge.decodeRgbaPacket(NativeBridge.nativeGetOriginalPreviewRgba())
                Triple(cached.name, w to h, orig?.bitmap)
            }.onSuccess { (name, dims, origBmp) ->
                val curCs = RecipeEditor(_state.value.recipeJson)
                    .getString("export", "output_color_space", default = "adobe_rgb")
                val neutral = RecipeEditor(NativeBridge.nativeDefaultRecipeJson()).apply {
                    setString(curCs, "export", "output_color_space")
                    randomizeDefectSeedsInPlace(this)
                }.toJson()
                undoStack.clear()
                redoStack.clear()
                _state.update {
                    it.copy(
                        imageName = name,
                        imageWidth = dims.first,
                        imageHeight = dims.second,
                        originalBitmap = origBmp,
                        recipeJson = neutral,
                        recipeRevision = it.recipeRevision + 1,
                        canUndo = false,
                        canRedo = false,
                        depthMapName = null,
                        focusPickMode = false,
                        statusMessage = "Original geladen: $name (${dims.first}×${dims.second} px)"
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isRendering = false,
                        errorMessage = "Bild konnte nicht geladen werden: ${err.message}"
                    )
                }
            }
        }
    }

    private fun schedulePreviewRender(immediate: Boolean = false) {
        if (_state.value.originalBitmap == null) return
        previewJob?.cancel()
        previewJob = viewModelScope.launch(Dispatchers.IO) {
            if (!immediate) delay(75)
            _state.update { it.copy(isRendering = true) }
            val rjson = _state.value.recipeJson
            val decoded = NativeBridge.decodeRgbaPacket(
                NativeBridge.nativeRenderPreviewRgba(rjson, previewMaxDim)
            )
            if (isActive && decoded != null) {
                _state.update {
                    it.copy(
                        previewBitmap = decoded.bitmap,
                        lastRenderMs = decoded.elapsedMs,
                        isRendering = false
                    )
                }
            } else {
                _state.update { it.copy(isRendering = false) }
            }
        }
    }

    fun exportFullResToGallery() {
        val s = _state.value
        if (s.originalBitmap == null || s.isExporting) return

        viewModelScope.launch(Dispatchers.IO) {
            _state.update {
                it.copy(
                    isExporting = true,
                    exportProgress = 0.02f,
                    statusMessage = "Exportiere 100% Originalauflösung (${s.imageWidth}×${s.imageHeight} px)…",
                    errorMessage = null
                )
            }

            val poller = launch(Dispatchers.IO) {
                while (isActive) {
                    val pm = NativeBridge.nativeGetExportProgress()
                    _state.update { it.copy(exportProgress = (pm / 1000f).coerceIn(0f, 1f)) }
                    delay(120)
                }
            }

            val result = runCatching {
                val ctx = getApplication<Application>()
                val ed = RecipeEditor(_state.value.recipeJson)
                val fmt = ed.getString("export", "format", default = "jpeg")
                val (ext, mime) = when (fmt) {
                    "png8", "png16" -> "png" to "image/png"
                    "tiff16" -> "tif" to "image/tiff"
                    else -> "jpg" to "image/jpeg"
                }
                val baseStem = (s.imageName ?: "analog_photo").substringBeforeLast('.')
                val outName = "${baseStem}_spektrafilm_${System.currentTimeMillis() / 1000}.$ext"
                val tmpOut = File(ctx.cacheDir, "export/$outName").apply { parentFile?.mkdirs() }

                val respJson = NativeBridge.nativeExportFullRes(
                    _state.value.recipeJson,
                    tmpOut.absolutePath,
                    1536
                )
                val root = JSONObject(respJson)
                if (!root.optBoolean("ok", false)) {
                    error(root.optString("error", "Export fehlgeschlagen"))
                }
                val data = root.getJSONObject("data")
                MediaExporter.saveToGalleryPictures(ctx, tmpOut, outName, mime)
                tmpOut.delete()
                "${data.getInt("width")}×${data.getInt("height")} px (${data.optString("color_space")}) in Pictures/SpektrafilmStudio gespeichert"
            }

            poller.cancel()
            result.onSuccess { msg ->
                _state.update {
                    it.copy(
                        isExporting = false,
                        exportProgress = 1f,
                        statusMessage = "✓ Exportiert: $msg"
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isExporting = false,
                        exportProgress = 0f,
                        errorMessage = "Export fehlgeschlagen: ${err.message}"
                    )
                }
            }
        }
    }

    fun cancelExport() {
        NativeBridge.nativeCancelExport()
        _state.update { it.copy(statusMessage = "Export-Abbruch angefordert…") }
    }

    fun importLutUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "luts_in", "lumix.cube")
                val resp = JSONObject(NativeBridge.nativeImportLut(cached.absolutePath))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "LUT-Import fehlgeschlagen"))
                val entry = resp.getJSONObject("data")
                val id = entry.getString("id")
                val name = entry.getString("display_name")
                val space = entry.optString("detected_space", "Srgb")
                refreshCatalogSync()
                Triple(id, name, space)
            }.onSuccess { (id, name, space) ->
                editRecipe { ed ->
                    ed.setString(id, "lut", "lut_id")
                    ed.setString(name, "lut", "lut_name")
                    ed.setString(space, "lut", "input_space")
                    if (ed.getString("mode", default = "spektrafilm") == "spektrafilm") {
                        ed.setString("spektrafilm_plus_lut", "mode")
                    }
                }
                _state.update { it.copy(statusMessage = "Lumix LUT importiert: $name") }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = "LUT-Import fehlgeschlagen: ${err.message}") }
            }
        }
    }

    fun saveCurrentPreset() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeSavePreset(_state.value.recipeJson))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Speichern fehlgeschlagen"))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = "Preset gespeichert") }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun loadPreset(id: String) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeLoadPreset(id))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Laden fehlgeschlagen"))
                resp.getJSONObject("data").toString()
            }.onSuccess { json ->
                val ed = RecipeEditor(json)
                randomizeDefectSeedsInPlace(ed)
                _state.update {
                    it.copy(
                        recipeJson = ed.toJson(),
                        recipeRevision = it.recipeRevision + 1,
                        statusMessage = "Preset geladen"
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun importPresetBundleUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "presets_in", "look.sfpreset.zip")
                val resp = JSONObject(NativeBridge.nativeImportPresetBundle(cached.absolutePath))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Bundle-Import fehlgeschlagen"))
                refreshCatalogSync()
                resp.getJSONObject("data").toString()
            }.onSuccess { json ->
                val ed = RecipeEditor(json)
                randomizeDefectSeedsInPlace(ed)
                _state.update {
                    it.copy(
                        recipeJson = ed.toJson(),
                        recipeRevision = it.recipeRevision + 1,
                        statusMessage = "Preset-Bundle importiert"
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun importSpektrafilmUpdateUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            _state.update { it.copy(isUpdatingSpektra = true, errorMessage = null) }
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "spektra_updates", "update.zip")
                val respStr = if (cached.name.endsWith(".json", ignoreCase = true)) {
                    NativeBridge.nativeImportSpektrafilmProfile(cached.absolutePath)
                } else {
                    NativeBridge.nativeImportSpektrafilmArchive(cached.absolutePath, cached.name)
                }
                val resp = JSONObject(respStr)
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Import fehlgeschlagen"))
                refreshCatalogSync()
                cached.name
            }.onSuccess { name ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        statusMessage = "✓ Spektrafilm-Daten aktualisiert aus $name"
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = "Spektrafilm-Update fehlgeschlagen: ${err.message}"
                    )
                }
            }
        }
    }

    fun checkGithubSpektrafilmRelease(repo: String) {
        viewModelScope.launch(Dispatchers.IO) {
            _state.update { it.copy(isUpdatingSpektra = true, errorMessage = null, statusMessage = "Prüfe GitHub ($repo)…") }
            runCatching {
                MediaExporter.checkLatestGithubRelease(repo)
            }.onSuccess { rel ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        remoteRelease = rel,
                        statusMessage = "Gefunden: ${rel.name} (${rel.tagName})"
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = "GitHub-Check fehlgeschlagen: ${err.message}"
                    )
                }
            }
        }
    }

    fun installRemoteGithubRelease() {
        val rel = _state.value.remoteRelease ?: return
        viewModelScope.launch(Dispatchers.IO) {
            _state.update {
                it.copy(
                    isUpdatingSpektra = true,
                    errorMessage = null,
                    statusMessage = "Lade ${rel.repo} (${rel.tagName})…"
                )
            }
            runCatching {
                val ctx = getApplication<Application>()
                val tmpZip = File(ctx.cacheDir, "spektra_updates/github_release.zip").apply { parentFile?.mkdirs() }
                MediaExporter.downloadUrlToFile(rel.zipballUrl, tmpZip)
                val resp = JSONObject(
                    NativeBridge.nativeImportSpektrafilmArchive(
                        tmpZip.absolutePath,
                        "${rel.repo} @ ${rel.tagName}"
                    )
                )
                tmpZip.delete()
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Installation fehlgeschlagen"))
                val data = resp.getJSONObject("data")
                refreshCatalogSync()
                "${data.optInt("profiles_imported")} Profile aus ${rel.tagName} installiert"
            }.onSuccess { msg ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        statusMessage = "✓ $msg"
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = "Download/Import fehlgeschlagen: ${err.message}"
                    )
                }
            }
        }
    }

    fun rollbackSpektrafilmOverlay() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeRollbackSpektrafilmOverlay())
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Rollback fehlgeschlagen"))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = "Vorheriger Spektrafilm-Stand wiederhergestellt") }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun resetSpektrafilmOverlay() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeResetSpektrafilmOverlay())
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", "Reset fehlgeschlagen"))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = "Auf gebündelte Standard-Profile zurückgesetzt") }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    private fun refreshCatalogSync() {
        val cat = CatalogParser.parseCatalog(NativeBridge.nativeGetCatalogJson()).getOrThrow()
        _state.update { it.copy(catalog = cat) }
    }
}
