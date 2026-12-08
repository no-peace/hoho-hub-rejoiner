package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.util.Log
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.core.app.NotificationCompat

/**
 * Watches configured Roblox packages for disconnect / error UI and
 * clicks Reconnect or falls back to deep-link rejoin.
 */
class RejoinAccessibilityService : AccessibilityService() {

    companion object {
        private const val TAG = "HohoA11y"
        private const val NOTIF_ID = 4201
        private const val CHANNEL_ID = "rejoiner_monitor"

        // Tight set — avoid common UI words that cause false positives
        private val BAD_TEXT = listOf(
            "disconnected",
            "connection lost",
            "lost connection",
            "error 277",
            "error 279",
            "error 268",
            "roblox has stopped",
            "left the game",
            "kicked from",
            "network error",
            "unable to connect",
            "failed to connect"
        )

        // Only recovery actions — never generic OK/Play/Join
        private val CLICK_LABELS = listOf(
            "reconnect",
            "retry",
            "try again"
        )

        @Volatile var instance: RejoinAccessibilityService? = null
    }

    private var lastScanMs = 0L
    private var consecutiveBad = 0

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        startAsForeground()
        Log.i(TAG, "Accessibility service connected")
    }

    override fun onDestroy() {
        instance = null
        super.onDestroy()
    }

    override fun onInterrupt() {}

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val cfg = ConfigStore.load(this)
        if (!cfg.enabled) return

        val pkg = event.packageName?.toString() ?: return
        if (pkg != cfg.packageName) return

        val type = event.eventType
        if (type != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            type != AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
        ) return

        val now = System.currentTimeMillis()
        if (now - lastScanMs < 900) return
        lastScanMs = now

        if (!RejoinEngine.canRejoinNow()) return

        val root = rootInActiveWindow ?: return
        try {
            val screenText = collectText(root).lowercase()
            val looksBad = BAD_TEXT.any { screenText.contains(it) }

            if (!looksBad) {
                consecutiveBad = 0
                return
            }

            consecutiveBad++
            if (consecutiveBad < 2) return

            Log.i(TAG, "Bad UI detected on $pkg – attempting recover")

            val clicked = clickByLabels(root, CLICK_LABELS)
            if (clicked) {
                consecutiveBad = 0
                RejoinEngine.markRejoin()
                RejoinEngine.notifyWebhook(
                    cfg.webhookUrl,
                    "Clicked reconnect UI for ${cfg.packageName}"
                )
                return
            }

            consecutiveBad = 0
            RejoinEngine.launchDeeplink(this, cfg)
        } finally {
            try {
                root.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private fun collectText(node: AccessibilityNodeInfo?, depth: Int = 0): String {
        if (node == null || depth > 16) return ""
        val sb = StringBuilder()
        node.text?.let { sb.append(it).append(' ') }
        node.contentDescription?.let { sb.append(it).append(' ') }
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            sb.append(collectText(child, depth + 1))
            try {
                child.recycle()
            } catch (_: Exception) {
            }
        }
        return sb.toString()
    }

    private fun clickByLabels(root: AccessibilityNodeInfo, labels: List<String>): Boolean {
        for (label in labels) {
            val nodes = root.findAccessibilityNodeInfosByText(label) ?: continue
            for (n in nodes) {
                var target: AccessibilityNodeInfo? = n
                var hops = 0
                while (target != null && hops < 6) {
                    if (target.isClickable) {
                        val ok = target.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                        if (ok) {
                            Log.i(TAG, "Clicked node with label: $label")
                            return true
                        }
                    }
                    target = target.parent
                    hops++
                }
            }
        }
        return false
    }

    private fun startAsForeground() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val nm = getSystemService(NotificationManager::class.java)
                val ch = NotificationChannel(
                    CHANNEL_ID,
                    getString(R.string.notification_channel),
                    NotificationManager.IMPORTANCE_LOW
                )
                nm.createNotificationChannel(ch)
            }
            val pi = PendingIntent.getActivity(
                this, 0,
                Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE
            )
            val notif: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
                .setContentTitle(getString(R.string.notification_title))
                .setContentText(getString(R.string.notification_text))
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentIntent(pi)
                .setOngoing(true)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .build()
            startForeground(NOTIF_ID, notif)
        } catch (e: Exception) {
            // AccessibilityService may already be kept alive by the system
            Log.w(TAG, "startForeground skipped: $e")
        }
    }
}
