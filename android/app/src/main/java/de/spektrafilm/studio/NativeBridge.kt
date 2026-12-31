package de.spektrafilm.studio

import android.graphics.Bitmap
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * JNI bridge to the shared Rust `spektrafilm-studio` engine (`libspektrafilm_ffi.so`).
 * All structured arguments and return payloads use JSON so new analog controls can be added
 * cleanly without breaking native signatures.
 */
object NativeBridge {
    init {
        System.loadLibrary("spektrafilm_ffi")
    }

    external fun nativeInit(dataDir: String, userDir: String): String
    external fun nativeDefaultRecipeJson(): String
    external fun nativeGetCatalogJson(): String
    external fun nativeLoadImage(
        imagePath: String,
        maxPreviewDim: Int,
        fallbackColorSpace: String
    ): String

    external fun nativeGetOriginalPreviewRgba(): ByteArray?
    external fun nativeRenderPreviewRgba(recipeJson: String, maxPreviewDim: Int): ByteArray?
    external fun nativeExportFullRes(
        recipeJson: String,
        outputPath: String,
        tileSize: Int
    ): String

    external fun nativeGetExportProgress(): Int
    external fun nativeCancelExport()

    external fun nativeImportLut(srcPath: String): String
    external fun nativeSavePreset(recipeJson: String): String
    external fun nativeLoadPreset(presetId: String): String
    external fun nativeExportPresetBundle(recipeJson: String, outZipPath: String): String
    external fun nativeImportPresetBundle(zipPath: String): String
    external fun nativeExportLumixS9Lut(
        recipeJson: String,
        inputSpace: String,
        size: Int,
        outCubePath: String
    ): String

    external fun nativeExportUniversalLut(
        recipeJson: String,
        inputSpace: String,
        outputSpace: String,
        size: Int,
        format: String,
        outPath: String
    ): String

    external fun nativeImportSpektrafilmProfile(jsonPath: String): String
    external fun nativeImportSpektrafilmArchive(zipPath: String, sourceLabel: String): String
    external fun nativeRollbackSpektrafilmOverlay(): String
    external fun nativeResetSpektrafilmOverlay(): String

    external fun nativeLoadDepthMap(path: String): String
    external fun nativeClearDepthMap(): String
    external fun nativeSampleDepthMap(u: Float, v: Float): Float
    external fun nativeLoadSecondExposure(
        imagePath: String,
        maxPreviewDim: Int,
        fallbackColorSpace: String
    ): String
    external fun nativeClearSecondExposure(): String
    external fun nativeFreshRandomSeed(): Long
    external fun nativeAnalyzeReference(referencePath: String, useLoadedTarget: Boolean): String
    external fun nativeComposeMatchedRecipe(
        candidateJson: String,
        controlsJson: String,
        currentRecipeJson: String
    ): String

    data class DecodedPreview(
        val bitmap: Bitmap,
        val elapsedMs: Int
    )

    /** Decode `[width_u32_le, height_u32_le, elapsed_ms_u32_le, RGBA8888...]` into an Android Bitmap. */
    fun decodeRgbaPacket(packet: ByteArray?): DecodedPreview? {
        if (packet == null || packet.size < 12) return null
        val header = ByteBuffer.wrap(packet, 0, 12).order(ByteOrder.LITTLE_ENDIAN)
        val w = header.int
        val h = header.int
        val elapsed = header.int
        if (w <= 0 || h <= 0 || packet.size < 12 + w * h * 4) return null
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        bmp.copyPixelsFromBuffer(ByteBuffer.wrap(packet, 12, w * h * 4))
        return DecodedPreview(bmp, elapsed)
    }
}
