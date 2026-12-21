package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Path
import android.graphics.Rect
import android.os.Build
import android.os.PowerManager
import android.util.Log
import android.view.Display
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.coroutines.resume

/**
 * Watches configured Roblox packages for disconnect / error screens and crashes:
 *  1. Fast, throttled Accessibility tree checks (for native Android dialogs).
 *  2. Low-memory periodic on-device OCR (window-scoped when Roblox is in a floating
 *     window so other apps and our status HUD are never scanned).
 *  3. Event-driven wake-up when Roblox leaves the screen for fast crash relaunch.
 *  4. Clean foreground notification + draggable floating status HUD shown ONLY
 *     while monitoring is enabled (immediately removed on Stop).
 */
class RejoinAccessibilityService : AccessibilityService() {

    private data class TargetWindowInfo(
        val displayId: Int,
        val windowId: Int,
        val bounds: Rect,
        val isFloating: Boolean,
        val isFocused: Boolean,
    )

    companion object {
        private const val TAG = "HohoA11y"
        private const val NOTIF_ID = 4201
        private const val CHANNEL_ID = "rejoiner_monitor"
        private const val EVENT_THROTTLE_MS = 1_500L
        private const val OCR_INTERVAL_IDLE_MS = 15_000L
        private const val FLOATING_TRANSITION_SETTLE_MS = 1_500L
        private const val USER_EDIT_GRACE_MS = 6_000L
        private val SETUP_PACKAGES = setOf(
            "com.android.settings",
            "com.android.packageinstaller",
            "com.google.android.packageinstaller",
            "com.android.permissioncontroller",
            "com.google.android.permissioncontroller",
        )

        @Volatile var instance: RejoinAccessibilityService? = null
        @Volatile var onExternalStateChanged: ((Boolean, String?) -> Unit)? = null
        @Volatile private var lastUserEditMs: Long = 0L

        fun noteUserEditing() {
            lastUserEditMs = System.currentTimeMillis()
        }

        fun notifyMonitoringChanged(enabled: Boolean, reason: String? = null) {
            if (enabled) {
                lastUserEditMs = 0L
            }
            val svc = instance ?: return
            svc.syncMonitorUiState(enabled, reason)
            svc.wakeMonitorLoop()
        }

        fun notifyHudEvent(message: String, recovering: Boolean = false) {
            val svc = instance ?: return
            val state = if (recovering) {
                StatusOverlayManager.State.RECOVERING
            } else {
                StatusOverlayManager.State.STARTING
            }
            svc.reportStatus(state, message)
        }

        /**
         * Stops monitoring immediately from the Floating Status HUD or the
         * foreground notification's Stop button.
         */
        fun stopMonitoringFromExternal(context: Context) {
            val appCtx = context.applicationContext
            Log.i(TAG, "Monitoring stopped externally (HUD or notification)")
            ConfigStore.setEnabled(appCtx, false)
            instance?.syncMonitorUiState(enabled = false, reason = "Stopped")
            instance?.wakeMonitorLoop()
            onExternalStateChanged?.invoke(false, "Monitoring stopped")
        }
    }

    private var lastScanMs = 0L
    private var consecutiveBad = 0
    private var consecutiveOcrBad = 0
    private var consecutiveAbsent = 0
    private var lastActionWasTap = false
    private var recoveryInProgress = false
    private var scanInProgress = false
    private var foregroundActive = false
    @Volatile private var wasTargetVisible = false
    @Volatile private var lastFloatingBounds: Rect? = null
    @Volatile private var activePackage: String? = null
    @Volatile private var activeDisplayId: Int = Display.DEFAULT_DISPLAY

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val wakeChannel = Channel<Unit>(Channel.CONFLATED)
    private var ocrLoopJob: Job? = null
    private var statusOverlay: StatusOverlayManager? = null
    private var lastReportedSummary: String? = null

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
        statusOverlay = StatusOverlayManager(this) {
            stopMonitoringFromExternal(this)
        }
        val cfg = ConfigStore.load(this)
        syncMonitorUiState(cfg.enabled, if (cfg.enabled) "Monitoring active" else null)
        startPeriodicOcrLoop()
        Log.i(TAG, "Accessibility service connected (enabled=${cfg.enabled})")
    }

    override fun onDestroy() {
        instance = null
        ocrLoopJob?.cancel()
        ocrLoopJob = null
        wakeChannel.close()
        statusOverlay?.hide()
        statusOverlay = null
        stopForegroundNotification()
        ScreenOcrHelper.release()
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onInterrupt() {}

    private fun syncMonitorUiState(enabled: Boolean, reason: String? = null) {
        serviceScope.launch {
            if (enabled) {
                val cfg = ConfigStore.load(this@RejoinAccessibilityService)
                val initialText = reason ?: "Monitoring started"
                startOrUpdateForegroundNotification(initialText)
                if (cfg.showOverlay) {
                    statusOverlay?.show(initialText)
                    statusOverlay?.update(StatusOverlayManager.State.STARTING, initialText)
                } else {
                    statusOverlay?.hide()
                }
            } else {
                wasTargetVisible = false
                consecutiveBad = 0
                consecutiveOcrBad = 0
                consecutiveAbsent = 0
                lastActionWasTap = false
                lastReportedSummary = null
                ScreenOcrHelper.release()
                statusOverlay?.hide()
                stopForegroundNotification()
            }
        }
    }

    private fun reportStatus(state: StatusOverlayManager.State, hudText: String) {
        val cfg = ConfigStore.load(this)
        if (!cfg.enabled) return
        if (cfg.showOverlay) {
            statusOverlay?.show()
            statusOverlay?.update(state, hudText)
        } else {
            statusOverlay?.hide()
        }
        if (hudText != lastReportedSummary) {
            lastReportedSummary = hudText
            startOrUpdateForegroundNotification(hudText)
        }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val pkg = event.packageName?.toString()
        val type = event.eventType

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

        // Fast event-driven wake-up when the foreground window changes away from Roblox
        // (for example, Roblox closed or crashed to Home or back to Hoho Rejoiner).
        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            !pkg.isNullOrBlank() &&
            pkg != cfg.packageName &&
            wasTargetVisible &&
            !isPausedForSetupOrEdit()
        ) {
            wakeMonitorLoop()
            return
        }

        if (pkg != cfg.packageName) return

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
                withContext(Dispatchers.Main.immediate) {
                    reportStatus(StatusOverlayManager.State.RECOVERING, "Dialog found -> tapping btn")
                }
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
                withContext(Dispatchers.Main.immediate) {
                    reportStatus(StatusOverlayManager.State.RECOVERING, "Dialog found -> relaunching")
                }
                val launched = RejoinEngine.launchDeeplink(
                    this@RejoinAccessibilityService,
                    latestConfig,
                    launchBounds = lastFloatingBounds,
                )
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
     * Low-memory periodic screen OCR & crash monitor.
     * Supports both fullscreen Roblox and floating/pop-up Roblox windows while
     * the user continues using other apps.
     */
    private fun startPeriodicOcrLoop() {
        ocrLoopJob?.cancel()
        ocrLoopJob = serviceScope.launch {
            waitOrWake(1_500L)
            while (isActive) {
                val cfg = ConfigStore.load(this@RejoinAccessibilityService)
                if (!cfg.enabled) {
                    wasTargetVisible = false
                    consecutiveOcrBad = 0
                    consecutiveAbsent = 0
                    lastActionWasTap = false
                    ScreenOcrHelper.release()
                    statusOverlay?.hide()
                    stopForegroundNotification()
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                // Keep foreground notification & overlay in sync with live settings.
                if (!foregroundActive) {
                    startOrUpdateForegroundNotification("Watching Roblox…")
                }
                if (cfg.showOverlay) {
                    statusOverlay?.show()
                } else {
                    statusOverlay?.hide()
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

                val targetWin = findTargetWindow(cfg.packageName)
                if (targetWin == null) {
                    val justDisappeared = wasTargetVisible
                    wasTargetVisible = false
                    consecutiveOcrBad = 0
                    lastActionWasTap = false
                    ScreenOcrHelper.release()

                    // Do not yank the user away while they are inside Android Settings
                    // or actively touching Hoho Rejoiner to edit settings.
                    if (isPausedForSetupOrEdit()) {
                        consecutiveAbsent = 0
                        reportStatus(StatusOverlayManager.State.WAITING, "Paused while in settings")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    // Brief settle pause when Roblox just left the screen so switching
                    // Roblox into a floating window doesn't trigger a false relaunch.
                    if (justDisappeared) {
                        delay(FLOATING_TRANSITION_SETTLE_MS)
                        val recheckWin = findTargetWindow(cfg.packageName)
                        if (recheckWin != null) {
                            wasTargetVisible = true
                            continue
                        }
                    }

                    if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                        reportStatus(StatusOverlayManager.State.WAITING, "Cooldown active…")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    consecutiveAbsent++
                    Log.i(
                        TAG,
                        "Target ${cfg.packageName} not visible (absence check $consecutiveAbsent/$requiredChecks)"
                    )
                    if (consecutiveAbsent < requiredChecks) {
                        reportStatus(
                            StatusOverlayManager.State.WAITING,
                            "Roblox closed ($consecutiveAbsent/$requiredChecks)",
                        )
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    recoveryInProgress = true
                    consecutiveAbsent = 0
                    try {
                        val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                        if (latestCfg.enabled && !isPausedForSetupOrEdit()) {
                            val boundsToUse = lastFloatingBounds
                            val modeTag = if (boundsToUse != null || latestCfg.keepFloatingWindow) {
                                "floating"
                            } else {
                                "normal"
                            }
                            Log.i(
                                TAG,
                                "Target ${latestCfg.packageName} absent (check $requiredChecks/$requiredChecks) - relaunching ($modeTag)"
                            )
                            reportStatus(
                                StatusOverlayManager.State.RECOVERING,
                                "Roblox closed -> relaunching",
                            )
                            val launched = RejoinEngine.launchDeeplink(
                                this@RejoinAccessibilityService,
                                latestCfg,
                                launchBounds = boundsToUse,
                            )
                            if (!launched) {
                                Log.w(TAG, "Automatic absence relaunch failed")
                                reportStatus(
                                    StatusOverlayManager.State.ISSUE,
                                    "Launch blocked (allow overlay)",
                                )
                            }
                        }
                    } catch (e: Exception) {
                        Log.w(TAG, "Absence relaunch error", e)
                    } finally {
                        recoveryInProgress = false
                    }
                    waitOrWake((cfg.rejoinCooldownSeconds * 1_000L).coerceAtLeast(6_000L))
                    continue
                }

                // Target Roblox window is visible (fullscreen OR floating window!).
                wasTargetVisible = true
                consecutiveAbsent = 0
                if (targetWin.isFloating) {
                    lastFloatingBounds = Rect(targetWin.bounds)
                } else {
                    lastFloatingBounds = null
                }

                if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                val rules = ConfigStore.loadRules(this@RejoinAccessibilityService)
                val ocr = ScreenOcrHelper.scanScreen(
                    service = this@RejoinAccessibilityService,
                    displayId = targetWin.displayId,
                    allowRootFallback = cfg.useRoot,
                    windowId = targetWin.windowId,
                    windowBounds = targetWin.bounds,
                    isFloating = targetWin.isFloating,
                )

                val matchedRule = ocr?.fullText?.let { text ->
                    rules.badText.firstOrNull { text.contains(it) }
                }

                if (matchedRule == null) {
                    consecutiveOcrBad = 0
                    lastActionWasTap = false
                    if (targetWin.isFloating) {
                        reportStatus(StatusOverlayManager.State.FLOATING, "Roblox floating · OK")
                    } else {
                        reportStatus(StatusOverlayManager.State.RUNNING, "Roblox running · OK")
                    }
                    waitOrWake(healthyDelayMs)
                    continue
                }

                consecutiveOcrBad++
                Log.i(
                    TAG,
                    "Screen OCR detected '$matchedRule' on display=${targetWin.displayId} floating=${targetWin.isFloating} (check $consecutiveOcrBad/$requiredChecks)"
                )

                if (consecutiveOcrBad < requiredChecks) {
                    reportStatus(
                        StatusOverlayManager.State.RECOVERING,
                        "Popup check $consecutiveOcrBad/$requiredChecks…",
                    )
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

                    // On non-root, tap the OCR-located button inside Roblox's window first.
                    // Prefer exact short button labels (<= 20 chars) so body sentences are never tapped.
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
                            "Tapping OCR button '${buttonBox.text}' at (${buttonBox.centerX.toInt()},${buttonBox.centerY.toInt()}) on display=${targetWin.displayId} floating=${targetWin.isFloating}"
                        )
                        reportStatus(
                            StatusOverlayManager.State.RECOVERING,
                            "Popup -> tapping button",
                        )
                        val tapped = dispatchTapAt(
                            buttonBox.centerX,
                            buttonBox.centerY,
                            targetWin.displayId,
                        )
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
                    Log.i(
                        TAG,
                        "Screen OCR confirmed '$matchedRule' - launching rejoin for ${latestCfg.packageName}"
                    )
                    reportStatus(
                        StatusOverlayManager.State.RECOVERING,
                        "Popup -> relaunching game",
                    )
                    val launched = RejoinEngine.launchDeeplink(
                        this@RejoinAccessibilityService,
                        latestCfg,
                        launchBounds = lastFloatingBounds,
                    )
                    if (!launched) {
                        Log.w(TAG, "Automatic OCR rejoin launch failed")
                        reportStatus(
                            StatusOverlayManager.State.ISSUE,
                            "Relaunch blocked (allow overlay)",
                        )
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
     * Locates the visible application window hosting [targetPackage] across all displays,
     * including floating / pop-up windows while another app has focus.
     * Filters out non-application and tiny/zero-size zombie windows.
     */
    private fun findTargetWindow(targetPackage: String): TargetWindowInfo? {
        val dm = resources.displayMetrics
        val screenW = dm.widthPixels.coerceAtLeast(320)
        val screenH = dm.heightPixels.coerceAtLeast(480)
        var sawAnyWindow = false

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = windowsOnAllDisplays
                for (i in 0 until perDisplay.size()) {
                    val displayId = perDisplay.keyAt(i)
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        sawAnyWindow = true
                        if (win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                        val root = try { win.root } catch (_: Exception) { null }
                        val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                        try { root?.recycle() } catch (_: Exception) { }
                        if (pkg != targetPackage) continue

                        val bounds = Rect()
                        win.getBoundsInScreen(bounds)
                        if (bounds.width() < 50 || bounds.height() < 50) continue

                        val isFloating = isWindowFloating(bounds, screenW, screenH, displayId)
                        activePackage = targetPackage
                        activeDisplayId = displayId
                        return TargetWindowInfo(
                            displayId = displayId,
                            windowId = win.id,
                            bounds = bounds,
                            isFloating = isFloating,
                            isFocused = win.isFocused,
                        )
                    }
                }
            } else {
                for (win in windows) {
                    sawAnyWindow = true
                    if (win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                    val root = try { win.root } catch (_: Exception) { null }
                    val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                    try { root?.recycle() } catch (_: Exception) { }
                    if (pkg != targetPackage) continue

                    val bounds = Rect()
                    win.getBoundsInScreen(bounds)
                    if (bounds.width() < 50 || bounds.height() < 50) continue

                    val isFloating = isWindowFloating(bounds, screenW, screenH, Display.DEFAULT_DISPLAY)
                    activePackage = targetPackage
                    return TargetWindowInfo(
                        displayId = Display.DEFAULT_DISPLAY,
                        windowId = win.id,
                        bounds = bounds,
                        isFloating = isFloating,
                        isFocused = win.isFocused,
                    )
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
        return null
    }

    private fun isWindowFloating(bounds: Rect, screenW: Int, screenH: Int, displayId: Int): Boolean {
        // Multi-display emulators (such as MuMu Display #2/#3) run fullscreen apps on a
        // secondary display whose dimensions may differ from Display #0; treat windows
        // starting at (0,0) on secondary displays as fullscreen unless clearly inset.
        if (displayId != Display.DEFAULT_DISPLAY && bounds.left == 0 && bounds.top == 0) {
            return false
        }
        val maxDim = maxOf(screenW, screenH).toFloat()
        val minDim = minOf(screenW, screenH).toFloat()
        val winMax = maxOf(bounds.width(), bounds.height()).toFloat()
        val winMin = minOf(bounds.width(), bounds.height()).toFloat()
        return winMax < maxDim * 0.90f || winMin < minDim * 0.90f
    }

    private fun isPausedForSetupOrEdit(): Boolean {
        val recentlyEditedOurUi =
            System.currentTimeMillis() - lastUserEditMs < USER_EDIT_GRACE_MS
        var sawFocused = false
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = windowsOnAllDisplays
                for (i in 0 until perDisplay.size()) {
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        if (!win.isFocused || win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                        sawFocused = true
                        val root = try { win.root } catch (_: Exception) { null }
                        val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                        try { root?.recycle() } catch (_: Exception) { }
                        if (pkg != null && (pkg in SETUP_PACKAGES || (pkg == packageName && recentlyEditedOurUi))) {
                            return true
                        }
                    }
                }
            } else {
                for (win in windows) {
                    if (!win.isFocused || win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                    sawFocused = true
                    val root = try { win.root } catch (_: Exception) { null }
                    val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                    try { root?.recycle() } catch (_: Exception) { }
                    if (pkg != null && (pkg in SETUP_PACKAGES || (pkg == packageName && recentlyEditedOurUi))) {
                        return true
                    }
                }
            }
        } catch (_: Exception) {
        }
        if (sawFocused) return false
        val pkg = activePackage
        return pkg != null && (pkg in SETUP_PACKAGES || (pkg == packageName && recentlyEditedOurUi))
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

    private fun startOrUpdateForegroundNotification(statusLine: String) {
        if (!ConfigStore.load(this).enabled) {
            stopForegroundNotification()
            return
        }
        try {
            val nm = getSystemService(NotificationManager::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val ch = NotificationChannel(
                    CHANNEL_ID,
                    getString(R.string.notification_channel),
                    NotificationManager.IMPORTANCE_LOW
                )
                nm?.createNotificationChannel(ch)
            }
            val openAppPi = PendingIntent.getActivity(
                this,
                0,
                Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE
            )
            val stopIntent = Intent(this, MonitorActionReceiver::class.java).apply {
                action = MonitorActionReceiver.ACTION_STOP_MONITORING
                setPackage(packageName)
            }
            val stopPi = PendingIntent.getBroadcast(
                this,
                1,
                stopIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val notif: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
                .setContentTitle(getString(R.string.notification_title))
                .setContentText(statusLine)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentIntent(openAppPi)
                .addAction(android.R.drawable.ic_media_pause, "Stop monitoring", stopPi)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .build()

            if (!foregroundActive) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    startForeground(
                        NOTIF_ID,
                        notif,
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
                    )
                } else {
                    startForeground(NOTIF_ID, notif)
                }
                foregroundActive = true
            } else {
                nm?.notify(NOTIF_ID, notif)
            }
        } catch (e: Exception) {
            Log.w(TAG, "startOrUpdateForegroundNotification skipped: $e")
        }
    }

    private fun stopForegroundNotification() {
        try {
            if (foregroundActive) {
                stopForeground(STOP_FOREGROUND_REMOVE)
                foregroundActive = false
            }
            getSystemService(NotificationManager::class.java)?.cancel(NOTIF_ID)
        } catch (e: Exception) {
            Log.w(TAG, "stopForegroundNotification skipped: $e")
        }
    }
}
