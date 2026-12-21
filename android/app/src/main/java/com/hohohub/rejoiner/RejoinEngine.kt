package com.hohohub.rejoiner

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

object RejoinEngine {
    private const val TAG = "HohoRejoin"
    @Volatile private var lastRejoinMs: Long = 0L
    private const val DEFAULT_COOLDOWN_SECONDS = 10

    fun canRejoinNow(cooldownSeconds: Int = DEFAULT_COOLDOWN_SECONDS): Boolean =
        System.currentTimeMillis() - lastRejoinMs >= cooldownSeconds.coerceIn(3, 120) * 1_000L

    fun markRejoin() {
        lastRejoinMs = System.currentTimeMillis()
    }

    /**
     * Safe to call from the main thread: root work is dispatched to IO and
     * Android activity launch is performed on Main.
     */
    suspend fun launchDeeplink(ctx: Context, cfg: RejoinConfig): Boolean {
        return try {
            ConfigStore.validate(cfg)
            if (cfg.useRoot) {
                val stopped = RootHelper.forceStop(cfg.packageName)
                if (!stopped) Log.i(TAG, "Root force-stop unavailable; continuing without it")
            }

            val link = ConfigStore.buildDeeplink(cfg)
            withContext(Dispatchers.Main) {
                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(link)).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    setPackage(cfg.packageName)
                }
                try {
                    ctx.startActivity(intent)
                } catch (_: Exception) {
                    val fallback = Intent(Intent.ACTION_VIEW, Uri.parse(link)).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    ctx.startActivity(fallback)
                }
            }
            markRejoin()
            notifyWebhook(cfg.webhookUrl, "Rejoin launch requested for ${cfg.packageName}")
            true
        } catch (e: Exception) {
            Log.e(TAG, "launch failed", e)
            false
        }
    }

    fun notifyWebhook(url: String, text: String) {
        if (url.isBlank()) return
        thread(name = "HohoWebhook") {
            var conn: HttpURLConnection? = null
            try {
                val safeUrl = URL(url)
                if (safeUrl.protocol != "https" ||
                    (safeUrl.host != "discord.com" && safeUrl.host != "discordapp.com") ||
                    !safeUrl.path.startsWith("/api/webhooks/")) return@thread

                conn = safeUrl.openConnection() as HttpURLConnection
                conn.requestMethod = "POST"
                conn.instanceFollowRedirects = false
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                conn.connectTimeout = 5000
                conn.readTimeout = 5000
                conn.doOutput = true
                val escaped = text
                    .replace("\\", "\\\\")
                    .replace("\"", "\\\"")
                    .replace("\n", "\\n")
                    .replace("\r", "\\r")
                    .take(1800)
                val body = "{\"content\":\"$escaped\"}"
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                conn.responseCode
            } catch (e: Exception) {
                Log.w(TAG, "Webhook notification failed", e)
            } finally {
                conn?.disconnect()
            }
        }
    }
}
