package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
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
 * Memory safeguards:
 *  - Downscales captured screenshots to <= 960px on the longest edge before OCR
 *    (~75% less RAM and ~3x faster recognition).
 *  - Immediately closes HardwareBuffers and recycles every intermediate Bitmap.
 *  - Lazily initializes ML Kit and releases native resources whenever monitoring
 *    pauses or Roblox leaves the foreground.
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
     * Captures the active Roblox display and runs on-device OCR.
     * Prefers AccessibilityService.takeScreenshot() on Android 11+ (no root required),
     * with an optional root screencap fallback when enabled.
     */
    suspend fun scanScreen(
        service: AccessibilityService,
        displayId: Int,
        allowRootFallback: Boolean,
    ): OcrScanResult? = withContext(Dispatchers.Default) {
        var scaledBitmap: Bitmap? = null
        var scaleBackX = 1f
        var scaleBackY = 1f

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val captured = captureViaAccessibility(service, displayId)
                    ?: if (displayId != Display.DEFAULT_DISPLAY) {
                        captureViaAccessibility(service, Display.DEFAULT_DISPLAY)
                    } else {
                        null
                    }
                if (captured != null) {
                    scaledBitmap = captured.bitmap
                    scaleBackX = captured.scaleBackX
                    scaleBackY = captured.scaleBackY
                }
            }

            if (scaledBitmap == null && allowRootFallback) {
                val captured = captureViaRoot(service.applicationContext)
                if (captured != null) {
                    scaledBitmap = captured.bitmap
                    scaleBackX = captured.scaleBackX
                    scaleBackY = captured.scaleBackY
                }
            }

            val bitmap = scaledBitmap ?: return@withContext null
            recognizeBitmap(bitmap, scaleBackX, scaleBackY)
        } catch (e: Exception) {
            Log.d(TAG, "Screen OCR scan skipped: ${e.message}")
            null
        } finally {
            try {
                scaledBitmap?.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private data class ScaledCapture(
        val bitmap: Bitmap,
        val scaleBackX: Float,
        val scaleBackY: Float,
    )

    @RequiresApi(Build.VERSION_CODES.R)
    private suspend fun captureViaAccessibility(
        service: AccessibilityService,
        displayId: Int,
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
                                val scaled = downscaleAndRecycle(swBitmap, origW, origH)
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

    private suspend fun captureViaRoot(context: Context): ScaledCapture? =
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
                downscaleAndRecycle(decoded, origW, origH)
            } catch (_: Exception) {
                null
            } finally {
                try { file.delete() } catch (_: Exception) { }
            }
        }

    private fun downscaleAndRecycle(source: Bitmap, origW: Int, origH: Int): ScaledCapture? {
        val w = source.width
        val h = source.height
        val longest = max(w, h)
        if (longest <= MAX_OCR_DIMENSION) {
            return ScaledCapture(
                bitmap = source,
                scaleBackX = origW.toFloat() / w.toFloat(),
                scaleBackY = origH.toFloat() / h.toFloat(),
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
        )
    }

    private suspend fun recognizeBitmap(
        bitmap: Bitmap,
        scaleBackX: Float,
        scaleBackY: Float,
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
                                            centerX = box.exactCenterX() * scaleBackX,
                                            centerY = box.exactCenterY() * scaleBackY,
                                        )
                                    )
                                }
                                for (el in line.elements) {
                                    val eBox = el.boundingBox
                                    if (eBox != null && el.text.isNotBlank()) {
                                        boxes.add(
                                            OcrBox(
                                                text = el.text.trim().lowercase(),
                                                centerX = eBox.exactCenterX() * scaleBackX,
                                                centerY = eBox.exactCenterY() * scaleBackY,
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
