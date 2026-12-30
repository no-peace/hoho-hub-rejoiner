package com.hohohub.rejoiner

import android.app.ActivityOptions
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlin.math.ceil

object RejoinEngine {
    private const val TAG = "HohoRejoin"
    @Volatile private var lastRejoinMs: Long = 0L
    private val lastRejoinMsByPkg = ConcurrentHashMap<String, Long>()
    private const val DEFAULT_COOLDOWN_SECONDS = 10
    private val discordWebhookPathPattern = Regex("^/api/webhooks/[0-9]+/[A-Za-z0-9._-]+/?$")
    private val webhookExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "HohoWebhook").apply { isDaemon = true }
    }

    fun canRejoinNow(cooldownSeconds: Int = DEFAULT_COOLDOWN_SECONDS): Boolean =
        System.currentTimeMillis() - lastRejoinMs >= cooldownSeconds.coerceIn(3, 120) * 1_000L

    fun canRejoinNow(packageName: String, cooldownSeconds: Int = DEFAULT_COOLDOWN_SECONDS): Boolean {
        val last = lastRejoinMsByPkg[packageName] ?: 0L
        return System.currentTimeMillis() - last >= cooldownSeconds.coerceIn(3, 120) * 1_000L
    }

    fun millisSinceLastLaunch(): Long =
        if (lastRejoinMs <= 0L) Long.MAX_VALUE else (System.currentTimeMillis() - lastRejoinMs).coerceAtLeast(0L)

    fun millisSinceLastLaunch(packageName: String): Long {
        val last = lastRejoinMsByPkg[packageName] ?: 0L
        return if (last <= 0L) Long.MAX_VALUE else (System.currentTimeMillis() - last).coerceAtLeast(0L)
    }

    fun markRejoin(packageName: String? = null) {
        val now = System.currentTimeMillis()
        lastRejoinMs = now
        if (!packageName.isNullOrBlank()) {
            lastRejoinMsByPkg[packageName] = now
        }
    }

    fun supportsFreeformMultiWindow(ctx: Context): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return false
        if (ctx.packageManager.hasSystemFeature(PackageManager.FEATURE_FREEFORM_WINDOW_MANAGEMENT)) {
            return true
        }
        return try {
            Settings.Global.getInt(ctx.contentResolver, "enable_freeform_support", 0) == 1
        } catch (_: Exception) {
            false
        }
    }

    fun computeFreeformBounds(ctx: Context, index: Int, total: Int): Rect? {
        if (total <= 1 || !supportsFreeformMultiWindow(ctx)) return null
        val dm = ctx.resources.displayMetrics
        val screenW = dm.widthPixels
        val screenH = dm.heightPixels
        if (screenW < 600 || screenH < 400) return null

        val cols = when {
            total <= 2 -> 2
            total <= 4 -> 2
            else -> 3
        }
        val rows = ceil(total.toDouble() / cols.toDouble()).toInt().coerceAtLeast(1)
        val marginX = (screenW * 0.02f).toInt().coerceAtLeast(8)
        val topOffset = (screenH * 0.05f).toInt().coerceAtLeast(24)
        val bottomMargin = (screenH * 0.04f).toInt().coerceAtLeast(16)
        val usableW = (screenW - marginX * (cols + 1)).coerceAtLeast(cols * 200)
        val usableH = (screenH - topOffset - bottomMargin - marginX * (rows - 1)).coerceAtLeast(rows * 180)
        val cellW = usableW / cols
        val cellH = usableH / rows

        val safeIdx = index.coerceAtLeast(0) % (cols * rows)
        val col = safeIdx % cols
        val row = safeIdx / cols
        val left = marginX + col * (cellW + marginX)
        val top = topOffset + row * (cellH + marginX)
        return Rect(left, top, (left + cellW).coerceAtMost(screenW), (top + cellH).coerceAtMost(screenH))
    }

    /**
     * Safe to call from the main thread: validates config and launches the
     * target Roblox experience on Main.
     */
    suspend fun launchDeeplink(
        ctx: Context,
        cfg: RejoinConfig,
        clearTask: Boolean = false,
        webhookMessage: String? = null,
        launchBounds: Rect? = null,
    ): Boolean {
        return try {
            ConfigStore.validate(cfg)
            val link = ConfigStore.buildDeeplink(cfg)
            val pkg = cfg.packageName

            withContext(Dispatchers.Main) {
                val flags = if (clearTask) {
                    Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK
                } else {
                    Intent.FLAG_ACTIVITY_NEW_TASK
                }
                val uri = Uri.parse(link)
                val optionsBundle = if (launchBounds != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    try {
                        ActivityOptions.makeBasic().setLaunchBounds(launchBounds).toBundle()
                    } catch (_: Exception) {
                        null
                    }
                } else {
                    null
                }

                // Keep launches strictly scoped to the configured Roblox package so
                // a missing/broken clone never launches another account or a browser.
                val primary = Intent(Intent.ACTION_VIEW, uri).apply {
                    addFlags(flags)
                    setPackage(pkg)
                }
                try {
                    if (optionsBundle != null) {
                        ctx.startActivity(primary, optionsBundle)
                    } else {
                        ctx.startActivity(primary)
                    }
                } catch (first: Exception) {
                    // Cloned Roblox APKs (MT Manager / App Cloner / Noka) may strip implicit
                    // VIEW filters; retry with explicit ActivityProtocolLaunch components.
                    val fallbackComponents = buildList {
                        add(ComponentName(pkg, "com.roblox.client.ActivityProtocolLaunch"))
                        if (pkg != "com.roblox.client") {
                            add(ComponentName(pkg, "$pkg.ActivityProtocolLaunch"))
                        }
                    }
                    var launched = false
                    var lastErr: Exception = first
                    for (comp in fallbackComponents) {
                        val explicit = Intent(Intent.ACTION_VIEW, uri).apply {
                            addFlags(flags)
                            component = comp
                        }
                        try {
                            if (optionsBundle != null) {
                                ctx.startActivity(explicit, optionsBundle)
                            } else {
                                ctx.startActivity(explicit)
                            }
                            launched = true
                            break
                        } catch (e: Exception) {
                            lastErr = e
                        }
                    }
                    if (!launched) throw lastErr
                }
            }
            markRejoin(pkg)
            notifyWebhook(
                cfg.webhookUrl,
                webhookMessage ?: "Rejoin launch requested for ${cfg.packageName}"
            )
            true
        } catch (e: Exception) {
            markRejoin(cfg.packageName)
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
                    !discordWebhookPathPattern.matches(uri.path.orEmpty())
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
