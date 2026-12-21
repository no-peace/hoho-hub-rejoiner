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
 *  - Maps recognized button coordinates back to absolute screen coordinates
 *    (scaleBack + window offset) so tapping Reconnect hits inside floating windows accurately.
 *  - Immediately closes HardwareBuffers, recycles intermediate Bitmaps, and releases
 *    ML Kit native buffers when idle.
 */
object ScreenOcrHelper {
    private const val TAG = "HohoOcr"
    private const val MAX_OCR_DIMENSION = 960
    private const val SCREENSHOT_TIMEOUT_MS = 4_000L
    private const val OCR_TIMEOUT_MS = 6_000L

    data class OcrBox(
        val text: String,
        val centerX: Float,
        val centerY: Float,
    )

    data class OcrScanResult(
        val fullText: String,
        val boxes: List<OcrBox>,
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
    ): OcrScanResult? = withContext(Dispatchers.Default) {
        // 1. On Android 14+ when Roblox is in a floating window, try window-only capture first.
        if (isFloating &&
            windowId >= 0 &&
            windowBounds != null &&
            !windowBounds.isEmpty &&
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
        ) {
            val winCap = captureWindowViaAccessibility(service, windowId, windowBounds)
            if (winCap != null) {
                val res = try {
                    recognizeBitmap(
                        winCap.bitmap,
                        winCap.scaleBackX,
                        winCap.scaleBackY,
                        winCap.offsetX,
                        winCap.offsetY,
                    )
                } finally {
                    try { winCap.bitmap.recycle() } catch (_: Exception) { }
                }
                if (res != null && res.fullText.isNotBlank()) {
                    return@withContext res
                }
            }
        }

        // 2. Display capture (cropped strictly to windowBounds when Roblox is floating).
        val cropRect = if (isFloating && windowBounds != null && !windowBounds.isEmpty) {
            windowBounds
        } else {
            null
        }
        var scaledCapture: ScaledCapture? = null

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                scaledCapture = captureViaAccessibility(service, displayId, cropRect)
                    ?: if (displayId != Display.DEFAULT_DISPLAY) {
                        captureViaAccessibility(service, Display.DEFAULT_DISPLAY, cropRect)
                    } else {
                        null
                    }
            }

            if (scaledCapture == null && allowRootFallback) {
                scaledCapture = captureViaRoot(service.applicationContext, cropRect)
            }

            val cap = scaledCapture ?: return@withContext null
            recognizeBitmap(
                cap.bitmap,
                cap.scaleBackX,
                cap.scaleBackY,
                cap.offsetX,
                cap.offsetY,
            )
        } catch (e: Exception) {
            Log.d(TAG, "Screen OCR scan skipped: ${e.message}")
            null
        } finally {
            try {
                scaledCapture?.bitmap?.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private data class ScaledCapture(
        val bitmap: Bitmap,
        val scaleBackX: Float,
        val scaleBackY: Float,
        val offsetX: Float,
        val offsetY: Float,
    )

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private suspend fun captureWindowViaAccessibility(
        service: AccessibilityService,
        windowId: Int,
        windowBounds: Rect,
    ): ScaledCapture? = withTimeoutOrNull(SCREENSHOT_TIMEOUT_MS) {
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
                                // Map window-local bitmap coordinates back to windowBounds on screen.
                                val scaled = downscaleAndRecycle(
                                    source = swBitmap,
                                    origW = windowBounds.width().coerceAtLeast(1),
                                    origH = windowBounds.height().coerceAtLeast(1),
                                    offsetX = windowBounds.left.toFloat(),
                                    offsetY = windowBounds.top.toFloat(),
                                )
                                swBitmap = null
                                if (cont.isActive) {
                                    cont.resume(scaled)
                                } else {
                                    scaled?.bitmap?.recycle()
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
    ): ScaledCapture? = withTimeoutOrNull(SCREENSHOT_TIMEOUT_MS) {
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
                                val scaled = cropAndDownscaleAndRecycle(swBitmap, origW, origH, cropBounds)
                                swBitmap = null
                                if (cont.isActive) {
                                    cont.resume(scaled)
                                } else {
                                    scaled?.bitmap?.recycle()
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

    private suspend fun captureViaRoot(context: Context, cropBounds: Rect?): ScaledCapture? =
        withContext(Dispatchers.IO) {
            val file = File(context.cacheDir, "hoho-ocr-cap.png")
            try {
                if (!RootHelper.captureScreenToCache(context, file)) return@withContext null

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
                cropAndDownscaleAndRecycle(decoded, origW, origH, cropBounds)
            } catch (_: Exception) {
                null
            } finally {
                try { file.delete() } catch (_: Exception) { }
            }
        }

    private fun cropAndDownscaleAndRecycle(
        source: Bitmap,
        origW: Int,
        origH: Int,
        cropBounds: Rect?,
    ): ScaledCapture? {
        if (cropBounds != null && !cropBounds.isEmpty) {
            val sx = source.width.toFloat() / origW.toFloat()
            val sy = source.height.toFloat() / origH.toFloat()
            val cLeft = (cropBounds.left * sx).toInt().coerceIn(0, source.width - 1)
            val cTop = (cropBounds.top * sy).toInt().coerceIn(0, source.height - 1)
            val cRight = (cropBounds.right * sx).toInt().coerceIn(cLeft + 1, source.width)
            val cBottom = (cropBounds.bottom * sy).toInt().coerceIn(cTop + 1, source.height)
            val cW = cRight - cLeft
            val cH = cBottom - cTop
            if (cW >= 64 && cH >= 64 && (cW < source.width || cH < source.height)) {
                val cropped = Bitmap.createBitmap(source, cLeft, cTop, cW, cH)
                if (cropped !== source) {
                    source.recycle()
                }
                val origCropLeft = (cLeft / sx)
                val origCropTop = (cTop / sy)
                val origCropW = (cW / sx).toInt().coerceAtLeast(1)
                val origCropH = (cH / sy).toInt().coerceAtLeast(1)
                return downscaleAndRecycle(cropped, origCropW, origCropH, origCropLeft, origCropTop)
            }
        }
        return downscaleAndRecycle(source, origW, origH, 0f, 0f)
    }

    private fun downscaleAndRecycle(
        source: Bitmap,
        origW: Int,
        origH: Int,
        offsetX: Float,
        offsetY: Float,
    ): ScaledCapture {
        val w = source.width
        val h = source.height
        val longest = max(w, h)
        if (longest <= MAX_OCR_DIMENSION) {
            return ScaledCapture(
                bitmap = source,
                scaleBackX = origW.toFloat() / w.toFloat(),
                scaleBackY = origH.toFloat() / h.toFloat(),
                offsetX = offsetX,
                offsetY = offsetY,
            )
        }
        val ratio = MAX_OCR_DIMENSION.toFloat() / longest.toFloat()
        val targetW = max(1, (w * ratio).toInt())
        val targetH = max(1, (h * ratio).toInt())
        val resized = Bitmap.createScaledBitmap(source, targetW, targetH, true)
        if (resized !== source) {
            source.recycle()
        }
        return ScaledCapture(
            bitmap = resized,
            scaleBackX = origW.toFloat() / targetW.toFloat(),
            scaleBackY = origH.toFloat() / targetH.toFloat(),
            offsetX = offsetX,
            offsetY = offsetY,
        )
    }

    private suspend fun recognizeBitmap(
        bitmap: Bitmap,
        scaleBackX: Float,
        scaleBackY: Float,
        offsetX: Float,
        offsetY: Float,
    ): OcrScanResult? = withTimeoutOrNull(OCR_TIMEOUT_MS) {
        suspendCancellableCoroutine { cont ->
            try {
                val image = InputImage.fromBitmap(bitmap, 0)
                obtainRecognizer()
                    .process(image)
                    .addOnSuccessListener { visionText: Text ->
                        val boxes = ArrayList<OcrBox>()
                        for (block in visionText.textBlocks) {
                            for (line in block.lines) {
                                val box = line.boundingBox
                                if (box != null && line.text.isNotBlank()) {
                                    boxes.add(
                                        OcrBox(
                                            text = line.text.trim().lowercase(),
                                            centerX = box.exactCenterX() * scaleBackX + offsetX,
                                            centerY = box.exactCenterY() * scaleBackY + offsetY,
                                        )
                                    )
                                }
                                for (el in line.elements) {
                                    val eBox = el.boundingBox
                                    if (eBox != null && el.text.isNotBlank()) {
                                        boxes.add(
                                            OcrBox(
                                                text = el.text.trim().lowercase(),
                                                centerX = eBox.exactCenterX() * scaleBackX + offsetX,
                                                centerY = eBox.exactCenterY() * scaleBackY + offsetY,
                                            )
                                        )
                                    }
                                }
                            }
                        }
                        if (cont.isActive) {
                            cont.resume(
                                OcrScanResult(
                                    fullText = visionText.text.lowercase().take(8000),
                                    boxes = boxes,
                                )
                            )
                        }
                    }
                    .addOnFailureListener { e ->
                        Log.d(TAG, "ML Kit recognition failed: ${e.message}")
                        if (cont.isActive) cont.resume(null)
                    }
            } catch (e: Exception) {
                Log.d(TAG, "ML Kit invocation error", e)
                if (cont.isActive) cont.resume(null)
            }
        }
    }
}
