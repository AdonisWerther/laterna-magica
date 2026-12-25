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
    Scanner("Scan"),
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
    val palette: DarkroomPalette = StudioPalettes.DarkroomWarm,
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
    val statusMessage: String = "Initialisiere Spektrafilm-Engine…",
    val errorMessage: String? = null
)

class StudioViewModel(application: Application) : AndroidViewModel(application) {
    private val _state = MutableStateFlow(StudioUiState())
    val state: StateFlow<StudioUiState> = _state.asStateFlow()

    private var previewJob: Job? = null
    private val previewMaxDim = 1280

    init {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val ctx = getApplication<Application>()
                val (dataDir, userDir) = AssetSync.ensureBundledDataExtracted(ctx)
                val initJson = NativeBridge.nativeInit(dataDir.absolutePath, userDir.absolutePath)
                val catalog = CatalogParser.parseCatalog(initJson).getOrThrow()
                val defaultRecipe = NativeBridge.nativeDefaultRecipeJson()
                catalog to defaultRecipe
            }.onSuccess { (catalog, defaultRecipe) ->
                _state.update {
                    it.copy(
                        initialized = true,
                        catalog = catalog,
                        recipeJson = defaultRecipe,
                        statusMessage = "Bereit (${catalog.films.size} Filme · ${catalog.prints.size} Papiere · 100% Originalauflösung)"
                    )
                }
            }.onFailure { err ->
                _state.update {
                    it.copy(errorMessage = "Engine-Start fehlgeschlagen: ${err.message}")
                }
            }
        }
    }

    fun selectTab(tab: AndroidStudioTab) {
        _state.update { it.copy(activeTab = tab) }
    }

    fun selectFilmCategory(cat: String) {
        _state.update { it.copy(filmCategoryFilter = cat) }
    }

    fun selectPalette(palette: DarkroomPalette) {
        _state.update { it.copy(palette = palette) }
    }

    fun clearError() {
        _state.update { it.copy(errorMessage = null) }
    }

    fun editRecipe(mutator: (RecipeEditor) -> Unit) {
        val current = _state.value.recipeJson
        if (current.length < 2) return
        val editor = RecipeEditor(current)
        mutator(editor)
        val updatedJson = editor.toJson()
        _state.update {
            it.copy(
                recipeJson = updatedJson,
                recipeRevision = it.recipeRevision + 1,
                errorMessage = null
            )
        }
        schedulePreviewRender()
    }

    fun selectFilmStock(filmId: String) {
        val info = _state.value.catalog.films.firstOrNull { it.id == filmId }
        editRecipe { ed ->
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
        val currentCs = RecipeEditor(_state.value.recipeJson).getString("export", "output_color_space", default = "adobe_rgb")
        val next = RecipeEditor(look.recipeJson).apply {
            setString(currentCs, "export", "output_color_space")
        }
        _state.update {
            it.copy(
                recipeJson = next.toJson(),
                recipeRevision = it.recipeRevision + 1,
                statusMessage = "Starter-Look geladen: ${look.label}",
                errorMessage = null
            )
        }
        schedulePreviewRender()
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
                _state.update {
                    it.copy(
                        imageName = name,
                        imageWidth = dims.first,
                        imageHeight = dims.second,
                        originalBitmap = origBmp,
                        statusMessage = "Geladen: $name (${dims.first}×${dims.second} px)"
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
                _state.update {
                    it.copy(
                        recipeJson = json,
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
                _state.update {
                    it.copy(
                        recipeJson = json,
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
