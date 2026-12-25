package de.spektrafilm.studio.data

import android.content.Context
import java.io.File

/**
 * Unpacks bundled `assets/spektrafilm_data/` (profiles, spectral LUTs, neutral filters, Adobe RGB & sRGB ICC)
 * into app-internal storage once per app version so Rust `StudioEngine` can read them natively.
 */
object AssetSync {
    private const val ASSET_ROOT = "spektrafilm_data"
    private const val MARKER_VERSION = "v2_2026_12"

    fun ensureBundledDataExtracted(context: Context): Pair<File, File> {
        val dataDir = File(context.filesDir, "data")
        val userDir = File(context.filesDir, "user")
        userDir.mkdirs()

        val marker = File(dataDir, ".synced_version")
        val profilesDir = File(dataDir, "profiles")
        if (!marker.isFile || marker.readText().trim() != MARKER_VERSION || !profilesDir.isDirectory) {
            copyAssetDir(context, ASSET_ROOT, dataDir)
            marker.writeText(MARKER_VERSION)
        }
        return dataDir to userDir
    }

    private fun copyAssetDir(context: Context, assetPath: String, targetDir: File) {
        val entries = context.assets.list(assetPath) ?: return
        if (entries.isEmpty()) {
            targetDir.parentFile?.mkdirs()
            context.assets.open(assetPath).use { input ->
                targetDir.outputStream().use { output -> input.copyTo(output) }
            }
        } else {
            targetDir.mkdirs()
            for (name in entries) {
                copyAssetDir(context, "$assetPath/$name", File(targetDir, name))
            }
        }
    }
}
