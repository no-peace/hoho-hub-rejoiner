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
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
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

        private val DISCONNECT_PHRASES = listOf(
            "disconnected from this experience",
            "disconnected from the game",
            "lost connection to the game server",
            "lost connection to game server",
            "disconnected for being idle",
            "you were kicked from this experience",
            "you have been kicked from this experience",
            "unexpected client behavior",
            "roblox has stopped",
            "check your internet connection",
            "no internet connection",
            "network error",
            "unable to connect",
            "failed to connect",
        )

        private val DISCONNECT_CODE_PATTERN = Regex("""\berror(?:\s+code)?\s*:?\s*(277|279)\b""")
        private val IDLE_CODE_PATTERN = Regex("""\berror(?:\s+code)?\s*:?\s*278\b""")
        private val KICK_CODE_PATTERN = Regex("""\berror(?:\s+code)?\s*:?\s*268\b""")

        private val CLICK_LABELS = listOf(
            "reconnect",
            "retry",
            "try again"
        )

        @Volatile var instance: RejoinAccessibilityService? = null

        private fun isBadScreen(screenText: String): Boolean {
            if (DISCONNECT_PHRASES.any { screenText.contains(it) }) return true
            if (DISCONNECT_CODE_PATTERN.containsMatchIn(screenText) &&
                (screenText.contains("connection") || screenText.contains("disconnect") || screenText.contains("reconnect"))
            ) {
                return true
            }
            if (IDLE_CODE_PATTERN.containsMatchIn(screenText) &&
                (screenText.contains("idle") || screenText.contains("disconnected"))
            ) {
                return true
            }
            return KICK_CODE_PATTERN.containsMatchIn(screenText) &&
                (screenText.contains("kicked") || screenText.contains("unexpected client behavior"))
        }

        private fun safeRecycle(node: AccessibilityNodeInfo?) {
            if (node == null || Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) return
            try {
                @Suppress("DEPRECATION")
                node.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private var lastScanMs = 0L
    private var consecutiveBad = 0
    private var recoveryInProgress = false
    private var scanInProgress = false
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        startAsForeground()
        Log.i(TAG, "Accessibility service connected")
    }

    override fun onDestroy() {
        instance = null
        serviceScope.cancel()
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

        // Keep the AccessibilityService callback short. Copy the active root and
        // do bounded tree traversal/click work on a worker dispatcher.
        if (!RejoinEngine.canRejoinNow() || recoveryInProgress || scanInProgress) return
        val activeRoot = rootInActiveWindow ?: run {
            consecutiveBad = 0
            return
        }
        val snapshot = try {
            @Suppress("DEPRECATION")
            AccessibilityNodeInfo.obtain(activeRoot)
        } catch (e: Exception) {
            Log.d(TAG, "Could not snapshot active accessibility tree", e)
            null
        } finally {
            safeRecycle(activeRoot)
        } ?: return

        scanInProgress = true
        serviceScope.launch(Dispatchers.Default) {
            try {
                val screenText = collectText(snapshot).lowercase()
                val looksBad = isBadScreen(screenText)
                val shouldRecover = withContext(Dispatchers.Main.immediate) {
                    if (!looksBad) {
                        consecutiveBad = 0
                        false
                    } else {
                        consecutiveBad++
                        if (consecutiveBad >= 2 &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow()
                        ) {
                            recoveryInProgress = true
                            consecutiveBad = 0
                            true
                        } else {
                            false
                        }
                    }
                }
                if (!shouldRecover) return@launch

                val currentConfig = ConfigStore.load(this@RejoinAccessibilityService)
                if (!currentConfig.enabled || currentConfig.packageName != pkg) {
                    Log.i(TAG, "Monitoring was disabled or target changed before recovery")
                    return@launch
                }

                Log.i(TAG, "Bad UI detected on $pkg – attempting recover")
                val clicked = clickByLabels(snapshot, CLICK_LABELS)
                if (clicked) {
                    withContext(Dispatchers.Main.immediate) {
                        RejoinEngine.markRejoin()
                        RejoinEngine.notifyWebhook(
                            currentConfig.webhookUrl,
                            "Clicked reconnect UI for ${currentConfig.packageName}"
                        )
                    }
                    return@launch
                }

                val latestConfig = ConfigStore.load(this@RejoinAccessibilityService)
                if (!latestConfig.enabled || latestConfig.packageName != pkg) return@launch
                val launched = RejoinEngine.launchDeeplink(this@RejoinAccessibilityService, latestConfig)
                if (!launched) Log.w(TAG, "Automatic rejoin request failed")
            } catch (e: Exception) {
                Log.w(TAG, "Accessibility recovery task failed", e)
            } finally {
                safeRecycle(snapshot)
                withContext(Dispatchers.Main.immediate) {
                    scanInProgress = false
                    recoveryInProgress = false
                }
            }
        }
    }

    /**
     * Bound accessibility traversal. Some games expose very large or rapidly
     * changing trees; a hard node/text budget prevents one event from monopolizing
     * the service callback.
     */
    private fun collectText(
        node: AccessibilityNodeInfo?,
        depth: Int = 0,
        budget: IntArray = intArrayOf(0)
    ): String {
        if (node == null || depth > 12 || budget[0] >= 250) return ""
        budget[0]++
        val sb = StringBuilder()
        try {
            node.text?.let { sb.append(it).append(' ') }
            node.contentDescription?.let { sb.append(it).append(' ') }
            for (i in 0 until node.childCount) {
                if (budget[0] >= 250 || sb.length >= 4000) break
                val child = node.getChild(i) ?: continue
                try {
                    sb.append(collectText(child, depth + 1, budget))
                } catch (e: Exception) {
                    Log.d(TAG, "Accessibility node changed during text scan", e)
                } finally {
                    safeRecycle(child)
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Accessibility tree unavailable", e)
        }
        return sb.toString().take(4000)
    }

    /** Case-insensitive label match + walk up to clickable parent. */
    private fun clickByLabels(root: AccessibilityNodeInfo, labels: List<String>): Boolean {
        for (label in labels) {
            // API search is often case-sensitive; try both forms
            val variants = listOf(label, label.replaceFirstChar { it.uppercase() }, label.uppercase())
            for (v in variants) {
                val nodes = root.findAccessibilityNodeInfosByText(v) ?: continue
                var clickedMatch = false
                try {
                    for (i in 0 until nodes.size.coerceAtMost(50)) {
                        val n = nodes[i] ?: continue
                        val clicked = try {
                            tryClickChain(n)
                        } catch (e: Exception) {
                            Log.d(TAG, "Accessibility search result became stale", e)
                            false
                        }
                        if (clicked) {
                            Log.i(TAG, "Clicked node with label: $v")
                            clickedMatch = true
                            break
                        }
                    }
                } finally {
                    for (n in nodes) {
                        safeRecycle(n)
                    }
                }
                if (clickedMatch) return true
            }
        }
        // Fallback: walk tree for clickable nodes whose text matches ignore-case
        return clickByTreeScan(root, labels)
    }

    private fun tryClickChain(node: AccessibilityNodeInfo): Boolean {
        var target: AccessibilityNodeInfo? = node
        var ownedParent: AccessibilityNodeInfo? = null
        var hops = 0
        try {
            while (target != null && hops < 6) {
                if (target.isClickable &&
                    target.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                ) return true
                val parent = target.parent
                safeRecycle(ownedParent)
                ownedParent = parent
                target = parent
                hops++
            }
            return false
        } finally {
            safeRecycle(ownedParent)
        }
    }

    private fun clickByTreeScan(
        node: AccessibilityNodeInfo?,
        labels: List<String>,
        depth: Int = 0,
        budget: IntArray = intArrayOf(0)
    ): Boolean {
        if (node == null || depth > 12 || budget[0] >= 250) return false
        budget[0]++
        return try {
            val t = (node.text?.toString() ?: "") + " " +
                (node.contentDescription?.toString() ?: "")
            val low = t.lowercase()
            if (node.isClickable && labels.any { low.contains(it) }) {
                if (node.performAction(AccessibilityNodeInfo.ACTION_CLICK)) return true
            }
            for (i in 0 until node.childCount) {
                if (budget[0] >= 250) break
                val child = node.getChild(i) ?: continue
                val clicked = try {
                    clickByTreeScan(child, labels, depth + 1, budget)
                } catch (e: Exception) {
                    Log.d(TAG, "Accessibility tree changed during click scan", e)
                    false
                } finally {
                    safeRecycle(child)
                }
                if (clicked) return true
            }
            false
        } catch (e: Exception) {
            Log.d(TAG, "Accessibility node became stale", e)
            false
        }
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
            Log.w(TAG, "startForeground skipped: $e")
        }
    }
}
