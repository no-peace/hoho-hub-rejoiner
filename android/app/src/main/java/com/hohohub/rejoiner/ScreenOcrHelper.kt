package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.os.Build
import android.util.Log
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
import java.util.concurrent.Executors
import kotlin.coroutines.resume
import kotlin.math.max

/**
 * Low-memory on-device OCR helper for detecting Roblox in-game error modals
 * rendered inside native SurfaceViews (which are invisible to Accessibility text trees).
 *
 * Memory safeguards:
 *  - Optionally center-crops to the modal region (70% x 60%) to ignore corner chat/HUD.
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
    private val captureExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "HohoOcrCap").apply { isDaemon = true }
    }
    private val scalePaint = Paint(Paint.FILTER_BITMAP_FLAG)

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
     */
    suspend fun scanScreen(
        service: AccessibilityService,
        displayId: Int,
        allowRootFallback: Boolean,
        centerCrop: Boolean = false,
    ): OcrScanResult? = withContext(Dispatchers.Default) {
        var capturedBitmap: Bitmap? = null

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                capturedBitmap = captureViaAccessibility(service, displayId, centerCrop)
            }

            if (capturedBitmap == null && allowRootFallback) {
                capturedBitmap = captureViaRoot(service.applicationContext, displayId, centerCrop)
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

    @RequiresApi(Build.VERSION_CODES.R)
    private suspend fun captureViaAccessibility(
        service: AccessibilityService,
        displayId: Int,
        centerCrop: Boolean,
    ): Bitmap? = withTimeoutOrNull(SCREENSHOT_TIMEOUT_MS) {
        suspendCancellableCoroutine { cont ->
            try {
                service.takeScreenshot(
                    displayId,
                    captureExecutor,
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
                                val scaled = cropAndDownscaleAndRecycle(swBitmap, centerCrop)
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
                cropAndDownscaleAndRecycle(decoded, centerCrop)
            } catch (_: Exception) {
                null
            } finally {
                try { file.delete() } catch (_: Exception) { }
            }
        }

    /**
     * Performs optional 70% x 60% center-crop and downscaling to <= MAX_OCR_DIMENSION
     * in a single destination Bitmap allocation, recycling [source] immediately.
     */
    private fun cropAndDownscaleAndRecycle(source: Bitmap, centerCrop: Boolean): Bitmap {
        val w = source.width
        val h = source.height

        var srcLeft = 0
        var srcTop = 0
        var srcW = w
        var srcH = h
        if (centerCrop && w >= 320 && h >= 240) {
            srcLeft = (w * 15) / 100
            srcTop = (h * 20) / 100
            srcW = ((w * 70) / 100).coerceAtLeast(160).coerceAtMost(w - srcLeft)
            srcH = ((h * 60) / 100).coerceAtLeast(120).coerceAtMost(h - srcTop)
        }

        val longest = max(srcW, srcH)
        val targetW: Int
        val targetH: Int
        if (longest > MAX_OCR_DIMENSION) {
            val ratio = MAX_OCR_DIMENSION.toFloat() / longest.toFloat()
            targetW = max(1, (srcW * ratio).toInt())
            targetH = max(1, (srcH * ratio).toInt())
        } else {
            targetW = srcW
            targetH = srcH
        }

        if (srcLeft == 0 && srcTop == 0 && targetW == w && targetH == h) {
            return source
        }

        val out = Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        val srcRect = Rect(srcLeft, srcTop, srcLeft + srcW, srcTop + srcH)
        val dstRect = Rect(0, 0, targetW, targetH)
        canvas.drawBitmap(source, srcRect, dstRect, scalePaint)
        source.recycle()
        return out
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
