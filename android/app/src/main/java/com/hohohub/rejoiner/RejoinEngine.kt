package com.hohohub.rejoiner

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ThreadFactory
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit

object RejoinEngine {
    private const val TAG = "HohoRejoin"
    @Volatile private var lastRejoinMs: Long = 0L
    private const val COOLDOWN_MS = 12_000L

    private val webhookExecutor = ThreadPoolExecutor(
        1,
        1,
        0L,
        TimeUnit.MILLISECONDS,
        ArrayBlockingQueue(16),
        ThreadFactory { runnable ->
            Thread(runnable, "HohoWebhook").apply { isDaemon = true }
        },
        ThreadPoolExecutor.DiscardOldestPolicy(),
    )

    fun canRejoinNow(): Boolean =
        System.currentTimeMillis() - lastRejoinMs >= COOLDOWN_MS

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
        webhookExecutor.execute {
            var conn: HttpURLConnection? = null
            try {
                val safeUrl = URL(url)
                if (!safeUrl.protocol.equals("https", ignoreCase = true) ||
                    (safeUrl.host.lowercase() != "discord.com" &&
                        safeUrl.host.lowercase() != "discordapp.com") ||
                    safeUrl.userInfo != null ||
                    (safeUrl.port != -1 && safeUrl.port != 443) ||
                    !safeUrl.path.startsWith("/api/webhooks/")
                ) return@execute

                conn = safeUrl.openConnection() as HttpURLConnection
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
                if (code !in 200..299) {
                    Log.w(TAG, "Webhook notification returned HTTP $code")
                }
            } catch (e: Exception) {
                Log.w(TAG, "Webhook notification failed: ${e.javaClass.simpleName}")
            } finally {
                conn?.disconnect()
            }
        }
    }
}
