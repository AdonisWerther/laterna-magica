package de.spektrafilm.studio.data

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import de.spektrafilm.studio.ui.i18n.StudioI18n
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

object MediaExporter {

    fun queryDisplayName(context: Context, uri: Uri, fallback: String): String {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        val name = cursor.getString(idx)
                        if (!name.isNullOrBlank()) return name
                    }
                }
            }
        return fallback
    }

    /** Copy a content URI into app cache preserving its original file extension for Rust decoding. */
    fun copyUriToCache(context: Context, uri: Uri, subdir: String, fallbackName: String): File {
        val rawName = queryDisplayName(context, uri, fallbackName)
        val safeName = rawName.replace(Regex("[^A-Za-z0-9._-]"), "_")
        val dir = File(context.cacheDir, subdir).apply { mkdirs() }
        val target = File(dir, safeName)
        context.contentResolver.openInputStream(uri)?.use { input ->
            target.outputStream().use { output -> input.copyTo(output) }
        } ?: error(StudioI18n.tr(StudioI18n.detectOsLanguage(), "status.err_file_read"))
        return target
    }

    /** Copy a generated temp file (e.g. Lumix S9 .cube LUT) into a SAF CreateDocument URI. */
    fun copyFileToUri(
        context: Context,
        sourceFile: File,
        destUri: Uri,
        lang: String = StudioI18n.detectOsLanguage()
    ) {
        context.contentResolver.openOutputStream(destUri)?.use { out ->
            sourceFile.inputStream().use { inp -> inp.copyTo(out) }
        } ?: error(StudioI18n.tr(lang, "status.err_output_stream"))
    }

    internal fun scaleDimensionsToMax(width: Int, height: Int, maxDim: Int): Pair<Int, Int> {
        if (width <= 0 || height <= 0 || maxDim <= 0) return width.coerceAtLeast(1) to height.coerceAtLeast(1)
        val longest = maxOf(width, height)
        if (longest <= maxDim) return width to height
        val scale = maxDim.toDouble() / longest.toDouble()
        val outW = (width * scale).toInt().coerceIn(1, maxDim)
        val outH = (height * scale).toInt().coerceIn(1, maxDim)
        return outW to outH
    }

    internal fun exifOrientationTransform(orientation: Int): Pair<Float, Boolean> = when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> 0f to true
        ExifInterface.ORIENTATION_ROTATE_180 -> 180f to false
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> 180f to true
        ExifInterface.ORIENTATION_TRANSPOSE -> 90f to true
        ExifInterface.ORIENTATION_ROTATE_90 -> 90f to false
        ExifInterface.ORIENTATION_TRANSVERSE -> 270f to true
        ExifInterface.ORIENTATION_ROTATE_270 -> 270f to false
        else -> 0f to false
    }

    /** Decode an EXIF-oriented, memory-safe thumbnail strictly capped at <= maxDim px. */
    fun decodeSampledThumbnail(file: File, maxDim: Int = 320): Bitmap? {
        return runCatching {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.absolutePath, bounds)
            val w = bounds.outWidth
            val h = bounds.outHeight
            if (w <= 0 || h <= 0) return@runCatching null
            var sample = 1
            while ((w / (sample * 2)) >= maxDim || (h / (sample * 2)) >= maxDim) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            var bmp = BitmapFactory.decodeFile(file.absolutePath, opts) ?: return@runCatching null

            val (scaledW, scaledH) = scaleDimensionsToMax(bmp.width, bmp.height, maxDim)
            if (scaledW != bmp.width || scaledH != bmp.height) {
                val scaled = Bitmap.createScaledBitmap(bmp, scaledW, scaledH, true)
                if (scaled !== bmp) bmp.recycle()
                bmp = scaled
            }

            val orientation = runCatching {
                ExifInterface(file.absolutePath).getAttributeInt(
                    ExifInterface.TAG_ORIENTATION,
                    ExifInterface.ORIENTATION_NORMAL
                )
            }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
            val (rotDeg, flipH) = exifOrientationTransform(orientation)
            if (rotDeg != 0f || flipH) {
                val m = Matrix()
                if (flipH) m.postScale(-1f, 1f)
                if (rotDeg != 0f) m.postRotate(rotDeg)
                val oriented = Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, m, true)
                if (oriented !== bmp) bmp.recycle()
                bmp = oriented
            }
            bmp
        }.getOrNull()
    }

    /**
     * Save a 100% full-resolution exported image file into Android Gallery (`Pictures/LaternaMagica/`)
     * via MediaStore without any re-encoding or downscaling.
     */
    fun saveToGalleryPictures(
        context: Context,
        sourceFile: File,
        displayName: String,
        mimeType: String,
        lang: String = StudioI18n.detectOsLanguage()
    ): Uri {
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Images.Media.MIME_TYPE, mimeType)
            put(
                MediaStore.Images.Media.RELATIVE_PATH,
                "${Environment.DIRECTORY_PICTURES}/LaternaMagica"
            )
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: error(StudioI18n.tr(lang, "status.err_mediastore"))
        try {
            resolver.openOutputStream(uri)?.use { out ->
                sourceFile.inputStream().use { inp -> inp.copyTo(out) }
            } ?: error(StudioI18n.tr(lang, "status.err_output_stream"))

            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            return uri
        } catch (e: Exception) {
            resolver.delete(uri, null, null)
            throw e
        }
    }

    data class GithubRelease(
        val repo: String,
        val tagName: String,
        val name: String,
        val zipballUrl: String
    )

    /** Check latest GitHub release (or default branch archive) for Spektrafilm profile updates. */
    fun checkLatestGithubRelease(repo: String): GithubRelease {
        val releaseUrl = URL("https://api.github.com/repos/$repo/releases/latest")
        try {
            val body = httpGetString(releaseUrl)
            val json = JSONObject(body)
            val tag = json.optString("tag_name")
            if (tag.isNotBlank()) {
                return GithubRelease(
                    repo = repo,
                    tagName = tag,
                    name = json.optString("name", tag),
                    zipballUrl = json.optString(
                        "zipball_url",
                        "https://github.com/$repo/archive/refs/tags/$tag.zip"
                    )
                )
            }
        } catch (_: Exception) {
            // Fall through to default branch archive
        }
        val repoJson = JSONObject(httpGetString(URL("https://api.github.com/repos/$repo")))
        val branch = repoJson.optString("default_branch", "main")
        return GithubRelease(
            repo = repo,
            tagName = branch,
            name = "$repo ($branch)",
            zipballUrl = "https://github.com/$repo/archive/refs/heads/$branch.zip"
        )
    }

    fun downloadUrlToFile(urlStr: String, destFile: File) {
        val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = true
            connectTimeout = 20_000
            readTimeout = 90_000
            setRequestProperty("User-Agent", "SpektrafilmStudio-Android/0.2")
        }
        conn.inputStream.use { inp ->
            destFile.outputStream().use { out -> inp.copyTo(out) }
        }
        conn.disconnect()
    }

    private fun httpGetString(url: URL): String {
        val conn = (url.openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 20_000
            setRequestProperty("User-Agent", "SpektrafilmStudio-Android/0.2")
            setRequestProperty("Accept", "application/vnd.github+json")
        }
        return try {
            if (conn.responseCode !in 200..299) {
                error("HTTP ${conn.responseCode}")
            }
            conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }
}
