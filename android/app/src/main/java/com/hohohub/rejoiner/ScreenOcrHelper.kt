package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Rect
import android.os.Build
import android.util.Log
import android.view.Display
import androidx.annotation.RequiresApi
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.Text
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.TextRecognizer
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import kotlin.coroutines.resume
import kotlin.math.max

/**
 * Low-memory on-device OCR helper for detecting Roblox in-game error modals
 * rendered inside native SurfaceViews (which are invisible to Accessibility text trees).
 *
 * Floating-window & memory safeguards:
 *  - When Roblox runs in a floating/pop-up window, captures ONLY Roblox's window
 *    (AccessibilityService.takeScreenshotOfWindow on Android 14+, or bounds-cropped
 *    display capture on Android 11-13). Other apps and our status HUD are never scanned.
 *  - Downscales captured bitmaps to <= 960px on the longest edge before OCR.
 *  - Immediately closes HardwareBuffers, recycles intermediate Bitmaps, and releases
 *    ML Kit native buffers when idle.
 */
object ScreenOcrHelper {
    private const val TAG = "HohoOcr"
    private const val MAX_OCR_DIMENSION = 960
    private const val SCREENSHOT_TIMEOUT_MS = 4_000L
    private const val OCR_TIMEOUT_MS = 6_000L

    data class OcrScanResult(
        val fullText: String,
    )

    @Volatile
    private var recognizer: TextRecognizer? = null
    private val recognizerLock = Any()

    private fun obtainRecognizer(): TextRecognizer {
        synchronized(recognizerLock) {
            val existing = recognizer
            if (existing != null) return existing
            val created = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
            recognizer = created
            return created
        }
    }

    /** Frees ML Kit native buffers when monitoring is paused or Roblox is backgrounded. */
    fun release() {
        synchronized(recognizerLock) {
            try {
                recognizer?.close()
            } catch (_: Exception) {
            }
            recognizer = null
        }
    }

    /**
     * Captures the active Roblox window/display and runs on-device OCR.
     *
     * When [isFloating] is true, prefers Android 14+ takeScreenshotOfWindow([windowId])
     * and falls back to cropping the display screenshot strictly to [windowBounds],
     * preventing false triggers from other foreground apps or our own floating HUD.
     */
    suspend fun scanScreen(
        service: AccessibilityService,
        displayId: Int,
        allowRootFallback: Boolean,
        windowId: Int = -1,
        windowBounds: Rect? = null,
        isFloating: Boolean = false,
        centerCrop: Boolean = false,
    ): OcrScanResult? = withContext(Dispatchers.Default) {
        // 1. On Android 14+ when Roblox is in a floating window, try window-only capture first.
        if (isFloating &&
            windowId >= 0 &&
            windowBounds != null &&
            !windowBounds.isEmpty &&
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
        ) {
            val winBitmap = captureWindowViaAccessibility(service, windowId, centerCrop)
            if (winBitmap != null) {
                val res = recognizeBitmapAndRecycle(winBitmap)
                if (res != null && res.fullText.isNotBlank()) {
                    return@withContext res
                }
            }
        }

        // 2. Display capture (cropped strictly to windowBounds when Roblox is floating,
        //    then optionally center-cropped to the modal area to ignore corner chat/HUD).
        val cropRect = if (isFloating && windowBounds != null && !windowBounds.isEmpty) {
            windowBounds
        } else {
            null
        }
        var capturedBitmap: Bitmap? = null

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                capturedBitmap = captureViaAccessibility(service, displayId, cropRect, centerCrop)
            }

            if (capturedBitmap == null && allowRootFallback) {
                capturedBitmap = captureViaRoot(service.applicationContext, cropRect, displayId, centerCrop)
            }

            val bitmap = capturedBitmap ?: return@withContext null
            // Ownership transfers to recognizeBitmapAndRecycle, which recycles
            // strictly in ML Kit's onComplete callback so timeouts cannot recycle in-use memory.
            capturedBitmap = null
            recognizeBitmapAndRecycle(bitmap)
        } catch (e: Exception) {
            Log.d(TAG, "Screen OCR scan skipped: ${e.message}")
            null
        } finally {
            try {
                capturedBitmap?.recycle()
            } catch (_: Exception) {
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private suspend fun captureWindowViaAccessibility(
        service: AccessibilityService,
        windowId: Int,
        centerCrop: Boolean,
    ): Bitmap? = withTimeoutOrNull(SCREENSHOT_TIMEOUT_MS) {
        suspendCancellableCoroutine { cont ->
            try {
                service.takeScreenshotOfWindow(
                    windowId,
                    service.mainExecutor,
                    object : AccessibilityService.TakeScreenshotCallback {
                        override fun onSuccess(result: AccessibilityService.ScreenshotResult) {
                            val hb = result.hardwareBuffer
                            var hwBitmap: Bitmap? = null
                            var swBitmap: Bitmap? = null
                            try {
                                hwBitmap = Bitmap.wrapHardwareBuffer(hb, result.colorSpace)
                                if (hwBitmap == null) {
                                    if (cont.isActive) cont.resume(null)
                                    return
                                }
                                swBitmap = hwBitmap.copy(Bitmap.Config.ARGB_8888, false)
                                hwBitmap.recycle()
                                hwBitmap = null
                                if (swBitmap == null) {
                                    if (cont.isActive) cont.resume(null)
                                    return
                                }
                                val processed = if (centerCrop) {
                                    centerCropAndRecycle(swBitmap)
                                } else {
                                    swBitmap
                                }
                                swBitmap = null
                                val scaled = downscaleAndRecycle(processed)
                                if (cont.isActive) {
                                    cont.resume(scaled)
                                } else {
                                    scaled.recycle()
                                }
                            } catch (e: Exception) {
                                Log.d(TAG, "Window screenshot buffer conversion failed", e)
                                if (cont.isActive) cont.resume(null)
                            } finally {
                                try { hwBitmap?.recycle() } catch (_: Exception) { }
                                try { swBitmap?.recycle() } catch (_: Exception) { }
                                try { hb.close() } catch (_: Exception) { }
                            }
                        }

                        override fun onFailure(errorCode: Int) {
                            Log.d(TAG, "takeScreenshotOfWindow(win=$windowId) failed: code=$errorCode")
                            if (cont.isActive) cont.resume(null)
                        }
                    }
                )
            } catch (e: Exception) {
                Log.d(TAG, "takeScreenshotOfWindow threw: ${e.message}")
                if (cont.isActive) cont.resume(null)
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.R)
    private suspend fun captureViaAccessibility(
        service: AccessibilityService,
        displayId: Int,
        cropBounds: Rect?,
        centerCrop: Boolean,
    ): Bitmap? = withTimeoutOrNull(SCREENSHOT_TIMEOUT_MS) {
        suspendCancellableCoroutine { cont ->
            try {
                service.takeScreenshot(
                    displayId,
                    service.mainExecutor,
                    object : AccessibilityService.TakeScreenshotCallback {
                        override fun onSuccess(result: AccessibilityService.ScreenshotResult) {
                            val hb = result.hardwareBuffer
                            var hwBitmap: Bitmap? = null
                            var swBitmap: Bitmap? = null
                            try {
                                hwBitmap = Bitmap.wrapHardwareBuffer(hb, result.colorSpace)
                                if (hwBitmap == null) {
                                    if (cont.isActive) cont.resume(null)
                                    return
                                }
                                val origW = hwBitmap.width
                                val origH = hwBitmap.height
                                swBitmap = hwBitmap.copy(Bitmap.Config.ARGB_8888, false)
                                hwBitmap.recycle()
                                hwBitmap = null
                                if (swBitmap == null) {
                                    if (cont.isActive) cont.resume(null)
                                    return
                                }
                                val scaled = cropAndDownscaleAndRecycle(swBitmap, origW, origH, cropBounds, centerCrop)
                                swBitmap = null
                                if (cont.isActive) {
                                    cont.resume(scaled)
                                } else {
                                    scaled.recycle()
                                }
                            } catch (e: Exception) {
                                Log.d(TAG, "Screenshot buffer conversion failed", e)
                                if (cont.isActive) cont.resume(null)
                            } finally {
                                try { hwBitmap?.recycle() } catch (_: Exception) { }
                                try { swBitmap?.recycle() } catch (_: Exception) { }
                                try { hb.close() } catch (_: Exception) { }
                            }
                        }

                        override fun onFailure(errorCode: Int) {
                            Log.d(TAG, "takeScreenshot(display=$displayId) failed: code=$errorCode")
                            if (cont.isActive) cont.resume(null)
                        }
                    }
                )
            } catch (e: Exception) {
                Log.d(TAG, "takeScreenshot threw: ${e.message}")
                if (cont.isActive) cont.resume(null)
            }
        }
    }

    private suspend fun captureViaRoot(
        context: Context,
        cropBounds: Rect?,
        displayId: Int,
        centerCrop: Boolean,
    ): Bitmap? =
        withContext(Dispatchers.IO) {
            val file = File(context.cacheDir, "hoho-ocr-cap.png")
            try {
                if (!RootHelper.captureScreenToCache(context, file, displayId)) return@withContext null

                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.absolutePath, bounds)
                val origW = bounds.outWidth
                val origH = bounds.outHeight
                if (origW <= 0 || origH <= 0) return@withContext null

                var sample = 1
                while (max(origW / sample, origH / sample) > MAX_OCR_DIMENSION * 2) {
                    sample *= 2
                }
                val opts = BitmapFactory.Options().apply {
                    inSampleSize = sample
                    inPreferredConfig = Bitmap.Config.ARGB_8888
                }
                val decoded = BitmapFactory.decodeFile(file.absolutePath, opts)
                    ?: return@withContext null
                cropAndDownscaleAndRecycle(decoded, origW, origH, cropBounds, centerCrop)
            } catch (_: Exception) {
                null
            } finally {
                try { file.delete() } catch (_: Exception) { }
            }
        }

    private fun centerCropAndRecycle(source: Bitmap): Bitmap {
        val w = source.width
        val h = source.height
        if (w < 320 || h < 240) return source
        val left = (w * 15) / 100
        val top = (h * 20) / 100
        val cropW = ((w * 70) / 100).coerceAtLeast(160).coerceAtMost(w - left)
        val cropH = ((h * 60) / 100).coerceAtLeast(120).coerceAtMost(h - top)
        if (cropW >= w && cropH >= h) return source
        val cropped = Bitmap.createBitmap(source, left, top, cropW, cropH)
        if (cropped !== source) {
            source.recycle()
        }
        return cropped
    }

    private fun cropAndDownscaleAndRecycle(
        source: Bitmap,
        origW: Int,
        origH: Int,
        cropBounds: Rect?,
        centerCrop: Boolean,
    ): Bitmap {
        var working = source
        if (cropBounds != null && !cropBounds.isEmpty) {
            val sx = working.width.toFloat() / origW.toFloat()
            val sy = working.height.toFloat() / origH.toFloat()
            val cLeft = (cropBounds.left * sx).toInt().coerceIn(0, working.width - 1)
            val cTop = (cropBounds.top * sy).toInt().coerceIn(0, working.height - 1)
            val cRight = (cropBounds.right * sx).toInt().coerceIn(cLeft + 1, working.width)
            val cBottom = (cropBounds.bottom * sy).toInt().coerceIn(cTop + 1, working.height)
            val cW = cRight - cLeft
            val cH = cBottom - cTop
            if (cW >= 64 && cH >= 64 && (cW < working.width || cH < working.height)) {
                val cropped = Bitmap.createBitmap(working, cLeft, cTop, cW, cH)
                if (cropped !== working) {
                    working.recycle()
                }
                working = cropped
            }
        }
        if (centerCrop) {
            working = centerCropAndRecycle(working)
        }
        return downscaleAndRecycle(working)
    }

    private fun downscaleAndRecycle(source: Bitmap): Bitmap {
        val w = source.width
        val h = source.height
        val longest = max(w, h)
        if (longest <= MAX_OCR_DIMENSION) {
            return source
        }
        val ratio = MAX_OCR_DIMENSION.toFloat() / longest.toFloat()
        val targetW = max(1, (w * ratio).toInt())
        val targetH = max(1, (h * ratio).toInt())
        val resized = Bitmap.createScaledBitmap(source, targetW, targetH, true)
        if (resized !== source) {
            source.recycle()
        }
        return resized
    }

    private suspend fun recognizeBitmapAndRecycle(
        bitmap: Bitmap,
    ): OcrScanResult? = withTimeoutOrNull(OCR_TIMEOUT_MS) {
        suspendCancellableCoroutine { cont ->
            var taskStarted = false
            try {
                val image = InputImage.fromBitmap(bitmap, 0)
                obtainRecognizer()
                    .process(image)
                    .addOnSuccessListener { visionText: Text ->
                        if (cont.isActive) {
                            cont.resume(
                                OcrScanResult(
                                    fullText = visionText.text.lowercase().take(8000),
                                )
                            )
                        }
                    }
                    .addOnFailureListener { e ->
                        Log.d(TAG, "ML Kit recognition failed: ${e.message}")
                        if (cont.isActive) cont.resume(null)
                    }
                    .addOnCompleteListener {
                        try {
                            if (!bitmap.isRecycled) bitmap.recycle()
                        } catch (_: Exception) {
                        }
                    }
                taskStarted = true
            } catch (e: Exception) {
                Log.d(TAG, "ML Kit invocation error", e)
                if (!taskStarted) {
                    try {
                        if (!bitmap.isRecycled) bitmap.recycle()
                    } catch (_: Exception) {
                    }
                }
                if (cont.isActive) cont.resume(null)
            }
        }
    }
}
