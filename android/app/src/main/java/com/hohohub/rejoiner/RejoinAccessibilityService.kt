package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Path
import android.os.Build
import android.os.PowerManager
import android.util.Log
import android.view.Display
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.coroutines.resume

/**
 * Watches configured Roblox packages for disconnect / error screens using two layers:
 *  1. Fast, throttled Accessibility tree checks (for native Android dialogs).
 *  2. Low-memory periodic on-device OCR via AccessibilityService.takeScreenshot()
 *     (for in-game Roblox modals rendered inside native SurfaceViews).
 */
class RejoinAccessibilityService : AccessibilityService() {

    companion object {
        private const val TAG = "HohoA11y"
        private const val NOTIF_ID = 4201
        private const val CHANNEL_ID = "rejoiner_monitor"
        private const val EVENT_THROTTLE_MS = 1_500L
        private const val OCR_INTERVAL_IDLE_MS = 15_000L
        private const val UI_INTERACTION_GRACE_MS = 12_000L
        private val SETUP_PACKAGES = setOf(
            "com.android.settings",
            "com.android.packageinstaller",
            "com.google.android.packageinstaller",
            "com.android.permissioncontroller",
            "com.google.android.permissioncontroller",
        )

        @Volatile var instance: RejoinAccessibilityService? = null
        @Volatile private var lastUiInteractionMs: Long = 0L

        fun noteUiInteraction() {
            lastUiInteractionMs = System.currentTimeMillis()
        }

        fun notifyMonitoringChanged(enabled: Boolean) {
            if (enabled) {
                lastUiInteractionMs = 0L
            }
            instance?.wakeMonitorLoop()
        }
    }

    private var lastScanMs = 0L
    private var consecutiveBad = 0
    private var consecutiveOcrBad = 0
    private var consecutiveAbsent = 0
    private var lastActionWasTap = false
    private var recoveryInProgress = false
    private var scanInProgress = false
    @Volatile private var activePackage: String? = null
    @Volatile private var activeDisplayId: Int = Display.DEFAULT_DISPLAY

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val wakeChannel = Channel<Unit>(Channel.CONFLATED)
    private var ocrLoopJob: Job? = null

    fun wakeMonitorLoop() {
        wakeChannel.trySend(Unit)
    }

    private suspend fun waitOrWake(delayMs: Long) {
        withTimeoutOrNull(delayMs) {
            wakeChannel.receive()
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        startAsForeground()
        startPeriodicOcrLoop()
        Log.i(TAG, "Accessibility service connected (tree + screen OCR active)")
    }

    override fun onDestroy() {
        instance = null
        ocrLoopJob?.cancel()
        ocrLoopJob = null
        wakeChannel.close()
        ScreenOcrHelper.release()
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onInterrupt() {}

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val pkg = event.packageName?.toString()
        if (!pkg.isNullOrBlank()) {
            activePackage = pkg
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                var activeWinRoot: AccessibilityNodeInfo? = null
                try {
                    activeWinRoot = rootInActiveWindow
                    val dId = activeWinRoot?.window?.displayId
                    if (dId != null && dId >= 0) {
                        activeDisplayId = dId
                    }
                } catch (_: Exception) {
                } finally {
                    try { activeWinRoot?.recycle() } catch (_: Exception) { }
                }
            }
        }

        val cfg = ConfigStore.load(this)
        if (!cfg.enabled) return
        if (pkg != cfg.packageName) return

        val type = event.eventType
        if (type != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            type != AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
        ) return

        val now = System.currentTimeMillis()
        if (now - lastScanMs < EVENT_THROTTLE_MS) return
        lastScanMs = now

        val requiredChecks = cfg.confirmChecks.coerceIn(1, 3)
        if (!RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds) || recoveryInProgress || scanInProgress) return
        val activeRoot = rootInActiveWindow ?: run {
            consecutiveBad = 0
            return
        }
        val snapshot = try {
            AccessibilityNodeInfo.obtain(activeRoot)
        } catch (e: Exception) {
            Log.d(TAG, "Could not snapshot active accessibility tree", e)
            null
        } finally {
            try { activeRoot.recycle() } catch (_: Exception) { }
        } ?: return

        scanInProgress = true
        val rules = ConfigStore.loadRules(this)
        serviceScope.launch(Dispatchers.Default) {
            var acquiredRecovery = false
            try {
                val screenText = collectText(snapshot).lowercase()
                val looksBad = screenText.isNotEmpty() && rules.badText.any { screenText.contains(it) }
                val shouldRecover = withContext(Dispatchers.Main.immediate) {
                    if (!looksBad) {
                        consecutiveBad = 0
                        false
                    } else {
                        consecutiveBad++
                        if (consecutiveBad >= requiredChecks &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)
                        ) {
                            recoveryInProgress = true
                            acquiredRecovery = true
                            consecutiveBad = 0
                            true
                        } else {
                            false
                        }
                    }
                }
                if (!shouldRecover) return@launch

                val currentConfig = ConfigStore.load(this@RejoinAccessibilityService)
                if (!currentConfig.enabled || currentConfig.packageName != pkg) return@launch

                Log.i(TAG, "Bad UI tree detected on $pkg - attempting recovery")
                val clicked = !currentConfig.useRoot && clickByLabels(snapshot, rules.clickLabels)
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
                try { snapshot.recycle() } catch (_: Exception) { }
                withContext(Dispatchers.Main.immediate) {
                    scanInProgress = false
                    if (acquiredRecovery) {
                        recoveryInProgress = false
                    }
                }
            }
        }
    }

    /**
     * Low-memory periodic screen OCR monitor. Only scans when monitoring is enabled
     * and the target Roblox package is visible; frees ML Kit native buffers when idle.
     */
    private fun startPeriodicOcrLoop() {
        ocrLoopJob?.cancel()
        ocrLoopJob = serviceScope.launch {
            waitOrWake(2_000L)
            while (isActive) {
                val cfg = ConfigStore.load(this@RejoinAccessibilityService)
                if (!cfg.enabled) {
                    consecutiveOcrBad = 0
                    consecutiveAbsent = 0
                    lastActionWasTap = false
                    ScreenOcrHelper.release()
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                if (!isScreenInteractive()) {
                    consecutiveOcrBad = 0
                    consecutiveAbsent = 0
                    ScreenOcrHelper.release()
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                val healthyDelayMs = cfg.ocrIntervalSeconds.coerceIn(3, 120) * 1_000L
                val suspectDelayMs = (healthyDelayMs / 2).coerceIn(2_000L, 8_000L)
                val absenceDelayMs = cfg.absenceCheckSeconds.coerceIn(2, 60) * 1_000L
                val requiredChecks = cfg.confirmChecks.coerceIn(1, 3)

                val robloxDisplay = findTargetDisplayId(cfg.packageName)
                if (robloxDisplay == null) {
                    consecutiveOcrBad = 0
                    lastActionWasTap = false
                    ScreenOcrHelper.release()

                    val withinUiGrace =
                        System.currentTimeMillis() - lastUiInteractionMs < UI_INTERACTION_GRACE_MS
                    if (withinUiGrace || isSetupPackageFocused()) {
                        consecutiveAbsent = 0
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    consecutiveAbsent++
                    Log.i(
                        TAG,
                        "Target ${cfg.packageName} not visible (absence check $consecutiveAbsent/$requiredChecks)"
                    )
                    if (consecutiveAbsent < requiredChecks) {
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    recoveryInProgress = true
                    consecutiveAbsent = 0
                    try {
                        val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                        if (latestCfg.enabled && !isSetupPackageFocused()) {
                            Log.i(
                                TAG,
                                "Target ${latestCfg.packageName} absent (check $requiredChecks/$requiredChecks) - relaunching"
                            )
                            val launched = RejoinEngine.launchDeeplink(
                                this@RejoinAccessibilityService,
                                latestCfg,
                            )
                            if (!launched) {
                                Log.w(TAG, "Automatic absence relaunch failed")
                            }
                        }
                    } catch (e: Exception) {
                        Log.w(TAG, "Absence relaunch error", e)
                    } finally {
                        recoveryInProgress = false
                    }
                    waitOrWake(healthyDelayMs)
                    continue
                }

                consecutiveAbsent = 0

                if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                val rules = ConfigStore.loadRules(this@RejoinAccessibilityService)
                val ocr = ScreenOcrHelper.scanScreen(
                    service = this@RejoinAccessibilityService,
                    displayId = robloxDisplay,
                    allowRootFallback = cfg.useRoot,
                )

                val matchedRule = ocr?.fullText?.let { text ->
                    rules.badText.firstOrNull { text.contains(it) }
                }

                if (matchedRule == null) {
                    consecutiveOcrBad = 0
                    lastActionWasTap = false
                    waitOrWake(healthyDelayMs)
                    continue
                }

                consecutiveOcrBad++
                Log.i(
                    TAG,
                    "Screen OCR detected '$matchedRule' on display=$robloxDisplay (check $consecutiveOcrBad/$requiredChecks)"
                )

                if (consecutiveOcrBad < requiredChecks) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                recoveryInProgress = true
                consecutiveOcrBad = 0
                try {
                    val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                    if (!latestCfg.enabled) continue

                    // On non-root, try tapping the OCR-located Reconnect/Retry button first.
                    // Prefer exact short button labels (<= 20 chars) so body sentences like
                    // "please check your internet connection and try again." are never tapped.
                    // If that didn't clear the popup on the previous cycle, or root mode is on,
                    // perform a full deeplink relaunch (with root force-stop if enabled).
                    val buttonBox = if (!latestCfg.useRoot && !lastActionWasTap) {
                        ocr.boxes.firstOrNull { box ->
                            box.text.length <= 20 &&
                                rules.clickLabels.any { label -> box.text == label }
                        } ?: ocr.boxes.firstOrNull { box ->
                            box.text.length <= 20 &&
                                rules.clickLabels.any { label -> box.text.contains(label) }
                        }
                    } else {
                        null
                    }

                    if (buttonBox != null) {
                        Log.i(
                            TAG,
                            "Tapping OCR button '${buttonBox.text}' at (${buttonBox.centerX.toInt()},${buttonBox.centerY.toInt()}) on display=$robloxDisplay"
                        )
                        val tapped = dispatchTapAt(buttonBox.centerX, buttonBox.centerY, robloxDisplay)
                        if (tapped) {
                            lastActionWasTap = true
                            RejoinEngine.markRejoin()
                            RejoinEngine.notifyWebhook(
                                latestCfg.webhookUrl,
                                "Detected '$matchedRule' via OCR and tapped '${buttonBox.text}' for ${latestCfg.packageName}"
                            )
                            waitOrWake(healthyDelayMs)
                            continue
                        }
                    }

                    lastActionWasTap = false
                    Log.i(TAG, "Screen OCR confirmed '$matchedRule' - launching rejoin for ${latestCfg.packageName}")
                    val launched = RejoinEngine.launchDeeplink(this@RejoinAccessibilityService, latestCfg)
                    if (!launched) {
                        Log.w(TAG, "Automatic OCR rejoin launch failed")
                    }
                } catch (e: Exception) {
                    Log.w(TAG, "OCR recovery error", e)
                } finally {
                    recoveryInProgress = false
                }

                waitOrWake(healthyDelayMs)
            }
        }
    }

    /**
     * Locates the Android display currently hosting [targetPackage].
     * Supports multi-display environments (such as MuMu Player 15) as well as standard phones.
     */
    private fun findTargetDisplayId(targetPackage: String): Int? {
        var sawAnyWindow = false
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = windowsOnAllDisplays
                for (i in 0 until perDisplay.size()) {
                    val displayId = perDisplay.keyAt(i)
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        sawAnyWindow = true
                        val root = try { win.root } catch (_: Exception) { null }
                        val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                        try { root?.recycle() } catch (_: Exception) { }
                        if (pkg == targetPackage) {
                            activePackage = targetPackage
                            activeDisplayId = displayId
                            return displayId
                        }
                    }
                }
            } else {
                for (win in windows) {
                    sawAnyWindow = true
                    val root = try { win.root } catch (_: Exception) { null }
                    val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                    try { root?.recycle() } catch (_: Exception) { }
                    if (pkg == targetPackage) {
                        activePackage = targetPackage
                        return Display.DEFAULT_DISPLAY
                    }
                }
            }
            if (sawAnyWindow) {
                if (activePackage == targetPackage) {
                    activePackage = null
                }
                return null
            }
        } catch (e: Exception) {
            Log.d(TAG, "Window inspection fallback", e)
        }
        return if (activePackage == targetPackage) activeDisplayId else null
    }

    private fun isSetupPackageFocused(): Boolean {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = windowsOnAllDisplays
                for (i in 0 until perDisplay.size()) {
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        if (!win.isFocused) continue
                        val root = try { win.root } catch (_: Exception) { null }
                        val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                        try { root?.recycle() } catch (_: Exception) { }
                        if (pkg != null && pkg in SETUP_PACKAGES) return true
                    }
                }
            } else {
                for (win in windows) {
                    if (!win.isFocused) continue
                    val root = try { win.root } catch (_: Exception) { null }
                    val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                    try { root?.recycle() } catch (_: Exception) { }
                    if (pkg != null && pkg in SETUP_PACKAGES) return true
                }
            }
        } catch (_: Exception) {
        }
        return activePackage in SETUP_PACKAGES
    }

    private fun isScreenInteractive(): Boolean {
        return try {
            val pm = getSystemService(PowerManager::class.java)
            pm?.isInteractive ?: true
        } catch (_: Exception) {
            true
        }
    }

    private suspend fun dispatchTapAt(x: Float, y: Float, displayId: Int): Boolean =
        withTimeoutOrNull(2_000L) {
            suspendCancellableCoroutine { cont ->
                try {
                    val path = Path().apply { moveTo(x, y) }
                    val stroke = GestureDescription.StrokeDescription(path, 0L, 60L)
                    val builder = GestureDescription.Builder().addStroke(stroke)
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                        builder.setDisplayId(displayId)
                    }
                    val dispatched = dispatchGesture(
                        builder.build(),
                        object : GestureResultCallback() {
                            override fun onCompleted(gestureDescription: GestureDescription?) {
                                if (cont.isActive) cont.resume(true)
                            }

                            override fun onCancelled(gestureDescription: GestureDescription?) {
                                if (cont.isActive) cont.resume(false)
                            }
                        },
                        null
                    )
                    if (!dispatched && cont.isActive) {
                        cont.resume(false)
                    }
                } catch (e: Exception) {
                    Log.d(TAG, "dispatchGesture failed", e)
                    if (cont.isActive) cont.resume(false)
                }
            }
        } ?: false

    private fun collectText(
        node: AccessibilityNodeInfo?,
        depth: Int = 0,
        budget: IntArray = intArrayOf(0)
    ): String {
        if (node == null || depth > 10 || budget[0] >= 150) return ""
        budget[0]++
        val sb = StringBuilder()
        try {
            node.text?.let { sb.append(it).append(' ') }
            node.contentDescription?.let { sb.append(it).append(' ') }
            for (i in 0 until node.childCount) {
                if (budget[0] >= 150 || sb.length >= 3000) break
                val child = node.getChild(i) ?: continue
                try {
                    sb.append(collectText(child, depth + 1, budget))
                } catch (e: Exception) {
                    Log.d(TAG, "Accessibility node changed during text scan", e)
                } finally {
                    try { child.recycle() } catch (_: Exception) { }
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Accessibility tree unavailable", e)
        }
        return sb.toString().take(3000)
    }

    private fun clickByLabels(root: AccessibilityNodeInfo, labels: List<String>): Boolean {
        for (label in labels) {
            val variants = listOf(label, label.replaceFirstChar { it.uppercase() }, label.uppercase())
            for (v in variants) {
                val nodes = root.findAccessibilityNodeInfosByText(v) ?: continue
                for (n in nodes.take(30)) {
                    val clicked = try {
                        tryClickChain(n)
                    } catch (e: Exception) {
                        Log.d(TAG, "Accessibility search result became stale", e)
                        false
                    } finally {
                        try { n.recycle() } catch (_: Exception) { }
                    }
                    if (clicked) {
                        Log.i(TAG, "Clicked node with label: $v")
                        return true
                    }
                }
            }
        }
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
                ownedParent?.recycle()
                ownedParent = parent
                target = parent
                hops++
            }
            return false
        } finally {
            try { ownedParent?.recycle() } catch (_: Exception) { }
        }
    }

    private fun clickByTreeScan(
        node: AccessibilityNodeInfo?,
        labels: List<String>,
        depth: Int = 0,
        budget: IntArray = intArrayOf(0)
    ): Boolean {
        if (node == null || depth > 10 || budget[0] >= 150) return false
        budget[0]++
        return try {
            val t = (node.text?.toString() ?: "") + " " +
                (node.contentDescription?.toString() ?: "")
            val low = t.lowercase()
            if (node.isClickable && labels.any { low.contains(it) }) {
                if (node.performAction(AccessibilityNodeInfo.ACTION_CLICK)) return true
            }
            for (i in 0 until node.childCount) {
                if (budget[0] >= 150) break
                val child = node.getChild(i) ?: continue
                val clicked = try {
                    clickByTreeScan(child, labels, depth + 1, budget)
                } catch (e: Exception) {
                    Log.d(TAG, "Accessibility tree changed during click scan", e)
                    false
                } finally {
                    try { child.recycle() } catch (_: Exception) { }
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
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(
                    NOTIF_ID,
                    notif,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
                )
            } else {
                startForeground(NOTIF_ID, notif)
            }
        } catch (e: Exception) {
            Log.w(TAG, "startForeground skipped: $e")
        }
    }
}
