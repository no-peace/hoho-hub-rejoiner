package com.hohohub.rejoiner

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

object RejoinEngine {
    private const val TAG = "HohoRejoin"
    @Volatile private var lastRejoinMs: Long = 0L
    private const val COOLDOWN_MS = 12_000L

    fun canRejoinNow(): Boolean {
        return System.currentTimeMillis() - lastRejoinMs >= COOLDOWN_MS
    }

    fun markRejoin() {
        lastRejoinMs = System.currentTimeMillis()
    }

    fun launchDeeplink(ctx: Context, cfg: RejoinConfig): Boolean {
        return try {
            if (cfg.useRoot && RootHelper.hasRoot()) {
                // No Thread.sleep on UI / a11y thread — force-stop is enough
                RootHelper.forceStop(cfg.packageName)
            }
            val link = ConfigStore.buildDeeplink(cfg)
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
            markRejoin()
            notifyWebhook(cfg.webhookUrl, "Rejoin launched for ${cfg.packageName}")
            true
        } catch (e: Exception) {
            Log.e(TAG, "launch failed", e)
            false
        }
    }

    fun notifyWebhook(url: String, text: String) {
        if (url.isBlank() || !url.startsWith("http")) return
        thread {
            try {
                val conn = URL(url).openConnection() as HttpURLConnection
                conn.requestMethod = "POST"
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                conn.doOutput = true
                conn.connectTimeout = 6000
                conn.readTimeout = 6000
                val safe = text
                    .replace("\\", "\\\\")
                    .replace("\"", "\\\"")
                    .replace("\n", "\\n")
                    .replace("\r", "")
                    .take(1800)
                val body = "{"content":"$safe"}"
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                conn.responseCode
                conn.disconnect()
            } catch (_: Exception) {
            }
        }
    }
}
