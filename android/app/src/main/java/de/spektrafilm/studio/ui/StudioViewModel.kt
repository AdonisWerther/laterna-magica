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
import de.spektrafilm.studio.data.ReferenceMatchParser
import de.spektrafilm.studio.data.ReferenceMatchReportDto
import de.spektrafilm.studio.data.ReferenceTransferControlsDto
import de.spektrafilm.studio.data.ScannerPresetDto
import de.spektrafilm.studio.data.StarterLookDto
import de.spektrafilm.studio.data.StudioCatalog
import de.spektrafilm.studio.ui.i18n.AppLanguage
import de.spektrafilm.studio.ui.i18n.StudioI18n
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
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

data class RgbHistogramData(
    val r: FloatArray,
    val g: FloatArray,
    val b: FloatArray
)

enum class AndroidStudioTab(val key: String) {
    Film("tab.film"),
    Match("tab.match"),
    Double("tab.double"),
    Optics("tab.optics"),
    Grain("tab.grain"),
    Darkroom("tab.darkroom"),
    Frame("tab.frame"),
    Scanner("tab.scanner"),
    Defects("tab.defects"),
    Lut("tab.lut"),
    Setup("tab.setup")
}

data class StudioUiState(
    val initialized: Boolean = false,
    val catalog: StudioCatalog = StudioCatalog(),
    val recipeJson: String = "{}",
    val recipeRevision: Long = 0L,
    val activeTab: AndroidStudioTab = AndroidStudioTab.Film,
    val filmCategoryFilter: String = "all",
    val showApproximateFilms: Boolean = true,
    val languagePref: AppLanguage = AppLanguage.AUTO,
    val resolvedLanguage: String = "en",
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
    val referenceMatchBusy: Boolean = false,
    val referenceCachedPath: String? = null,
    val referenceThumbBitmap: Bitmap? = null,
    val referenceMatchReport: ReferenceMatchReportDto? = null,
    val selectedMatchIndex: Int? = null,
    val matchAppliedSoftening: Boolean = false,
    val referenceControls: ReferenceTransferControlsDto = ReferenceTransferControlsDto(),
    val secondExposureName: String? = null,
    val secondExposureWidth: Int = 0,
    val secondExposureHeight: Int = 0,
    val secondExposureCachedPath: String? = null,
    val secondExposureThumbBitmap: Bitmap? = null,
    val showS9LutDialog: Boolean = false,
    val s9ExportSpace: String = "v_log",
    val s9ExportOutputSpace: String = "srgb",
    val s9ExportSize: Int = 33,
    val s9ExportFormat: String = "cube",
    val histogram: RgbHistogramData? = null,
    val statusMessage: String = "Initialisiere Laterna Magica…",
    val errorMessage: String? = null
)

class StudioViewModel(application: Application) : AndroidViewModel(application) {
    private val _state = MutableStateFlow(StudioUiState())
    val state: StateFlow<StudioUiState> = _state.asStateFlow()

    private var previewJob: Job? = null
    private var matchComposeJob: Job? = null
    private val previewMaxDim = 1280
    private val historyLock = Any()
    private val undoStack = ArrayDeque<String>()
    private val redoStack = ArrayDeque<String>()
    private var lastUndoPushMs = 0L

    private val uiPrefs = application.getSharedPreferences("laterna_magica_ui", android.content.Context.MODE_PRIVATE)

    init {
        StudioI18n.init(application)
        val savedLangPref = AppLanguage.fromCode(uiPrefs.getString("app_language", AppLanguage.AUTO.code))
        val resolvedLang = StudioI18n.resolve(savedLangPref)
        val savedPalette = StudioPalettes.byId(uiPrefs.getString("palette_id", StudioPalettes.LaternaTactile.id) ?: "")
        val savedTactile = uiPrefs.getBoolean("tactile_shadows", false)
        val savedCardShadow = uiPrefs.getBoolean("canvas_card_shadow", false)
        val savedGlassUi = uiPrefs.getBoolean("glass_ui", true)
        val savedGlassOpacity = uiPrefs.getFloat("glass_opacity", 0.78f).coerceIn(0.45f, 1.0f)
        _state.update {
            it.copy(
                languagePref = savedLangPref,
                resolvedLanguage = resolvedLang,
                palette = savedPalette,
                tactileShadows = savedTactile,
                canvasCardShadow = savedCardShadow,
                glassUi = savedGlassUi,
                glassOpacity = savedGlassOpacity,
                statusMessage = StudioI18n.tr(resolvedLang, "status.init_mobile")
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
                val lang = _state.value.resolvedLanguage
                _state.update {
                    it.copy(
                        initialized = true,
                        catalog = catalog,
                        recipeJson = defaultRecipe,
                        statusMessage = StudioI18n.trFmt(
                            lang,
                            "status.ready_mobile",
                            "films" to catalog.films.size.toString(),
                            "papers" to catalog.prints.size.toString()
                        )
                    )
                }
            }.onFailure { err ->
                val lang = _state.value.resolvedLanguage
                _state.update {
                    it.copy(
                        errorMessage = StudioI18n.trFmt(
                            lang,
                            "status.err_engine_start",
                            "error" to (err.message ?: "")
                        )
                    )
                }
            }
        }
    }

    private fun s(key: String): String = StudioI18n.tr(_state.value.resolvedLanguage, key)
    private fun sFmt(key: String, vararg args: Pair<String, String>): String =
        StudioI18n.trFmt(_state.value.resolvedLanguage, key, *args)

    fun selectLanguage(pref: AppLanguage) {
        uiPrefs.edit().putString("app_language", pref.code).apply()
        val resolved = StudioI18n.resolve(pref)
        _state.update {
            it.copy(
                languagePref = pref,
                resolvedLanguage = resolved,
                statusMessage = StudioI18n.trFmt(
                    resolved,
                    "status.ready_mobile",
                    "films" to it.catalog.films.size.toString(),
                    "papers" to it.catalog.prints.size.toString()
                )
            )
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
        if (ed.getBool("analog_defects", "textures", "auto_randomize_seed", default = true)) {
            ed.setLong(freshSeed(), "analog_defects", "textures", "seed")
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
        _state.update {
            it.copy(
                focusPickMode = false,
                statusMessage = sFmt("status.focus_set", "x" to "%.2f".format(nu), "y" to "%.2f".format(nv))
            )
        }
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

    fun applyTexturePreset(preset: RawPresetDto) {
        editRecipe { ed ->
            val keepAuto = ed.getBool("analog_defects", "textures", "auto_randomize_seed", default = true)
            val prevSeed = ed.getLong("analog_defects", "textures", "seed", default = 5151L)
            ed.setObject(preset.paramsJson, "analog_defects", "textures")
            ed.setBool(keepAuto, "analog_defects", "textures", "auto_randomize_seed")
            ed.setLong(if (keepAuto) freshSeed() else prevSeed, "analog_defects", "textures", "seed")
        }
    }

    fun randomizeTextureSeed() {
        editRecipe { ed ->
            ed.setLong(freshSeed(), "analog_defects", "textures", "seed")
        }
    }

    fun applyToningPreset(preset: RawPresetDto) {
        editRecipe { ed ->
            ed.setObject(preset.paramsJson, "darkroom_toning")
        }
    }

    fun rotate90(direction: String) {
        editRecipe { ed ->
            val cur = ed.getString("rotation", default = "deg0")
            val next = when (direction) {
                "cw" -> when (cur) {
                    "deg0" -> "deg90"
                    "deg90" -> "deg180"
                    "deg180" -> "deg270"
                    else -> "deg0"
                }
                "ccw" -> when (cur) {
                    "deg0" -> "deg270"
                    "deg270" -> "deg180"
                    "deg180" -> "deg90"
                    else -> "deg0"
                }
                "180" -> when (cur) {
                    "deg0" -> "deg180"
                    "deg90" -> "deg270"
                    "deg180" -> "deg0"
                    else -> "deg90"
                }
                else -> "deg0"
            }
            ed.setString(next, "rotation")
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
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.depth_failed")))
                cached.name
            }.onSuccess { name ->
                _state.update { it.copy(depthMapName = name, statusMessage = sFmt("status.depth_loaded", "name" to name)) }
                editRecipe { ed ->
                    ed.setBool(true, "vintage_bokeh", "active")
                    ed.setString("external_map", "vintage_bokeh", "depth_source")
                }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = sFmt("status.err_depth_load", "error" to (err.message ?: ""))) }
            }
        }
    }

    fun clearDepthMap() {
        viewModelScope.launch(Dispatchers.IO) {
            NativeBridge.nativeClearDepthMap()
            _state.update { it.copy(depthMapName = null, statusMessage = s("status.depth_cleared")) }
            editRecipe { ed ->
                ed.setString("radial_zone", "vintage_bokeh", "depth_source")
            }
        }
    }

    fun undo() {
        val (prev, canUndoNext, canRedoNext) = synchronized(historyLock) {
            val p = undoStack.removeLastOrNull() ?: return
            val cur = _state.value.recipeJson
            if (cur.length >= 2) {
                redoStack.addLast(cur)
                if (redoStack.size > 50) redoStack.removeFirst()
            }
            Triple(p, undoStack.isNotEmpty(), redoStack.isNotEmpty())
        }
        _state.update {
            it.copy(
                recipeJson = prev,
                recipeRevision = it.recipeRevision + 1,
                canUndo = canUndoNext,
                canRedo = canRedoNext,
                focusPickMode = false,
                statusMessage = s("status.undo")
            )
        }
        schedulePreviewRender(immediate = true)
    }

    fun redo() {
        val (next, canUndoNext, canRedoNext) = synchronized(historyLock) {
            val n = redoStack.removeLastOrNull() ?: return
            val cur = _state.value.recipeJson
            if (cur.length >= 2) {
                undoStack.addLast(cur)
                if (undoStack.size > 50) undoStack.removeFirst()
            }
            Triple(n, undoStack.isNotEmpty(), redoStack.isNotEmpty())
        }
        _state.update {
            it.copy(
                recipeJson = next,
                recipeRevision = it.recipeRevision + 1,
                canUndo = canUndoNext,
                canRedo = canRedoNext,
                focusPickMode = false,
                statusMessage = s("status.redo")
            )
        }
        schedulePreviewRender(immediate = true)
    }

    private fun pushUndoSnapshot(prevJson: String) {
        if (prevJson.length < 2) return
        synchronized(historyLock) {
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
    }

    private fun historyFlags(): Pair<Boolean, Boolean> = synchronized(historyLock) {
        undoStack.isNotEmpty() to redoStack.isNotEmpty()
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
        val (hasUndo, hasRedo) = historyFlags()
        _state.update {
            it.copy(
                recipeJson = updatedJson,
                recipeRevision = it.recipeRevision + 1,
                canUndo = hasUndo,
                canRedo = hasRedo,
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
        val hadAppliedSoftening = _state.value.matchAppliedSoftening
        _state.update { it.copy(selectedMatchIndex = null) }
        if (filmId.isEmpty() || filmId == "none") {
            editRecipe { ed ->
                val hadMatchGrade = ed.getBool("reference_grade", "active", default = false)
                ed.setBool(false, "film_active")
                ed.setBool(false, "reference_grade", "active")
                if (hadMatchGrade || hadAppliedSoftening) {
                    ed.setFloat(0f, "preconditioning", "softening_sigma")
                }
            }
            _state.update { it.copy(matchAppliedSoftening = false) }
            return
        }
        val info = _state.value.catalog.films.firstOrNull { it.id == filmId }
        editRecipe { ed ->
            ed.setBool(false, "reference_grade", "active")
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
        val lookName = StudioI18n.trCatalog(_state.value.resolvedLanguage, "catalog.starter.${look.id}.label", look.label)
        val (hasUndo, hasRedo) = historyFlags()
        _state.update {
            it.copy(
                recipeJson = next.toJson(),
                recipeRevision = it.recipeRevision + 1,
                canUndo = hasUndo,
                canRedo = hasRedo,
                selectedMatchIndex = null,
                matchAppliedSoftening = false,
                focusPickMode = false,
                statusMessage = sFmt("status.starter_loaded", "name" to lookName),
                errorMessage = null
            )
        }
        schedulePreviewRender(immediate = true)
    }

    fun loadImageUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            _state.update { it.copy(isRendering = true, statusMessage = s("status.loading_photo"), errorMessage = null) }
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
                synchronized(historyLock) {
                    undoStack.clear()
                    redoStack.clear()
                }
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
                        selectedMatchIndex = null,
                        matchAppliedSoftening = false,
                        depthMapName = null,
                        focusPickMode = false,
                        statusMessage = sFmt(
                            "status.original_loaded_mobile",
                            "name" to name,
                            "w" to dims.first.toString(),
                            "h" to dims.second.toString()
                        )
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isRendering = false,
                        errorMessage = sFmt("status.err_load_image", "error" to (err.message ?: ""))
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
                val hist = withContext(Dispatchers.Default) { computeHistogram(decoded.bitmap) }
                _state.update {
                    it.copy(
                        previewBitmap = decoded.bitmap,
                        histogram = hist,
                        lastRenderMs = decoded.elapsedMs,
                        isRendering = false
                    )
                }
            } else {
                _state.update { it.copy(isRendering = false) }
            }
        }
    }

    private fun computeHistogram(bitmap: Bitmap): RgbHistogramData {
        val bins = 64
        val rCounts = FloatArray(bins)
        val gCounts = FloatArray(bins)
        val bCounts = FloatArray(bins)
        val w = bitmap.width
        val h = bitmap.height
        if (w <= 0 || h <= 0) return RgbHistogramData(rCounts, gCounts, bCounts)
        val stepX = (w / 128).coerceAtLeast(1)
        val stepY = (h / 128).coerceAtLeast(1)
        var y = 0
        while (y < h) {
            var x = 0
            while (x < w) {
                val px = bitmap.getPixel(x, y)
                val rv = ((px ushr 16) and 0xFF) shr 2
                val gv = ((px ushr 8) and 0xFF) shr 2
                val bv = (px and 0xFF) shr 2
                rCounts[rv] += 1f
                gCounts[gv] += 1f
                bCounts[bv] += 1f
                x += stepX
            }
            y += stepY
        }
        var maxVal = 1f
        for (i in 0 until bins) {
            if (rCounts[i] > maxVal) maxVal = rCounts[i]
            if (gCounts[i] > maxVal) maxVal = gCounts[i]
            if (bCounts[i] > maxVal) maxVal = bCounts[i]
        }
        for (i in 0 until bins) {
            rCounts[i] /= maxVal
            gCounts[i] /= maxVal
            bCounts[i] /= maxVal
        }
        return RgbHistogramData(rCounts, gCounts, bCounts)
    }

    fun exportFullResToGallery() {
        val s = _state.value
        if (s.originalBitmap == null || s.isExporting) return

        viewModelScope.launch(Dispatchers.IO) {
            _state.update {
                it.copy(
                    isExporting = true,
                    exportProgress = 0.02f,
                    statusMessage = sFmt(
                        "status.exporting_mobile",
                        "w" to s.imageWidth.toString(),
                        "h" to s.imageHeight.toString()
                    ),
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
                    "tiff8", "tiff16" -> "tif" to "image/tiff"
                    "webp", "webp_lossless" -> "webp" to "image/webp"
                    "exr" -> "exr" to "application/octet-stream"
                    "bmp" -> "bmp" to "image/bmp"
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
                    error(root.optString("error", s("error.export_failed")))
                }
                val data = root.getJSONObject("data")
                MediaExporter.saveToGalleryPictures(ctx, tmpOut, outName, mime, _state.value.resolvedLanguage)
                tmpOut.delete()
                sFmt(
                    "status.exported_mobile_ok",
                    "w" to data.getInt("width").toString(),
                    "h" to data.getInt("height").toString(),
                    "cs" to data.optString("color_space")
                )
            }

            poller.cancel()
            result.onSuccess { msg ->
                _state.update {
                    it.copy(
                        isExporting = false,
                        exportProgress = 1f,
                        statusMessage = msg
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isExporting = false,
                        exportProgress = 0f,
                        errorMessage = sFmt("status.err_export", "error" to (err.message ?: ""))
                    )
                }
            }
        }
    }

    fun cancelExport() {
        NativeBridge.nativeCancelExport()
        _state.update { it.copy(statusMessage = s("status.cancel_requested")) }
    }

    fun importLutUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val cached = MediaExporter.copyUriToCache(ctx, uri, "luts_in", "lumix.cube")
                val resp = JSONObject(NativeBridge.nativeImportLut(cached.absolutePath))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.lut_import_failed")))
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
                _state.update { it.copy(statusMessage = sFmt("status.lut_imported", "name" to name)) }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = sFmt("status.err_lut_import", "error" to (err.message ?: ""))) }
            }
        }
    }

    fun saveCurrentPreset() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeSavePreset(_state.value.recipeJson))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.save_failed")))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = s("status.preset_saved_short")) }
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun loadPreset(id: String) {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeLoadPreset(id))
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.load_failed")))
                resp.getJSONObject("data").toString()
            }.onSuccess { json ->
                val ed = RecipeEditor(json)
                randomizeDefectSeedsInPlace(ed)
                _state.update {
                    it.copy(
                        recipeJson = ed.toJson(),
                        recipeRevision = it.recipeRevision + 1,
                        statusMessage = s("status.preset_loaded_short")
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
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.import_failed")))
                refreshCatalogSync()
                resp.getJSONObject("data").toString()
            }.onSuccess { json ->
                val ed = RecipeEditor(json)
                randomizeDefectSeedsInPlace(ed)
                _state.update {
                    it.copy(
                        recipeJson = ed.toJson(),
                        recipeRevision = it.recipeRevision + 1,
                        statusMessage = s("status.bundle_imported")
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
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.import_failed")))
                refreshCatalogSync()
                cached.name
            }.onSuccess { name ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        statusMessage = sFmt("status.overlay_updated", "name" to name)
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = err.message
                    )
                }
            }
        }
    }

    fun checkGithubSpektrafilmRelease(repo: String) {
        viewModelScope.launch(Dispatchers.IO) {
            _state.update { it.copy(isUpdatingSpektra = true, errorMessage = null, statusMessage = sFmt("status.gh_checking", "repo" to repo)) }
            runCatching {
                MediaExporter.checkLatestGithubRelease(repo)
            }.onSuccess { rel ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        remoteRelease = rel,
                        statusMessage = sFmt("status.gh_found", "name" to rel.name, "tag" to rel.tagName)
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = err.message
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
                    statusMessage = sFmt("status.gh_downloading", "repo" to rel.repo, "tag" to rel.tagName)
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
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.install_failed")))
                val data = resp.getJSONObject("data")
                refreshCatalogSync()
                data.optInt("profiles_imported").toString()
            }.onSuccess { count ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        statusMessage = sFmt("status.gh_installed_mobile", "count" to count, "tag" to rel.tagName)
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        isUpdatingSpektra = false,
                        errorMessage = err.message
                    )
                }
            }
        }
    }

    fun rollbackSpektrafilmOverlay() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val resp = JSONObject(NativeBridge.nativeRollbackSpektrafilmOverlay())
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.rollback_failed")))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = s("status.overlay_rollback")) }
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
                if (!resp.optBoolean("ok", false)) error(resp.optString("error", s("error.reset_failed")))
                refreshCatalogSync()
            }.onSuccess {
                _state.update { it.copy(statusMessage = s("status.overlay_reset")) }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                _state.update { it.copy(errorMessage = err.message) }
            }
        }
    }

    fun openS9LutDialog() {
        _state.update { it.copy(showS9LutDialog = true) }
    }

    fun dismissS9LutDialog() {
        _state.update { it.copy(showS9LutDialog = false) }
    }

    fun setS9ExportSpace(space: String) {
        _state.update { it.copy(s9ExportSpace = space) }
    }

    fun setS9ExportOutputSpace(outputSpace: String) {
        _state.update { it.copy(s9ExportOutputSpace = outputSpace) }
    }

    fun setS9ExportFormat(format: String) {
        _state.update { it.copy(s9ExportFormat = format) }
    }

    fun setS9ExportSize(size: Int) {
        _state.update { it.copy(s9ExportSize = size.coerceIn(17, 65)) }
    }

    fun suggestedS9LutFilename(): String {
        val st = _state.value
        val filmRaw = runCatching {
            RecipeEditor(st.recipeJson).getString("film_profile", default = "look")
        }.getOrDefault("look")
        val safeFilm = filmRaw.replace(Regex("[^A-Za-z0-9_-]"), "_").trim('_').ifBlank { "look" }.take(24)
        val ext = when (st.s9ExportFormat.lowercase()) {
            "vlt" -> "vlt"
            "3dl", "dl3" -> "3dl"
            "csp" -> "csp"
            "look" -> "look"
            "clf" -> "clf"
            else -> "cube"
        }
        return "laterna_${safeFilm}_${st.s9ExportSpace}_${st.s9ExportSize}.$ext"
    }

    fun exportLumixS9LutToUri(destUri: Uri) {
        val st = _state.value
        val size = st.s9ExportSize.coerceIn(17, 65)
        val space = st.s9ExportSpace
        val outSpace = st.s9ExportOutputSpace
        val fmt = st.s9ExportFormat
        val ext = if (fmt == "dl3") "3dl" else fmt
        val recipeJson = st.recipeJson
        _state.update {
            it.copy(
                showS9LutDialog = false,
                errorMessage = null,
                statusMessage = sFmt("status.s9_baking", "size" to size.toString())
            )
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val tmpDir = File(ctx.cacheDir, "lut_out").apply { mkdirs() }
                val tmpLut = File(tmpDir, "export_${System.currentTimeMillis()}.$ext")
                try {
                    val resp = JSONObject(
                        NativeBridge.nativeExportUniversalLut(
                            recipeJson,
                            space,
                            outSpace,
                            size,
                            fmt,
                            tmpLut.absolutePath
                        )
                    )
                    if (!resp.optBoolean("ok", false)) {
                        error(resp.optString("error", s("error.export_failed")))
                    }
                    MediaExporter.copyFileToUri(ctx, tmpLut, destUri, _state.value.resolvedLanguage)
                } finally {
                    tmpLut.delete()
                }
            }.onSuccess {
                _state.update {
                    it.copy(statusMessage = sFmt("status.s9_mobile_ok", "size" to size.toString()))
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(errorMessage = sFmt("status.err_export", "error" to (err.message ?: "")))
                }
            }
        }
    }

    fun analyzeReferenceUri(uri: Uri) {
        viewModelScope.launch(Dispatchers.IO) {
            val ctx = getApplication<Application>()
            val displayName = MediaExporter.queryDisplayName(ctx, uri, "reference.jpg")
            val prevPath = _state.value.referenceCachedPath
            _state.update {
                it.copy(
                    referenceMatchBusy = true,
                    errorMessage = null,
                    statusMessage = sFmt("status.match_analyzing", "name" to displayName)
                )
            }
            var stagedFile: File? = null
            runCatching {
                val safeStageName = "ref_${System.currentTimeMillis()}_${displayName.replace(Regex("[^A-Za-z0-9._-]"), "_")}"
                val dir = File(ctx.cacheDir, "reference_match").apply { mkdirs() }
                val cached = File(dir, safeStageName)
                ctx.contentResolver.openInputStream(uri)?.use { input ->
                    cached.outputStream().use { output -> input.copyTo(output) }
                } ?: error(s("status.err_file_read"))
                stagedFile = cached
                val thumb = MediaExporter.decodeSampledThumbnail(cached, maxDim = 320)
                val useTarget = _state.value.imageWidth > 0
                val rawResp = NativeBridge.nativeAnalyzeReference(cached.absolutePath, useTarget)
                val report = ReferenceMatchParser.parseReport(rawResp).getOrThrow()
                Triple(cached.absolutePath, thumb, report)
            }.onSuccess { (cachedPath, thumb, report) ->
                if (prevPath != null && prevPath != cachedPath) {
                    runCatching { File(prevPath).delete() }
                }
                _state.update {
                    it.copy(
                        referenceMatchBusy = false,
                        referenceCachedPath = cachedPath,
                        referenceThumbBitmap = thumb,
                        referenceMatchReport = report,
                        selectedMatchIndex = null
                    )
                }
                if (report.candidates.isNotEmpty()) {
                    applyMatchCandidate(0)
                    val top = report.candidates[0]
                    _state.update {
                        it.copy(
                            statusMessage = sFmt(
                                "status.match_done",
                                "film" to top.filmName,
                                "score" to top.scorePct.toInt().toString(),
                                "ms" to report.elapsedMs.toString()
                            )
                        )
                    }
                }
            }.onFailure { err ->
                // Clean up failed staging file while preserving any previous working reference!
                stagedFile?.let { runCatching { it.delete() } }
                _state.update {
                    it.copy(
                        referenceMatchBusy = false,
                        errorMessage = sFmt("status.match_err", "error" to (err.message ?: ""))
                    )
                }
            }
        }
    }

    fun rerunReferenceMatch() {
        val cachedPath = _state.value.referenceCachedPath ?: return
        val file = File(cachedPath)
        if (!file.isFile) {
            _state.update { it.copy(referenceCachedPath = null) }
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            _state.update {
                it.copy(
                    referenceMatchBusy = true,
                    errorMessage = null,
                    statusMessage = sFmt("status.match_analyzing", "name" to file.name)
                )
            }
            runCatching {
                val useTarget = _state.value.imageWidth > 0
                val rawResp = NativeBridge.nativeAnalyzeReference(file.absolutePath, useTarget)
                ReferenceMatchParser.parseReport(rawResp).getOrThrow()
            }.onSuccess { report ->
                _state.update {
                    it.copy(
                        referenceMatchBusy = false,
                        referenceMatchReport = report
                    )
                }
                if (report.candidates.isNotEmpty()) {
                    val idx = (_state.value.selectedMatchIndex ?: 0).coerceIn(0, report.candidates.lastIndex)
                    applyMatchCandidate(idx)
                    val c = report.candidates[idx]
                    _state.update {
                        it.copy(
                            statusMessage = sFmt(
                                "status.match_done",
                                "film" to c.filmName,
                                "score" to c.scorePct.toInt().toString(),
                                "ms" to report.elapsedMs.toString()
                            )
                        )
                    }
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        referenceMatchBusy = false,
                        errorMessage = sFmt("status.match_err", "error" to (err.message ?: ""))
                    )
                }
            }
        }
    }

    fun applyMatchCandidate(index: Int) {
        val st = _state.value
        val cand = st.referenceMatchReport?.candidates?.getOrNull(index) ?: return
        val controlsJson = st.referenceControls.toJson()
        val currentJson = st.recipeJson
        matchComposeJob?.cancel()
        matchComposeJob = viewModelScope.launch {
            runCatching {
                withContext(Dispatchers.Default) {
                    val resp = JSONObject(
                        NativeBridge.nativeComposeMatchedRecipe(
                            cand.rawCandidateJson,
                            controlsJson,
                            currentJson
                        )
                    )
                    if (!resp.optBoolean("ok", false)) {
                        error(resp.optString("error", "Compose failed"))
                    }
                    resp.getJSONObject("data").getString("recipe_json")
                }
            }.onSuccess { nextJson ->
                if (!isActive) return@onSuccess
                val appliedSoft = RecipeEditor(nextJson)
                    .getFloat("preconditioning", "softening_sigma", default = 0f) > 1e-4f
                pushUndoSnapshot(currentJson)
                val (hasUndo, hasRedo) = historyFlags()
                _state.update {
                    it.copy(
                        recipeJson = nextJson,
                        recipeRevision = it.recipeRevision + 1,
                        selectedMatchIndex = index,
                        matchAppliedSoftening = appliedSoft,
                        canUndo = hasUndo,
                        canRedo = hasRedo
                    )
                }
                schedulePreviewRender(immediate = true)
            }.onFailure { err ->
                if (isActive) {
                    _state.update { it.copy(errorMessage = err.message) }
                }
            }
        }
    }

    fun updateReferenceControls(nextControls: ReferenceTransferControlsDto) {
        val st = _state.value
        _state.update { it.copy(referenceControls = nextControls) }
        val idx = st.selectedMatchIndex
        if (idx != null && st.referenceMatchReport?.candidates?.getOrNull(idx) != null) {
            applyMatchCandidate(idx)
        } else if (RecipeEditor(st.recipeJson).getBool("reference_grade", "active", default = false)) {
            editRecipe { ed ->
                val f = nextControls.colorFidelity.coerceIn(0f, 1f)
                ed.setFloat(f, "reference_grade", "strength")
                ed.setBool(f > 0.0001f, "reference_grade", "active")
            }
        }
    }

    fun clearReferenceGrade() {
        _state.update {
            it.copy(
                referenceControls = it.referenceControls.copy(colorFidelity = 0f),
                statusMessage = s("status.match_grade_off")
            )
        }
        editRecipe { ed -> ed.setBool(false, "reference_grade", "active") }
    }

    fun clearReferenceMatch() {
        val oldPath = _state.value.referenceCachedPath
        if (oldPath != null) {
            runCatching { File(oldPath).delete() }
        }
        _state.update {
            it.copy(
                referenceCachedPath = null,
                referenceThumbBitmap = null,
                referenceMatchReport = null,
                selectedMatchIndex = null,
                referenceMatchBusy = false
            )
        }
        editRecipe { ed -> ed.setBool(false, "reference_grade", "active") }
    }

    fun loadSecondExposureUri(uri: Uri) {
        val ctx = getApplication<Application>()
        val prevPath = _state.value.secondExposureCachedPath
        viewModelScope.launch(Dispatchers.IO) {
            val displayName = MediaExporter.queryDisplayName(ctx, uri, "exposure2.jpg")
            var stagedFile: File? = null
            runCatching {
                val safeName = "de_${System.currentTimeMillis()}_${displayName.replace(Regex("[^A-Za-z0-9._-]"), "_")}"
                val dir = File(ctx.cacheDir, "double_exposure").apply { mkdirs() }
                val cached = File(dir, safeName)
                ctx.contentResolver.openInputStream(uri)?.use { input ->
                    cached.outputStream().use { output -> input.copyTo(output) }
                } ?: error(s("status.err_file_read"))
                stagedFile = cached
                val thumb = MediaExporter.decodeSampledThumbnail(cached, maxDim = 320)
                val fallbackCs = RecipeEditor(_state.value.recipeJson)
                    .getString("export", "output_color_space", default = "adobe_rgb")
                val rawResp = JSONObject(
                    NativeBridge.nativeLoadSecondExposure(cached.absolutePath, previewMaxDim, fallbackCs)
                )
                if (!rawResp.optBoolean("ok", false)) {
                    error(rawResp.optString("error", s("status.err_file_read")))
                }
                val d = rawResp.getJSONObject("data")
                Triple(cached.absolutePath, thumb, d.optInt("width") to d.optInt("height"))
            }.onSuccess { (cachedPath, thumb, dims) ->
                if (prevPath != null && prevPath != cachedPath) {
                    runCatching { File(prevPath).delete() }
                }
                _state.update {
                    it.copy(
                        secondExposureName = displayName,
                        secondExposureWidth = dims.first,
                        secondExposureHeight = dims.second,
                        secondExposureCachedPath = cachedPath,
                        secondExposureThumbBitmap = thumb,
                        statusMessage = sFmt("double.status_loaded", "name" to displayName),
                        errorMessage = null
                    )
                }
                editRecipe { ed -> ed.setBool(true, "double_exposure", "active") }
            }.onFailure { err ->
                stagedFile?.let { runCatching { it.delete() } }
                _state.update {
                    it.copy(errorMessage = err.message ?: s("status.err_file_read"))
                }
            }
        }
    }

    fun clearSecondExposure() {
        val oldPath = _state.value.secondExposureCachedPath
        if (oldPath != null) {
            runCatching { File(oldPath).delete() }
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { NativeBridge.nativeClearSecondExposure() }
        }
        _state.update {
            it.copy(
                secondExposureName = null,
                secondExposureWidth = 0,
                secondExposureHeight = 0,
                secondExposureCachedPath = null,
                secondExposureThumbBitmap = null
            )
        }
        editRecipe { ed -> ed.setBool(false, "double_exposure", "active") }
    }

    private fun refreshCatalogSync() {
        val cat = CatalogParser.parseCatalog(NativeBridge.nativeGetCatalogJson()).getOrThrow()
        _state.update { it.copy(catalog = cat) }
    }
}
