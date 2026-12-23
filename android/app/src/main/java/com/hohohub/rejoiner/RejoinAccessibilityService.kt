package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.Rect
import android.os.Build
import android.os.PowerManager
import android.util.Log
import android.view.Display
import android.view.WindowManager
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
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Watches configured Roblox packages for disconnect / error screens and crashes:
 *  1. Fast, throttled Accessibility tree checks (for native Android dialogs).
 *  2. Low-memory periodic on-device OCR (window-scoped when Roblox is in a floating
 *     window so other apps and our status HUD are never scanned).
 *  3. Full recovery on disconnect: force-stops Roblox cleanly via root or automated
 *     App Info (never touching app storage or login data), then relaunches fresh.
 *     (Flaky in-game "Reconnect" button tapping has been removed.)
 *  4. Event-driven wake-up when Roblox leaves the screen for fast crash relaunch.
 *  5. Clean foreground notification + draggable floating status HUD shown ONLY
 *     while monitoring is enabled, sharing [EventLogStore] with MainActivity.
 */
class RejoinAccessibilityService : AccessibilityService() {

    private data class TargetWindowInfo(
        val displayId: Int,
        val windowId: Int,
        val bounds: Rect,
        val isFloating: Boolean,
        val isFocused: Boolean,
    )

    private data class WindowLookupResult(
        val window: TargetWindowInfo?,
        val sawUnreadableAppWindow: Boolean,
    )

    companion object {
        private const val TAG = "HohoA11y"
        private const val NOTIF_ID = 4201
        private const val CHANNEL_ID = "rejoiner_monitor"
        private const val EVENT_THROTTLE_MS = 1_500L
        private const val OCR_INTERVAL_IDLE_MS = 15_000L
        private const val FLOATING_TRANSITION_SETTLE_MS = 1_500L
        private const val COLD_LAUNCH_GRACE_MS = 15_000L
        private const val USER_EDIT_GRACE_MS = 6_000L
        private const val LOADING_STALL_TIMEOUT_MS = 90_000L
        private const val LOADING_STALL_MIN_SCANS = 3
        private const val MAX_RECOVERIES_IN_WINDOW = 5
        private const val RECOVERY_WINDOW_MS = 15 * 60_000L
        private const val MAX_KICKS_IN_WINDOW = 3
        private const val KICK_WINDOW_MS = 10 * 60_000L
        private val KICK_MARKERS = listOf(
            "error code: 268",
            "error code 268",
            "code:268",
            "code: 268",
            "you were kicked",
            "kicked from this experience",
            "kicked from the game",
            "kicked due to unexpected client behavior",
        )
        private val LOADING_STALL_MARKERS = listOf(
            "joining server",
            "joining experience",
            "connecting to server",
            "teleporting",
            "loading data",
            "loading map",
            "loading assets",
            "downloading assets",
            "loading...",
            "please wait",
        )
        private val BAN_PHRASES = listOf(
            "banned from this experience",
            "you have been banned",
            "you are banned",
            "permanently banned",
            "temporarily banned",
        )
        private val BAN_CODE_MARKERS = listOf(
            "error code: 267",
            "error code 267",
            "code:267",
            "code: 267",
            "error code: 600",
            "error code 600",
            "code:600",
            "code: 600",
        )
        private val SETUP_PACKAGES = setOf(
            "com.android.settings",
            "com.android.packageinstaller",
            "com.google.android.packageinstaller",
            "com.android.permissioncontroller",
            "com.google.android.permissioncontroller",
        )

        @Volatile var instance: RejoinAccessibilityService? = null
        @Volatile var onExternalStateChanged: ((Boolean) -> Unit)? = null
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

        fun notifyLaunchResult(state: StatusOverlayManager.State, notifText: String) {
            val svc = instance ?: return
            svc.updateStatusBadge(state, notifText)
        }

        /**
         * Stops monitoring immediately from the Floating Status HUD or the
         * foreground notification's Stop button.
         */
        fun stopMonitoringFromExternal(context: Context) {
            val appCtx = context.applicationContext
            Log.i(TAG, "Monitoring stopped externally (HUD or notification)")
            ConfigStore.setEnabled(appCtx, false)
            EventLogStore.record("Monitoring stopped", "Monitoring stopped")
            instance?.syncMonitorUiState(enabled = false)
            instance?.wakeMonitorLoop()
            onExternalStateChanged?.invoke(false)
        }
    }

    private var lastScanMs = 0L
    private var consecutiveBad = 0
    private var consecutiveOcrBad = 0
    private var consecutiveAbsent = 0
    private var loadingScreenSinceMs = 0L
    private var consecutiveLoadingScans = 0
    private val recentRecoveryTimestamps = ArrayDeque<Long>()
    private val recentKickTimestamps = ArrayDeque<Long>()
    private var recoveryInProgress = false
    private var scanInProgress = false
    private var foregroundActive = false
    @Volatile private var automatedResetInProgress = false
    @Volatile private var wasTargetVisible = false
    @Volatile private var lastFloatingBounds: Rect? = null
    @Volatile private var activePackage: String? = null
    @Volatile private var activeDisplayId: Int = Display.DEFAULT_DISPLAY

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val wakeChannel = Channel<Unit>(Channel.CONFLATED)
    private var ocrLoopJob: Job? = null
    private var statusOverlay: StatusOverlayManager? = null
    private var lastNotificationLine: String? = null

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
        val rules = ConfigStore.loadRules(this)
        EventLogStore.updateDynamicUnsafeTokens(rules.badText)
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

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        statusOverlay?.clampToDisplay()
    }

    override fun onInterrupt() {}

    private fun syncMonitorUiState(enabled: Boolean, reason: String? = null) {
        serviceScope.launch {
            if (enabled) {
                val cfg = ConfigStore.load(this@RejoinAccessibilityService)
                val initialText = reason ?: "Monitoring active"
                startOrUpdateForegroundNotification(initialText)
                if (cfg.showOverlay) {
                    statusOverlay?.show()
                    statusOverlay?.updateState(StatusOverlayManager.State.STARTING)
                } else {
                    statusOverlay?.hide()
                }
            } else {
                wasTargetVisible = false
                consecutiveBad = 0
                consecutiveOcrBad = 0
                consecutiveAbsent = 0
                loadingScreenSinceMs = 0L
                consecutiveLoadingScans = 0
                recentRecoveryTimestamps.clear()
                recentKickTimestamps.clear()
                lastNotificationLine = null
                ScreenOcrHelper.release()
                statusOverlay?.hide()
                stopForegroundNotification()
            }
        }
    }

    /**
     * Updates the HUD header dot/badge and foreground notification text without
     * polluting [EventLogStore] with routine polling noise.
     */
    private fun updateStatusBadge(state: StatusOverlayManager.State, notifText: String) {
        val cfg = ConfigStore.load(this)
        if (!cfg.enabled) return
        if (cfg.showOverlay) {
            statusOverlay?.show()
            statusOverlay?.updateState(state)
        } else {
            statusOverlay?.hide()
        }
        if (notifText != lastNotificationLine) {
            lastNotificationLine = notifText
            startOrUpdateForegroundNotification(notifText)
        }
    }

    private fun AccessibilityNodeInfo?.recycleCompat() {
        if (this == null) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            try {
                @Suppress("DEPRECATION")
                this.recycle()
            } catch (_: Exception) {
            }
        }
    }

    private fun obtainNodeCopyCompat(node: AccessibilityNodeInfo): AccessibilityNodeInfo? {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                AccessibilityNodeInfo(node)
            } else {
                @Suppress("DEPRECATION")
                AccessibilityNodeInfo.obtain(node)
            }
        } catch (e: Exception) {
            Log.d(TAG, "Could not snapshot active accessibility tree", e)
            null
        }
    }

    private fun detectExplicitBan(normalizedText: String): String? {
        if (normalizedText.isBlank()) return null
        val phrase = BAN_PHRASES.firstOrNull { normalizedText.contains(it) }
        if (phrase != null) return phrase
        val code = BAN_CODE_MARKERS.firstOrNull { normalizedText.contains(it) }
        if (code != null &&
            (normalizedText.contains("banned") || normalizedText.contains("disconnected"))
        ) {
            return code
        }
        return null
    }

    private fun handleExperienceBanDetected(cfg: RejoinConfig, matched: String, sourceLabel: String) {
        Log.w(TAG, "Experience ban detected ($matched via $sourceLabel) — stopping monitoring")
        EventLogStore.record(
            fullMessage = "Experience ban detected ($matched via $sourceLabel) — monitoring stopped to prevent rejoin loop",
            hudMessage = "Ban detected -> stopped",
        )
        RejoinEngine.notifyWebhook(
            cfg.webhookUrl,
            "Roblox experience ban detected ($matched via $sourceLabel) for ${cfg.packageName}. Monitoring stopped automatically."
        )
        ConfigStore.setEnabled(this, false)
        syncMonitorUiState(enabled = false)
        wakeMonitorLoop()
        onExternalStateChanged?.invoke(false)
    }

    private fun detectExplicitKick(normalizedText: String): String? {
        if (normalizedText.isBlank()) return null
        return KICK_MARKERS.firstOrNull { normalizedText.contains(it) }
    }

    private fun pruneWindow(queue: ArrayDeque<Long>, nowMs: Long, windowMs: Long) {
        while (queue.isNotEmpty() && nowMs - queue.first() > windowMs) {
            queue.removeFirst()
        }
    }

    /**
     * Enforces CLI-aligned safety limits before an automatic recovery relaunch:
     *  - Explicit kicks: stops after 3 kicks within 10 minutes.
     *  - All automatic relaunches (disconnect / kick / loading stall / crash):
     *    stops if the app has already relaunched 5 times within 15 minutes
     *    (i.e. on the >5th relaunch attempt).
     *
     * Returns the 1-based rolling recovery count (1..5) if recovery is allowed,
     * or null if a safety limit was hit and monitoring was stopped.
     */
    private fun consumeRecoveryBudgetOrStop(
        cfg: RejoinConfig,
        reason: String,
        sourceLabel: String,
        isKick: Boolean = false,
    ): Int? {
        val nowMs = System.currentTimeMillis()
        if (isKick) {
            pruneWindow(recentKickTimestamps, nowMs, KICK_WINDOW_MS)
            recentKickTimestamps.addLast(nowMs)
            if (recentKickTimestamps.size >= MAX_KICKS_IN_WINDOW) {
                val kickCount = recentKickTimestamps.size
                Log.w(TAG, "Repeated kicks ($kickCount/$MAX_KICKS_IN_WINDOW in 10m via $sourceLabel) — stopping monitoring")
                EventLogStore.record(
                    fullMessage = "Monitoring stopped: kicked $kickCount times within 10 min ($reason via $sourceLabel)",
                    hudMessage = "Kicked ${kickCount}x -> stopped",
                )
                RejoinEngine.notifyWebhook(
                    cfg.webhookUrl,
                    "Hoho Rejoiner stopped monitoring ${cfg.packageName}: kicked $kickCount times within 10 minutes ($reason via $sourceLabel)."
                )
                ConfigStore.setEnabled(this, false)
                syncMonitorUiState(enabled = false)
                wakeMonitorLoop()
                onExternalStateChanged?.invoke(false)
                return null
            }
        }

        pruneWindow(recentRecoveryTimestamps, nowMs, RECOVERY_WINDOW_MS)
        if (recentRecoveryTimestamps.size >= MAX_RECOVERIES_IN_WINDOW) {
            Log.w(
                TAG,
                "Recovery limit exceeded (>$MAX_RECOVERIES_IN_WINDOW in 15m; latest: $reason via $sourceLabel) — stopping monitoring"
            )
            EventLogStore.record(
                fullMessage = "Monitoring stopped: relaunched >$MAX_RECOVERIES_IN_WINDOW times within 15 min (latest: $reason via $sourceLabel)",
                hudMessage = "Limit (>5/15m) -> stopped",
            )
            RejoinEngine.notifyWebhook(
                cfg.webhookUrl,
                "Hoho Rejoiner stopped monitoring ${cfg.packageName}: relaunched more than $MAX_RECOVERIES_IN_WINDOW times within 15 minutes (latest: $reason via $sourceLabel). Check Roblox or your connection before restarting."
            )
            ConfigStore.setEnabled(this, false)
            syncMonitorUiState(enabled = false)
            wakeMonitorLoop()
            onExternalStateChanged?.invoke(false)
            return null
        }

        recentRecoveryTimestamps.addLast(nowMs)
        return recentRecoveryTimestamps.size
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val pkg = event.packageName?.toString()
        val type = event.eventType

        if (!pkg.isNullOrBlank()) {
            activePackage = pkg
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                var activeWinRoot: AccessibilityNodeInfo? = null
                var activeWinInfo: AccessibilityWindowInfo? = null
                try {
                    activeWinRoot = rootInActiveWindow
                    activeWinInfo = activeWinRoot?.window
                    val dId = activeWinInfo?.displayId
                    if (dId != null && dId >= 0) {
                        activeDisplayId = dId
                    }
                } catch (_: Exception) {
                } finally {
                    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                        try {
                            @Suppress("DEPRECATION")
                            activeWinInfo?.recycle()
                        } catch (_: Exception) {
                        }
                    }
                    activeWinRoot.recycleCompat()
                }
            }
        }

        if (automatedResetInProgress) return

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
            obtainNodeCopyCompat(activeRoot)
        } finally {
            activeRoot.recycleCompat()
        } ?: return

        scanInProgress = true
        val rules = ConfigStore.loadRules(this)
        serviceScope.launch(Dispatchers.Default) {
            var acquiredRecovery = false
            try {
                val screenText = collectText(snapshot).lowercase()
                val banMatch = detectExplicitBan(screenText)
                if (banMatch != null) {
                    withContext(Dispatchers.Main.immediate) {
                        val latestConfig = ConfigStore.load(this@RejoinAccessibilityService)
                        if (latestConfig.enabled && latestConfig.packageName == pkg) {
                            handleExperienceBanDetected(latestConfig, banMatch, "dialog")
                        }
                    }
                    return@launch
                }
                val kickMatch = detectExplicitKick(screenText)
                val matchedRule = kickMatch ?: if (screenText.isNotEmpty()) {
                    rules.badText.firstOrNull { screenText.contains(it) }
                } else {
                    null
                }
                val shouldRecover = withContext(Dispatchers.Main.immediate) {
                    if (matchedRule == null) {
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
                if (!shouldRecover || matchedRule == null) return@launch

                withContext(Dispatchers.Main.immediate) {
                    val latestConfig = ConfigStore.load(this@RejoinAccessibilityService)
                    if (latestConfig.enabled && latestConfig.packageName == pkg) {
                        performDisconnectRecovery(
                            cfg = latestConfig,
                            matchedRule = matchedRule,
                            sourceLabel = "dialog",
                            launchBounds = lastFloatingBounds,
                            isKick = kickMatch != null,
                        )
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "Accessibility recovery task failed", e)
            } finally {
                snapshot.recycleCompat()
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
                    loadingScreenSinceMs = 0L
                    consecutiveLoadingScans = 0
                    ScreenOcrHelper.release()
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                if (automatedResetInProgress) {
                    waitOrWake(600L)
                    continue
                }

                val healthyDelayMs = cfg.ocrIntervalSeconds.coerceIn(3, 120) * 1_000L
                val suspectDelayMs = (healthyDelayMs / 2).coerceIn(2_000L, 8_000L)
                val absenceDelayMs = cfg.absenceCheckSeconds.coerceIn(2, 60) * 1_000L
                val requiredChecks = cfg.confirmChecks.coerceIn(1, 3)

                val lookup = findTargetWindow(cfg.packageName)
                val targetWin = lookup.window
                if (targetWin == null) {
                    if (lookup.sawUnreadableAppWindow && wasTargetVisible) {
                        // Transient activity/surface transition where win.root is briefly null;
                        // do not misclassify Roblox as closed.
                        waitOrWake(absenceDelayMs.coerceAtMost(2_500L))
                        continue
                    }
                    val justDisappeared = wasTargetVisible
                    wasTargetVisible = false
                    consecutiveOcrBad = 0
                    ScreenOcrHelper.release()

                    // Do not yank the user away while they are inside Android Settings
                    // or actively touching Hoho Rejoiner to edit settings.
                    if (isPausedForSetupOrEdit()) {
                        consecutiveAbsent = 0
                        updateStatusBadge(StatusOverlayManager.State.WAITING, "Paused while in settings")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    // Brief settle pause when Roblox just left the screen so switching
                    // Roblox into a floating window doesn't trigger a false relaunch.
                    if (justDisappeared) {
                        delay(FLOATING_TRANSITION_SETTLE_MS)
                        val recheckLookup = findTargetWindow(cfg.packageName)
                        if (recheckLookup.window != null || recheckLookup.sawUnreadableAppWindow) {
                            wasTargetVisible = true
                            continue
                        }
                    }

                    // While Roblox is still cold-starting from a recent launch request
                    // (it hasn't become visible yet), give it up to COLD_LAUNCH_GRACE_MS
                    // so Fast mode never double-launches mid-startup.
                    if (!justDisappeared && RejoinEngine.millisSinceLastLaunch() < COLD_LAUNCH_GRACE_MS) {
                        consecutiveAbsent = 0
                        updateStatusBadge(StatusOverlayManager.State.STARTING, "Waiting for Roblox…")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    if (recoveryInProgress || !RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)) {
                        updateStatusBadge(StatusOverlayManager.State.WAITING, "Cooldown active…")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    consecutiveAbsent++
                    Log.i(
                        TAG,
                        "Target ${cfg.packageName} not visible (absence check $consecutiveAbsent/$requiredChecks)"
                    )
                    if (consecutiveAbsent < requiredChecks) {
                        updateStatusBadge(
                            StatusOverlayManager.State.WAITING,
                            "Roblox closed ($consecutiveAbsent/$requiredChecks)",
                        )
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    var stoppedByLimit = false
                    recoveryInProgress = true
                    consecutiveAbsent = 0
                    try {
                        val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                        if (latestCfg.enabled && !isPausedForSetupOrEdit()) {
                            val recoveryCount = consumeRecoveryBudgetOrStop(
                                cfg = latestCfg,
                                reason = "Roblox closed",
                                sourceLabel = "absence",
                                isKick = false,
                            )
                            if (recoveryCount == null) {
                                stoppedByLimit = true
                            } else {
                                val boundsToUse = lastFloatingBounds
                                val modeTag = if (boundsToUse != null || latestCfg.keepFloatingWindow) {
                                    "floating"
                                } else {
                                    "normal"
                                }
                                Log.i(
                                    TAG,
                                    "Target ${latestCfg.packageName} absent (check $requiredChecks/$requiredChecks) - relaunching ($modeTag, $recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)"
                                )
                                updateStatusBadge(
                                    StatusOverlayManager.State.RECOVERING,
                                    "Roblox closed — relaunching ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW)",
                                )
                                EventLogStore.record(
                                    fullMessage = "Roblox closed — relaunching ($modeTag, $recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                    hudMessage = "Closed ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW) -> launch",
                                )
                                val launched = RejoinEngine.launchDeeplink(
                                    ctx = this@RejoinAccessibilityService,
                                    cfg = latestCfg,
                                    launchBounds = boundsToUse,
                                    clearTask = true,
                                    webhookMessage = "Roblox closed — relaunched ${latestCfg.packageName} ($modeTag, $recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                )
                                if (launched) {
                                    EventLogStore.record(
                                        fullMessage = "Relaunched ${latestCfg.packageName} ($modeTag)",
                                        hudMessage = "Relaunched Roblox (OK)",
                                    )
                                    updateStatusBadge(
                                        StatusOverlayManager.State.STARTING,
                                        "Relaunched Roblox",
                                    )
                                } else {
                                    Log.w(TAG, "Automatic absence relaunch failed")
                                    EventLogStore.record(
                                        fullMessage = "Relaunch blocked — allow Display Over Other Apps",
                                        hudMessage = "Relaunch blocked",
                                    )
                                    updateStatusBadge(
                                        StatusOverlayManager.State.ISSUE,
                                        "Launch blocked (allow overlay)",
                                    )
                                }
                            }
                        }
                    } catch (e: Exception) {
                        Log.w(TAG, "Absence relaunch error", e)
                        EventLogStore.record(
                            fullMessage = "Absence relaunch error: ${e.message ?: "unknown"}",
                            hudMessage = "Relaunch error",
                        )
                    } finally {
                        recoveryInProgress = false
                    }
                    if (stoppedByLimit) {
                        waitOrWake(OCR_INTERVAL_IDLE_MS)
                        continue
                    }
                    waitOrWake((cfg.rejoinCooldownSeconds * 1_000L).coerceAtLeast(COLD_LAUNCH_GRACE_MS))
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

                val banMatch = ocr?.fullText?.let { detectExplicitBan(it) }
                if (banMatch != null) {
                    consecutiveOcrBad = 0
                    handleExperienceBanDetected(cfg, banMatch, "OCR")
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                val kickMatch = ocr?.fullText?.let { detectExplicitKick(it) }
                val matchedRule = kickMatch ?: ocr?.fullText?.let { text ->
                    rules.badText.firstOrNull { text.contains(it) }
                }

                if (matchedRule == null) {
                    consecutiveOcrBad = 0
                    val ocrText = ocr?.fullText.orEmpty()
                    val isLoadingScreen = ocrText.isNotBlank() &&
                        LOADING_STALL_MARKERS.any { ocrText.contains(it) }
                    if (isLoadingScreen) {
                        val nowMs = System.currentTimeMillis()
                        if (loadingScreenSinceMs == 0L) {
                            loadingScreenSinceMs = nowMs
                        }
                        consecutiveLoadingScans++
                        val elapsedMs = nowMs - loadingScreenSinceMs
                        if (consecutiveLoadingScans >= LOADING_STALL_MIN_SCANS &&
                            elapsedMs >= LOADING_STALL_TIMEOUT_MS &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow(cfg.rejoinCooldownSeconds)
                        ) {
                            loadingScreenSinceMs = 0L
                            consecutiveLoadingScans = 0
                            recoveryInProgress = true
                            try {
                                val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                                if (latestCfg.enabled) {
                                    performDisconnectRecovery(
                                        cfg = latestCfg,
                                        matchedRule = "loading stall (${elapsedMs / 1000L}s)",
                                        sourceLabel = "OCR",
                                        launchBounds = lastFloatingBounds,
                                    )
                                }
                            } catch (e: Exception) {
                                Log.w(TAG, "Loading stall recovery error", e)
                                EventLogStore.record(
                                    fullMessage = "Loading stall recovery error: ${e.message ?: "unknown"}",
                                    hudMessage = "Recovery error",
                                )
                            } finally {
                                recoveryInProgress = false
                            }
                            waitOrWake((cfg.rejoinCooldownSeconds * 1_000L).coerceAtLeast(COLD_LAUNCH_GRACE_MS))
                            continue
                        }
                        updateStatusBadge(
                            StatusOverlayManager.State.STARTING,
                            "Loading (${elapsedMs / 1000L}s)…",
                        )
                        waitOrWake(healthyDelayMs)
                        continue
                    } else {
                        loadingScreenSinceMs = 0L
                        consecutiveLoadingScans = 0
                    }

                    if (targetWin.isFloating) {
                        updateStatusBadge(StatusOverlayManager.State.FLOATING, "Roblox floating · OK")
                    } else {
                        updateStatusBadge(StatusOverlayManager.State.RUNNING, "Roblox running · OK")
                    }
                    waitOrWake(healthyDelayMs)
                    continue
                }

                loadingScreenSinceMs = 0L
                consecutiveLoadingScans = 0

                consecutiveOcrBad++
                Log.i(
                    TAG,
                    "Screen OCR detected '$matchedRule' on display=${targetWin.displayId} floating=${targetWin.isFloating} (check $consecutiveOcrBad/$requiredChecks)"
                )

                if (consecutiveOcrBad < requiredChecks) {
                    updateStatusBadge(
                        StatusOverlayManager.State.RECOVERING,
                        "Confirming issue ($consecutiveOcrBad/$requiredChecks)…",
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
                    if (latestCfg.enabled) {
                        performDisconnectRecovery(
                            cfg = latestCfg,
                            matchedRule = matchedRule,
                            sourceLabel = "OCR",
                            launchBounds = lastFloatingBounds,
                            isKick = kickMatch != null,
                        )
                    }
                } catch (e: Exception) {
                    Log.w(TAG, "OCR recovery error", e)
                    EventLogStore.record(
                        fullMessage = "Recovery error: ${e.message ?: "unknown"}",
                        hudMessage = "Recovery error",
                    )
                } finally {
                    recoveryInProgress = false
                }

                waitOrWake((cfg.rejoinCooldownSeconds * 1_000L).coerceAtLeast(COLD_LAUNCH_GRACE_MS))
            }
        }
    }

    /**
     * Full disconnect recovery pipeline (no flaky Reconnect button taps, never clears storage/cache):
     *  1. Force-stops Roblox cleanly via root shell (if enabled & available) or automated Android App Info.
     *  2. Relaunches the saved experience fresh with FLAG_ACTIVITY_CLEAR_TASK.
     *  3. Logs every real step accurately into [EventLogStore].
     */
    private suspend fun performDisconnectRecovery(
        cfg: RejoinConfig,
        matchedRule: String,
        sourceLabel: String,
        launchBounds: Rect?,
        isKick: Boolean = false,
    ) {
        val recoveryCount = consumeRecoveryBudgetOrStop(
            cfg = cfg,
            reason = matchedRule,
            sourceLabel = sourceLabel,
            isKick = isKick,
        ) ?: return

        val tag = extractSafeRuleTag(matchedRule)
        val kindLabel = if (isKick) "Kick" else "Disconnect"
        Log.i(
            TAG,
            "Confirmed '$matchedRule' via $sourceLabel ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m) — running force-stop + fresh relaunch"
        )
        updateStatusBadge(
            StatusOverlayManager.State.RECOVERING,
            "Closing Roblox ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW)…",
        )
        EventLogStore.record(
            fullMessage = "$kindLabel detected ($matchedRule via $sourceLabel, $recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m) — closing Roblox",
            hudMessage = "Issue ($tag $recoveryCount/$MAX_RECOVERIES_IN_WINDOW) -> closing",
        )

        var forceStopped = false

        if (cfg.useRoot) {
            forceStopped = RootHelper.forceStop(cfg.packageName)
            if (forceStopped) {
                EventLogStore.record(
                    fullMessage = "Force-stopped Roblox (root)",
                    hudMessage = "Force-stopped (root)",
                )
            }
        }

        if (!forceStopped) {
            automatedResetInProgress = true
            try {
                val res = AppResetHelper.forceStopViaAppInfo(
                    service = this,
                    targetPackage = cfg.packageName,
                    isStillEnabled = { ConfigStore.load(this).enabled },
                )
                if (res.aborted) {
                    Log.i(TAG, "Force-stop aborted because monitoring was stopped")
                    return
                }
                forceStopped = res.forceStopped
            } finally {
                automatedResetInProgress = false
            }

            if (forceStopped) {
                EventLogStore.record(
                    fullMessage = "Force-stopped Roblox",
                    hudMessage = "Force-stopped Roblox",
                )
            } else {
                // Fallback: move Roblox out of foreground before fresh CLEAR_TASK launch.
                try {
                    performGlobalAction(GLOBAL_ACTION_HOME)
                } catch (_: Exception) {
                }
                delay(450L)
                EventLogStore.record(
                    fullMessage = "App Info force-stop skipped — fresh task relaunch",
                    hudMessage = "Fresh relaunch fallback",
                )
            }
        }

        val latestCfg = ConfigStore.load(this)
        if (!latestCfg.enabled) return

        val modeTag = if (launchBounds != null || latestCfg.keepFloatingWindow) {
            "floating"
        } else {
            "normal"
        }
        val resetDetail = if (forceStopped) "force-stopped" else "fresh launch"

        val launched = RejoinEngine.launchDeeplink(
            ctx = this,
            cfg = latestCfg,
            launchBounds = launchBounds,
            skipRootForceStop = true,
            clearTask = true,
            webhookMessage = "Detected '$matchedRule' ($sourceLabel) -> $resetDetail -> relaunched ${latestCfg.packageName}",
        )
        if (launched) {
            wasTargetVisible = false
            EventLogStore.record(
                fullMessage = "Relaunched ${latestCfg.packageName} ($resetDetail, $modeTag)",
                hudMessage = "Relaunched Roblox (OK)",
            )
            updateStatusBadge(StatusOverlayManager.State.STARTING, "Relaunched Roblox")
        } else {
            Log.w(TAG, "Automatic disconnect relaunch failed")
            EventLogStore.record(
                fullMessage = "Relaunch failed — allow Display Over Other Apps",
                hudMessage = "Relaunch blocked",
            )
            updateStatusBadge(StatusOverlayManager.State.ISSUE, "Launch blocked (allow overlay)")
        }
    }

    private fun extractSafeRuleTag(matchedRule: String): String {
        val code = Regex("\\b([0-9]{3,4})\\b").find(matchedRule)?.groupValues?.getOrNull(1)
        if (code != null) return "#$code"
        return "popup"
    }

    /**
     * Locates the visible application window hosting [targetPackage] across all displays,
     * including floating / pop-up windows while another app has focus.
     * Filters out non-application and tiny/zero-size zombie windows.
     */
    private fun findTargetWindow(targetPackage: String): WindowLookupResult {
        val (screenW, screenH) = fullScreenDimensions()
        var sawAnyWindow = false
        var sawUnreadableAppWindow = false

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
                        if (root == null) {
                            sawUnreadableAppWindow = true
                            continue
                        }
                        val pkg = try { root.packageName?.toString() } catch (_: Exception) { null }
                        root.recycleCompat()
                        if (pkg != targetPackage) continue

                        val bounds = Rect()
                        win.getBoundsInScreen(bounds)
                        if (bounds.width() < 50 || bounds.height() < 50) continue

                        val isFloating = isWindowFloating(bounds, screenW, screenH, displayId)
                        activePackage = targetPackage
                        activeDisplayId = displayId
                        return WindowLookupResult(
                            window = TargetWindowInfo(
                                displayId = displayId,
                                windowId = win.id,
                                bounds = bounds,
                                isFloating = isFloating,
                                isFocused = win.isFocused,
                            ),
                            sawUnreadableAppWindow = false,
                        )
                    }
                }
            } else {
                for (win in windows) {
                    sawAnyWindow = true
                    if (win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                    val root = try { win.root } catch (_: Exception) { null }
                    if (root == null) {
                        sawUnreadableAppWindow = true
                        continue
                    }
                    val pkg = try { root.packageName?.toString() } catch (_: Exception) { null }
                    root.recycleCompat()
                    if (pkg != targetPackage) continue

                    val bounds = Rect()
                    win.getBoundsInScreen(bounds)
                    if (bounds.width() < 50 || bounds.height() < 50) continue

                    val isFloating = isWindowFloating(bounds, screenW, screenH, Display.DEFAULT_DISPLAY)
                    activePackage = targetPackage
                    return WindowLookupResult(
                        window = TargetWindowInfo(
                            displayId = Display.DEFAULT_DISPLAY,
                            windowId = win.id,
                            bounds = bounds,
                            isFloating = isFloating,
                            isFocused = win.isFocused,
                        ),
                        sawUnreadableAppWindow = false,
                    )
                }
            }
            if (sawAnyWindow && !sawUnreadableAppWindow) {
                if (activePackage == targetPackage) {
                    activePackage = null
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Window inspection fallback", e)
        }
        return WindowLookupResult(
            window = null,
            sawUnreadableAppWindow = sawUnreadableAppWindow,
        )
    }

    private fun fullScreenDimensions(): Pair<Int, Int> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            try {
                val wm = getSystemService(WindowManager::class.java)
                val bounds = wm?.currentWindowMetrics?.bounds
                if (bounds != null && bounds.width() >= 320 && bounds.height() >= 320) {
                    return Pair(bounds.width(), bounds.height())
                }
            } catch (_: Exception) {
            }
        }
        val dm = resources.displayMetrics
        return Pair(dm.widthPixels.coerceAtLeast(320), dm.heightPixels.coerceAtLeast(480))
    }

    private fun isWindowFloating(bounds: Rect, screenW: Int, screenH: Int, displayId: Int): Boolean {
        if (displayId != Display.DEFAULT_DISPLAY && bounds.left == 0 && bounds.top == 0) {
            return false
        }
        val maxDim = maxOf(screenW, screenH).toFloat()
        val minDim = minOf(screenW, screenH).toFloat()
        val winMax = maxOf(bounds.width(), bounds.height()).toFloat()
        val winMin = minOf(bounds.width(), bounds.height()).toFloat()
        return winMax < maxDim * 0.85f || winMin < minDim * 0.85f
    }

    private fun isPausedForSetupOrEdit(): Boolean {
        if (automatedResetInProgress) return false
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
                        root.recycleCompat()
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
                    root.recycleCompat()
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
                    child.recycleCompat()
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Accessibility tree unavailable", e)
        }
        return sb.toString().take(3000)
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
