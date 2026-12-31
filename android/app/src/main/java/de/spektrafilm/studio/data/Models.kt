package de.spektrafilm.studio.data

import de.spektrafilm.studio.ui.i18n.StudioI18n
import org.json.JSONArray
import org.json.JSONObject

data class ProfileSummaryDto(
    val id: String,
    val displayName: String,
    val filmType: String,
    val channelModel: String,
    val usage: String,
    val support: String,
    val stage: String,
    val targetPrint: String?,
    val developmentTimes: List<Double>,
    val isPositive: Boolean,
    val isBw: Boolean,
    val isPaperOrPrint: Boolean,
    val isUserOverride: Boolean,
    val isApproximate: Boolean = false,
    val antihalation: String = "weak"
) {
    val badgeKey: String
        get() = when {
            isPaperOrPrint -> if (support.equals("paper", true)) "paper" else "cine_print"
            isBw && isPositive -> "bw_slide"
            isBw -> "bw"
            isPositive -> "slide"
            usage.equals("cinema", true) || usage.equals("cine", true) || id.contains("vision3") || id.contains("verita") || id.contains("eterna") || id.contains("exr_") || id.contains("f64d") || id.contains("reala_500d") -> "cinema"
            else -> "negative"
        }

    val categoryKey: String
        get() = when {
            isPaperOrPrint -> "paper_print"
            isBw -> "bw"
            isPositive -> "slide"
            usage.equals("cinema", true) || usage.equals("cine", true) || id.contains("vision3") || id.contains("verita") || id.contains("eterna") || id.contains("exr_") || id.contains("f64d") || id.contains("reala_500d") -> "cinema"
            else -> "color_negative"
        }

    val badge: String
        get() = when {
            isPaperOrPrint -> if (support.equals("paper", true)) "PAPIER" else "KINO-PRINT"
            isBw && isPositive -> "S/W DIA"
            isBw -> "S/W"
            isPositive -> "DIA"
            usage.equals("cinema", true) || usage.equals("cine", true) || id.contains("vision3") || id.contains("verita") || id.contains("eterna") || id.contains("exr_") || id.contains("f64d") || id.contains("reala_500d") -> "KINO"
            else -> "NEGATIV"
        }

    val category: String
        get() = when {
            isPaperOrPrint -> "Papier"
            isBw -> "S/W"
            isPositive -> "Dia"
            usage.equals("cinema", true) || usage.equals("cine", true) || id.contains("vision3") || id.contains("verita") || id.contains("eterna") || id.contains("exr_") || id.contains("f64d") || id.contains("reala_500d") -> "Kino"
            else -> "Farbnegativ"
        }
}

data class FilmFormatDto(
    val id: String,
    val label: String,
    val shortLabel: String,
    val widthMm: Float,
    val recommendedLensBlurUm: Float = 0f,
    val aspectHint: String,
    val description: String
)

data class ScannerPresetDto(
    val id: String,
    val label: String,
    val description: String,
    val rawJson: JSONObject
)

data class RawPresetDto(
    val id: String,
    val label: String,
    val description: String,
    val paramsJson: JSONObject
)

data class StarterLookDto(
    val id: String,
    val label: String,
    val subtitle: String,
    val recipeJson: String
)

data class PresetSummaryDto(
    val id: String,
    val name: String
)

data class LutEntryDto(
    val id: String,
    val displayName: String,
    val size: Int,
    val detectedSpace: String
)

data class DoubleExposurePresetDto(
    val id: String,
    val label: String,
    val description: String,
    val rawJson: JSONObject
)

data class StudioCatalog(
    val hasGpu: Boolean = false,
    val films: List<ProfileSummaryDto> = emptyList(),
    val prints: List<ProfileSummaryDto> = emptyList(),
    val formats: List<FilmFormatDto> = emptyList(),
    val scannerPresets: List<ScannerPresetDto> = emptyList(),
    val halationPresets: List<ScannerPresetDto> = emptyList(),
    val bokehPresets: List<RawPresetDto> = emptyList(),
    val caPresets: List<RawPresetDto> = emptyList(),
    val lightLeakPresets: List<RawPresetDto> = emptyList(),
    val scratchPresets: List<RawPresetDto> = emptyList(),
    val texturePresets: List<RawPresetDto> = emptyList(),
    val toningPresets: List<RawPresetDto> = emptyList(),
    val framePresets: List<RawPresetDto> = emptyList(),
    val doubleExposurePresets: List<DoubleExposurePresetDto> = emptyList(),
    val starterLooks: List<StarterLookDto> = emptyList(),
    val presets: List<PresetSummaryDto> = emptyList(),
    val luts: List<LutEntryDto> = emptyList(),
    val overlaySourceLabel: String? = null
)

object CatalogParser {
    fun parseCatalog(envelopeJson: String): Result<StudioCatalog> = runCatching {
        val root = JSONObject(envelopeJson)
        if (!root.optBoolean("ok", false)) {
            error(root.optString("error", StudioI18n.tr(StudioI18n.detectOsLanguage(), "error.unknown_engine")))
        }
        val d = root.getJSONObject("data")
        val films = parseProfiles(d.optJSONArray("films"))
        val prints = parseProfiles(d.optJSONArray("prints"))
        val formats = parseFormats(d.optJSONArray("formats"))
        val scanners = parseScannerPresets(d.optJSONArray("scanner_presets"))
        val halations = parseScannerPresets(d.optJSONArray("halation_presets"))
        val bokehs = parseRawPresets(d.optJSONArray("bokeh_presets"))
        val cas = parseRawPresets(d.optJSONArray("ca_presets"))
        val leaks = parseRawPresets(d.optJSONArray("light_leak_presets"))
        val scratches = parseRawPresets(d.optJSONArray("scratch_presets"))
        val textures = parseRawPresets(d.optJSONArray("texture_presets"))
        val tonings = parseRawPresets(d.optJSONArray("toning_presets"))
        val frames = parseRawPresets(d.optJSONArray("frame_presets"))
        val doublePresets = parseDoubleExposurePresets(d.optJSONArray("double_exposure_presets"))
        val starters = parseStarterLooks(d.optJSONArray("starter_looks"))
        val presets = parsePresets(d.optJSONArray("presets"))
        val luts = parseLuts(d.optJSONArray("luts"))
        val overlayLabel = d.optJSONObject("overlay_manifest")?.optString("source_label")
            ?.takeIf { it.isNotBlank() }

        StudioCatalog(
            hasGpu = d.optBoolean("has_gpu", false),
            films = films,
            prints = prints,
            formats = formats,
            scannerPresets = scanners,
            halationPresets = halations,
            bokehPresets = bokehs,
            caPresets = cas,
            lightLeakPresets = leaks,
            scratchPresets = scratches,
            texturePresets = textures,
            toningPresets = tonings,
            framePresets = frames,
            doubleExposurePresets = doublePresets,
            starterLooks = starters,
            presets = presets,
            luts = luts,
            overlaySourceLabel = overlayLabel
        )
    }

    private fun parseProfiles(arr: JSONArray?): List<ProfileSummaryDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            val dts = o.optJSONArray("development_times")
            val devList = if (dts != null) List(dts.length()) { j -> dts.optDouble(j) } else emptyList()
            ProfileSummaryDto(
                id = o.getString("id"),
                displayName = o.getString("display_name"),
                filmType = o.optString("film_type", "negative"),
                channelModel = o.optString("channel_model", "color"),
                usage = o.optString("usage", "still"),
                support = o.optString("support", "film"),
                stage = o.optString("stage", "filming"),
                targetPrint = o.optString("target_print").takeIf { it.isNotBlank() && it != "null" },
                developmentTimes = devList,
                isPositive = o.optBoolean("is_positive", false),
                isBw = o.optBoolean("is_bw", false),
                isPaperOrPrint = o.optBoolean("is_paper_or_print", false),
                isUserOverride = o.optBoolean("is_user_override", false),
                isApproximate = o.optBoolean("is_approximate", false),
                antihalation = o.optString("antihalation", "weak")
            )
        }
    }

    private fun parseFormats(arr: JSONArray?): List<FilmFormatDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            FilmFormatDto(
                id = o.getString("id"),
                label = o.getString("label"),
                shortLabel = o.getString("short_label"),
                widthMm = o.getDouble("width_mm").toFloat(),
                recommendedLensBlurUm = o.optDouble("recommended_lens_blur_um", 0.0).toFloat(),
                aspectHint = o.optString("aspect_hint", ""),
                description = o.optString("description", "")
            )
        }
    }

    private fun parseScannerPresets(arr: JSONArray?): List<ScannerPresetDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            ScannerPresetDto(
                id = o.getString("id"),
                label = o.getString("label"),
                description = o.optString("description", ""),
                rawJson = o
            )
        }
    }

    private fun parseRawPresets(arr: JSONArray?): List<RawPresetDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            RawPresetDto(
                id = o.getString("id"),
                label = o.getString("label"),
                description = o.optString("description", ""),
                paramsJson = o.optJSONObject("params") ?: JSONObject()
            )
        }
    }

    private fun parseDoubleExposurePresets(arr: JSONArray?): List<DoubleExposurePresetDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            DoubleExposurePresetDto(
                id = o.getString("id"),
                label = o.optString("label", o.getString("id")),
                description = o.optString("description", ""),
                rawJson = o
            )
        }
    }

    private fun parseStarterLooks(arr: JSONArray?): List<StarterLookDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            StarterLookDto(
                id = o.getString("id"),
                label = o.getString("label"),
                subtitle = o.optString("subtitle", ""),
                recipeJson = o.getJSONObject("recipe").toString()
            )
        }
    }

    private fun parsePresets(arr: JSONArray?): List<PresetSummaryDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            PresetSummaryDto(id = o.getString("id"), name = o.getString("name"))
        }
    }

    private fun parseLuts(arr: JSONArray?): List<LutEntryDto> {
        if (arr == null) return emptyList()
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            LutEntryDto(
                id = o.getString("id"),
                displayName = o.getString("display_name"),
                size = o.optInt("size", 33),
                detectedSpace = o.optString("detected_space", "Srgb")
            )
        }
    }
}

/**
 * Lossless JSON recipe wrapper: preserves EVERY field in `StudioRecipe` even as new Spektrafilm
 * engine parameters are added in future releases.
 */
class RecipeEditor(jsonString: String) {
    val root: JSONObject = JSONObject(jsonString)

    fun copy(): RecipeEditor = RecipeEditor(root.toString())

    fun toJson(): String = root.toString()

    fun obj(vararg path: String): JSONObject {
        var cur = root
        for (key in path) {
            var next = cur.optJSONObject(key)
            if (next == null) {
                next = JSONObject()
                cur.put(key, next)
            }
            cur = next
        }
        return cur
    }

    fun getString(vararg path: String, default: String = ""): String {
        val parent = obj(*path.dropLast(1).toTypedArray())
        val v = parent.optString(path.last(), default)
        return if (v == "null") default else v
    }

    fun setString(value: String?, vararg path: String) {
        val parent = obj(*path.dropLast(1).toTypedArray())
        if (value == null) parent.put(path.last(), JSONObject.NULL) else parent.put(path.last(), value)
    }

    fun getBool(vararg path: String, default: Boolean = false): Boolean =
        obj(*path.dropLast(1).toTypedArray()).optBoolean(path.last(), default)

    fun setBool(value: Boolean, vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), value)
    }

    fun getFloat(vararg path: String, default: Float = 0f): Float =
        obj(*path.dropLast(1).toTypedArray()).optDouble(path.last(), default.toDouble()).toFloat()

    fun setFloat(value: Float, vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), value.toDouble())
    }

    fun getInt(vararg path: String, default: Int = 0): Int =
        obj(*path.dropLast(1).toTypedArray()).optInt(path.last(), default)

    fun setInt(value: Int, vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), value)
    }

    fun getLong(vararg path: String, default: Long = 0L): Long =
        obj(*path.dropLast(1).toTypedArray()).optLong(path.last(), default)

    fun setLong(value: Long, vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), value)
    }

    fun setNull(vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), JSONObject.NULL)
    }

    fun setObject(value: JSONObject, vararg path: String) {
        obj(*path.dropLast(1).toTypedArray()).put(path.last(), JSONObject(value.toString()))
    }

    fun getArrayInt(index: Int, vararg path: String, default: Int = 246): Int {
        val arr = obj(*path.dropLast(1).toTypedArray()).optJSONArray(path.last()) ?: return default
        return arr.optInt(index, default)
    }

    fun setArrayInt(index: Int, value: Int, vararg path: String) {
        val parent = obj(*path.dropLast(1).toTypedArray())
        val key = path.last()
        val arr = parent.optJSONArray(key) ?: JSONArray()
        while (arr.length() <= index) arr.put(0)
        arr.put(index, value)
        parent.put(key, arr)
    }

    fun getArrayFloat(index: Int, vararg path: String, default: Float = 0f): Float {
        val arr = obj(*path.dropLast(1).toTypedArray()).optJSONArray(path.last()) ?: return default
        return arr.optDouble(index, default.toDouble()).toFloat()
    }

    fun setArrayFloat(index: Int, value: Float, vararg path: String) {
        val parent = obj(*path.dropLast(1).toTypedArray())
        val key = path.last()
        val arr = parent.optJSONArray(key) ?: JSONArray().also { parent.put(key, it) }
        while (arr.length() <= index) arr.put(0.0)
        arr.put(index, value.toDouble())
    }
}

data class ReferenceSignatureDto(
    val referenceName: String,
    val sourceWidth: Int,
    val sourceHeight: Int,
    val isMonochrome: Boolean,
    val blackLift: Float,
    val sharpnessScore: Float,
    val grainRmsLuma: Float,
    val halationDetected: Boolean
)

data class ReferenceMatchCandidateDto(
    val rank: Int,
    val filmId: String,
    val filmName: String,
    val printProfile: String?,
    val printName: String?,
    val scanFilm: Boolean,
    val scorePct: Float,
    val isBw: Boolean,
    val isPositive: Boolean,
    val rawCandidateJson: String
)

data class ReferenceMatchReportDto(
    val signature: ReferenceSignatureDto,
    val candidates: List<ReferenceMatchCandidateDto>,
    val elapsedMs: Long
)

data class ReferenceTransferControlsDto(
    val colorFidelity: Float = 0.45f,
    val applySoftness: Boolean = true,
    val softnessAmount: Float = 1.0f,
    val applyGrainHalation: Boolean = true,
    val grainHalationAmount: Float = 1.0f
) {
    fun toJson(): String = JSONObject().apply {
        put("color_fidelity", colorFidelity.toDouble())
        put("apply_softness", applySoftness)
        put("softness_amount", softnessAmount.toDouble())
        put("apply_grain_halation", applyGrainHalation)
        put("grain_halation_amount", grainHalationAmount.toDouble())
    }.toString()
}

object ReferenceMatchParser {
    fun parseReport(envelopeJson: String): Result<ReferenceMatchReportDto> = runCatching {
        val root = JSONObject(envelopeJson)
        if (!root.optBoolean("ok", false)) {
            error(root.optString("error", "Unknown reference match error"))
        }
        val d = root.getJSONObject("data")
        val sig = d.getJSONObject("signature")
        val color = sig.getJSONObject("color")
        val sharp = sig.getJSONObject("sharpness")
        val grain = sig.getJSONObject("grain")
        val hal = sig.getJSONObject("halation")
        val quantiles = color.optJSONArray("luma_quantiles")
        val fallbackQ01 = if (quantiles != null && quantiles.length() > 0) {
            quantiles.optDouble(0, 0.0)
        } else {
            0.0
        }
        val blackLift = color.optDouble("black_floor", fallbackQ01).toFloat()
        val sigDto = ReferenceSignatureDto(
            referenceName = sig.optString("reference_name", "reference"),
            sourceWidth = sig.optInt("source_width", 0),
            sourceHeight = sig.optInt("source_height", 0),
            isMonochrome = color.optBoolean("is_monochrome", false),
            blackLift = blackLift,
            sharpnessScore = sharp.optDouble("sharpness_score", 0.55).toFloat(),
            grainRmsLuma = grain.optDouble("grain_rms_luma", 0.02).toFloat(),
            halationDetected = hal.optBoolean("halation_detected", false)
        )
        val candsArr = d.optJSONArray("candidates") ?: JSONArray()
        val cands = List(candsArr.length()) { i ->
            val o = candsArr.getJSONObject(i)
            ReferenceMatchCandidateDto(
                rank = o.optInt("rank", i + 1),
                filmId = o.getString("film_id"),
                filmName = o.optString("film_name", o.getString("film_id")),
                printProfile = o.optString("print_profile").takeIf { it.isNotBlank() && it != "null" },
                printName = o.optString("print_name").takeIf { it.isNotBlank() && it != "null" },
                scanFilm = o.optBoolean("scan_film", false),
                scorePct = o.optDouble("score_pct", 0.0).toFloat(),
                isBw = o.optBoolean("is_bw", false),
                isPositive = o.optBoolean("is_positive", false),
                rawCandidateJson = o.toString()
            )
        }
        ReferenceMatchReportDto(
            signature = sigDto,
            candidates = cands,
            elapsedMs = d.optLong("elapsed_ms", 0L)
        )
    }
}
