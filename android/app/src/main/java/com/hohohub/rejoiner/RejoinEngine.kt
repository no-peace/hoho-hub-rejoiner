package com.hohohub.rejoiner

import android.app.ActivityOptions
import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

object RejoinEngine {
    private const val TAG = "HohoRejoin"
    @Volatile private var lastRejoinMs: Long = 0L
    private const val DEFAULT_COOLDOWN_SECONDS = 10
    private val webhookExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "HohoWebhook").apply { isDaemon = true }
    }

    fun canRejoinNow(cooldownSeconds: Int = DEFAULT_COOLDOWN_SECONDS): Boolean =
        System.currentTimeMillis() - lastRejoinMs >= cooldownSeconds.coerceIn(3, 120) * 1_000L

    fun millisSinceLastLaunch(): Long =
        if (lastRejoinMs <= 0L) Long.MAX_VALUE else (System.currentTimeMillis() - lastRejoinMs).coerceAtLeast(0L)

    fun markRejoin() {
        lastRejoinMs = System.currentTimeMillis()
    }

    /**
     * Computes a compact top-right floating window rectangle for Freeform-capable
     * Android devices when the user prefers launching Roblox in a floating window.
     */
    fun defaultFloatingBounds(ctx: Context): Rect {
        val dm = ctx.resources.displayMetrics
        val w = dm.widthPixels.coerceAtLeast(360)
        val h = dm.heightPixels.coerceAtLeast(640)
        val margin = (16 * dm.density).toInt()
        val topOffset = (80 * dm.density).toInt()
        val boxW = (w * 0.50f).toInt().coerceAtLeast(240)
        val boxH = (h * 0.38f).toInt().coerceAtLeast(240)
        val left = (w - boxW - margin).coerceAtLeast(0)
        val top = topOffset.coerceAtMost((h - boxH).coerceAtLeast(0))
        return Rect(left, top, left + boxW, top + boxH)
    }

    /**
     * Safe to call from the main thread: root work is dispatched to IO and
     * Android activity launch is performed on Main.
     *
     * When [launchBounds] is provided on Android 7+, passes it via
     * ActivityOptions.setLaunchBounds() so Freeform/floating-window devices
     * reopen Roblox inside its floating rectangle without hijacking full screen.
     */
    suspend fun launchDeeplink(
        ctx: Context,
        cfg: RejoinConfig,
        launchBounds: Rect? = null,
        skipRootForceStop: Boolean = false,
        clearTask: Boolean = false,
        webhookMessage: String? = null,
    ): Boolean {
        return try {
            ConfigStore.validate(cfg)
            if (cfg.useRoot && !skipRootForceStop) {
                val stopped = RootHelper.forceStop(cfg.packageName)
                if (!stopped) Log.i(TAG, "Root force-stop unavailable; continuing without it")
            }

            val link = ConfigStore.buildDeeplink(cfg)
            val effectiveBounds = when {
                launchBounds != null && !launchBounds.isEmpty -> launchBounds
                cfg.keepFloatingWindow -> defaultFloatingBounds(ctx)
                else -> null
            }

            withContext(Dispatchers.Main) {
                val optionsBundle = if (effectiveBounds != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    try {
                        ActivityOptions.makeBasic().setLaunchBounds(effectiveBounds).toBundle()
                    } catch (_: Exception) {
                        null
                    }
                } else {
                    null
                }

                val flags = if (clearTask) {
                    Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK
                } else {
                    Intent.FLAG_ACTIVITY_NEW_TASK
                }

                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(link)).apply {
                    addFlags(flags)
                    setPackage(cfg.packageName)
                }
                // Keep launches strictly scoped to the configured Roblox package so
                // a missing/broken clone never launches another account or a browser.
                try {
                    if (optionsBundle != null) {
                        ctx.startActivity(intent, optionsBundle)
                    } else {
                        ctx.startActivity(intent)
                    }
                } catch (_: Exception) {
                    ctx.startActivity(intent)
                }
            }
            markRejoin()
            notifyWebhook(
                cfg.webhookUrl,
                webhookMessage ?: "Rejoin launch requested for ${cfg.packageName}"
            )
            true
        } catch (e: Exception) {
            markRejoin()
            Log.e(TAG, "launch failed", e)
            false
        }
    }

    fun notifyWebhook(url: String, text: String) {
        if (url.isBlank()) return
        webhookExecutor.execute {
            var conn: HttpURLConnection? = null
            try {
                val uri = java.net.URI(url.trim())
                val host = uri.host?.lowercase().orEmpty()
                val validHost = host == "discord.com" ||
                    host == "discordapp.com" ||
                    host == "canary.discord.com" ||
                    host == "ptb.discord.com"
                if (!uri.scheme.equals("https", ignoreCase = true) ||
                    !validHost ||
                    uri.userInfo != null ||
                    (uri.port != -1 && uri.port != 443) ||
                    uri.query != null ||
                    uri.fragment != null ||
                    !uri.path.orEmpty().matches(Regex("^/api/webhooks/[0-9]+/[A-Za-z0-9._-]+/?$"))
                ) return@execute

                conn = URL(uri.toASCIIString()).openConnection() as HttpURLConnection
                conn.requestMethod = "POST"
                conn.instanceFollowRedirects = false
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                conn.connectTimeout = 5000
                conn.readTimeout = 5000
                conn.doOutput = true
                val payload = JSONObject().apply {
                    put("content", text.take(1800))
                    put("allowed_mentions", JSONObject().put("parse", JSONArray()))
                }
                val body = payload.toString()
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                val code = conn.responseCode
                val stream = if (code in 200..299) conn.inputStream else conn.errorStream
                try {
                    stream?.use { s ->
                        val drain = ByteArray(1024)
                        while (s.read(drain) > 0) {
                            // Drain response body so HttpURLConnection releases cleanly.
                        }
                    }
                } catch (_: Exception) {
                }
            } catch (e: Exception) {
                Log.w(TAG, "Webhook notification failed", e)
            } finally {
                conn?.disconnect()
            }
        }
    }
}
