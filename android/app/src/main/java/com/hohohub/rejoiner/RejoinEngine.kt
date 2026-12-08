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
                RootHelper.forceStop(cfg.packageName)
                Thread.sleep(800)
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
                conn.setRequestProperty("Content-Type", "application/json")
                conn.doOutput = true
                conn.connectTimeout = 6000
                conn.readTimeout = 6000
                val body = "{"content":"${text.replace("\"", "'").take(1800)}"}"
                conn.outputStream.use { it.write(body.toByteArray()) }
                conn.responseCode
                conn.disconnect()
            } catch (_: Exception) {
            }
        }
    }
}
