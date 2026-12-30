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
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Rect
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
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
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Watches configured Roblox packages for disconnect / error screens and crashes:
 *  1. Fast, throttled Accessibility tree checks (for native Android dialogs).
 *  2. Low-memory periodic on-device OCR (with optional modal center-crop).
 *  3. Full recovery on disconnect: force-stops Roblox cleanly via automated
 *     App Info (never touching app storage or login data), then relaunches fresh.
 *     (Flaky in-game "Reconnect" button tapping has been removed.)
 *  4. Event-driven wake-up when Roblox leaves the screen for fast crash relaunch.
 *  5. Clean foreground notification + draggable status HUD shown ONLY
 *     while monitoring is enabled, sharing [EventLogStore] with MainActivity.
 */
class RejoinAccessibilityService : AccessibilityService() {

    private data class TargetWindowInfo(
        val displayId: Int,
        val bounds: Rect,
    )

    private data class MultiWindowLookupResult(
        val visible: Map<String, TargetWindowInfo>,
        val sawUnreadableAppWindow: Boolean,
    )

    private class CloneRuntimeState {
        var consecutiveBad = 0
        var consecutiveOcrBad = 0
        var consecutiveAbsent = 0
        var loadingScreenSinceMs = 0L
        var consecutiveLoadingScans = 0
        var consecutiveHomeScans = 0
        var wasVisible = false
        var lastBounds: Rect? = null
        val recentRecoveryTimestamps = ArrayDeque<Long>()
        val recentKickTimestamps = ArrayDeque<Long>()
    }

    companion object {
        private const val TAG = "HohoA11y"
        private const val NOTIF_ID = 4201
        private const val CHANNEL_ID = "rejoiner_monitor"
        private const val EVENT_THROTTLE_MS = 1_500L
        private const val OCR_INTERVAL_IDLE_MS = 15_000L
        private const val COLD_LAUNCH_GRACE_MS = 15_000L
        private const val MULTI_CLONE_LAUNCH_STAGGER_MS = 2_500L
        private const val USER_EDIT_GRACE_MS = 6_000L
        private const val LOADING_STALL_TIMEOUT_MS = 90_000L
        private const val LOADING_STALL_MIN_SCANS = 3
        private const val MAX_RECOVERIES_IN_WINDOW = 5
        private const val RECOVERY_WINDOW_MS = 15 * 60_000L
        private const val MAX_KICKS_IN_WINDOW = 3
        private const val KICK_WINDOW_MS = 10 * 60_000L
        private val BAN_CODES = setOf(267, 600)
        private val KICK_CODES = setOf(268)
        private val DISCONNECT_CODES = setOf(
            256, 257, 260, 261, 262, 264, 266, 269, 270, 271, 272, 273, 274, 275, 276,
            277, 278, 279, 291, 292, 517, 529, 610, 769, 772, 1026,
        )
        private val ALL_KNOWN_ERROR_CODES = BAN_CODES + KICK_CODES + DISCONNECT_CODES
        private val HOME_PHRASE_MARKERS = listOf(
            "search games",
            "recommended for you",
            "continue playing",
            "roblox is now roblox-vng",
            "go to roblox-vng app",
        )
        private val HOME_WORD_MARKERS = setOf(
            "discover",
            "home",
            "charts",
            "avatar",
            "robux",
            "friends",
            "marketplace",
            "messages",
            "profile",
        )
        private val ERROR_CODE_LABEL_PREFIXES = listOf(
            "error code",
            "errorcode",
            "err0r code",
            "error c0de",
            "код ошибки",
            "код помилки",
            "código de error",
            "codigo de error",
            "código de erro",
            "codigo de erro",
            "code d'erreur",
            "code d’erreur",
            "code erreur",
            "fehlercode",
            "codice di errore",
            "codice errore",
            "hata kodu",
            "kode kesalahan",
            "kod ralat",
            "mã lỗi",
            "ma loi",
            "kod błędu",
            "kod bledu",
            "错误代码",
            "錯誤代碼",
            "エラーコード",
            "오류 코드",
            "รหัสข้อผิดพลาด",
            "رمز الخطأ",
            "code",
            "error",
        )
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
        private val RULE_CODE_REGEX = Regex("\\b([0-9]{3,4})\\b")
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

        fun startInitialLaunchQueue(cfg: RejoinConfig): Boolean {
            val svc = instance ?: return false
            svc.launchInitialTargets(cfg)
            return true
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
    private var consecutiveUnreadable = 0
    private val cloneStates = HashMap<String, CloneRuntimeState>()
    private var recoveryInProgress = false
    private var scanInProgress = false
    private var foregroundActive = false
    @Volatile private var initialLaunchInProgress = false
    @Volatile private var automatedResetInProgress = false
    @Volatile private var wasTargetVisible = false
    @Volatile private var multiWindowObserved = false
    @Volatile private var activePackage: String? = null
    @Volatile private var activeDisplayId: Int = Display.DEFAULT_DISPLAY
    @Volatile private var lastActiveTargetPackage: String? = null
    private var roundRobinIndex = 0

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val wakeChannel = Channel<Unit>(Channel.CONFLATED)
    private var ocrLoopJob: Job? = null
    private var initialLaunchJob: Job? = null
    private var statusOverlay: StatusOverlayManager? = null
    private var lastNotificationLine: String? = null
    private var notificationLargeIcon: Bitmap? = null

    private fun stateFor(packageName: String): CloneRuntimeState =
        cloneStates.getOrPut(packageName) { CloneRuntimeState() }

    private fun launchInitialTargets(cfg: RejoinConfig) {
        initialLaunchJob?.cancel()
        val targets = ConfigStore.activeTargets(cfg)
        if (targets.isEmpty()) return

        targets.forEach { RejoinEngine.markRejoin(it.packageName) }
        initialLaunchInProgress = true
        initialLaunchJob = serviceScope.launch {
            var launchedCount = 0
            try {
                if (targets.size == 1) {
                    val targetCfg = ConfigStore.toTargetConfig(cfg, targets.first())
                    EventLogStore.record(
                        fullMessage = "Monitoring started — opening ${targetCfg.packageName}",
                        hudMessage = "Opening Roblox…",
                    )
                    updateStatusBadge(StatusOverlayManager.State.STARTING, "Opening Roblox…")
                    val ok = RejoinEngine.launchDeeplink(this@RejoinAccessibilityService, targetCfg)
                    if (ok) {
                        EventLogStore.record(
                            fullMessage = "Launched ${targetCfg.packageName} into saved experience",
                            hudMessage = "Roblox launched",
                        )
                        updateStatusBadge(StatusOverlayManager.State.STARTING, "Roblox launched")
                    } else {
                        EventLogStore.record(
                            fullMessage = "Monitoring enabled, but initial launch failed for ${targetCfg.packageName}",
                            hudMessage = "Launch failed",
                        )
                        updateStatusBadge(StatusOverlayManager.State.ISSUE, "Launch failed")
                    }
                } else {
                    EventLogStore.record(
                        fullMessage = "Monitoring started — launching ${targets.size} clone package(s)",
                        hudMessage = "Launching ${targets.size} clones…",
                    )
                    for ((index, target) in targets.withIndex()) {
                        if (!isActive || !ConfigStore.load(this@RejoinAccessibilityService).enabled) {
                            break
                        }
                        val targetCfg = ConfigStore.toTargetConfig(cfg, target)
                        val bounds = stateFor(target.packageName).lastBounds
                            ?: RejoinEngine.computeFreeformBounds(
                                this@RejoinAccessibilityService,
                                index,
                                targets.size,
                            )
                        updateStatusBadge(
                            StatusOverlayManager.State.STARTING,
                            "Launching ${index + 1}/${targets.size}: ${target.packageName}",
                        )
                        val ok = RejoinEngine.launchDeeplink(
                            ctx = this@RejoinAccessibilityService,
                            cfg = targetCfg,
                            launchBounds = bounds,
                        )
                        if (ok) {
                            launchedCount++
                            EventLogStore.record(
                                fullMessage = "Launched ${target.packageName} (${index + 1}/${targets.size})",
                                hudMessage = "Launched ${index + 1}/${targets.size}",
                            )
                        } else {
                            EventLogStore.record(
                                fullMessage = "Initial launch failed for ${target.packageName} (${index + 1}/${targets.size})",
                                hudMessage = "Failed ${index + 1}/${targets.size}",
                            )
                        }
                        if (index < targets.lastIndex &&
                            ConfigStore.load(this@RejoinAccessibilityService).enabled
                        ) {
                            delay(MULTI_CLONE_LAUNCH_STAGGER_MS)
                        }
                    }
                    if (ConfigStore.load(this@RejoinAccessibilityService).enabled) {
                        if (launchedCount > 0) {
                            updateStatusBadge(
                                StatusOverlayManager.State.STARTING,
                                "Launched $launchedCount/${targets.size} clones",
                            )
                        } else {
                            updateStatusBadge(StatusOverlayManager.State.ISSUE, "All clone launches failed")
                        }
                    }
                }
            } finally {
                initialLaunchInProgress = false
                wakeMonitorLoop()
            }
        }
    }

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
        initialLaunchJob?.cancel()
        initialLaunchJob = null
        initialLaunchInProgress = false
        ocrLoopJob?.cancel()
        ocrLoopJob = null
        wakeChannel.close()
        statusOverlay?.hide()
        statusOverlay = null
        stopForegroundNotification()
        notificationLargeIcon?.recycle()
        notificationLargeIcon = null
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
                initialLaunchJob?.cancel()
                initialLaunchJob = null
                initialLaunchInProgress = false
                wasTargetVisible = false
                multiWindowObserved = false
                consecutiveUnreadable = 0
                cloneStates.clear()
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

    private fun parseOcrErrorCodeToken(token: String): Int? {
        if (token.length !in 3..4) return null
        val digits = CharArray(token.length)
        var realDigits = 0
        for (i in token.indices) {
            val ch = token[i]
            digits[i] = when (ch) {
                in '0'..'9' -> {
                    realDigits++
                    ch
                }
                'o', 'O' -> '0'
                'l', 'I', '|' -> '1'
                else -> return null
            }
        }
        if (realDigits == 0) return null
        val parsed = String(digits).toIntOrNull() ?: return null
        return if (parsed in ALL_KNOWN_ERROR_CODES) parsed else null
    }

    private fun readCodeAfterSeparator(text: String, startIndex: Int, requireClosingBracket: Boolean): Int? {
        var idx = startIndex
        while (idx < text.length) {
            val ch = text[idx]
            if (ch.isWhitespace() || ch == ':' || ch == '：' || ch == ';' || ch == '.' || ch == '-' || ch == '#' || ch == '=') {
                idx++
            } else {
                break
            }
        }
        val tokenStart = idx
        while (idx < text.length) {
            val ch = text[idx]
            if (ch in '0'..'9' || ch in 'a'..'z' || ch in 'A'..'Z' || ch == '|') {
                idx++
            } else {
                break
            }
        }
        if (idx <= tokenStart) return null
        val token = text.substring(tokenStart, idx)
        if (requireClosingBracket) {
            while (idx < text.length && text[idx].isWhitespace()) {
                idx++
            }
            if (idx >= text.length) return null
            val closeCh = text[idx]
            if (closeCh != ')' && closeCh != '）' && closeCh != ']') return null
        }
        return parseOcrErrorCodeToken(token)
    }

    /**
     * Language-agnostic Roblox error code extractor matching the Rust CLI.
     * Detects localized error-code labels and universal parenthetical modal footers
     * (`: 277)`, `：268）`) even when Latin ML Kit OCR garbles non-Latin text.
     */
    private fun extractErrorCodes(normalizedText: String): List<Int> {
        if (normalizedText.isBlank()) return emptyList()
        val codes = ArrayList<Int>(4)
        fun addUnique(code: Int) {
            if (!codes.contains(code)) codes.add(code)
        }

        for (prefix in ERROR_CODE_LABEL_PREFIXES) {
            var searchStart = 0
            while (searchStart < normalizedText.length) {
                val found = normalizedText.indexOf(prefix, searchStart)
                if (found < 0) break
                val afterIdx = found + prefix.length
                searchStart = afterIdx

                if (prefix[0].isLetter() && found > 0 && normalizedText[found - 1].isLetterOrDigit()) {
                    continue
                }
                if ((prefix == "code" || prefix == "error") &&
                    afterIdx < normalizedText.length &&
                    normalizedText[afterIdx].isLetter()
                ) {
                    continue
                }
                val code = readCodeAfterSeparator(normalizedText, afterIdx, requireClosingBracket = false)
                if (code != null) addUnique(code)
            }
        }

        for (idx in normalizedText.indices) {
            val ch = normalizedText[idx]
            if (ch != ':' && ch != '：' && ch != ';') continue
            // Ignore pure-digit tokens before colons (like timestamps `1:277` or `12:277`),
            // while still accepting mixed alphanumeric OCR garble like `OUJV16KV1: 267)`.
            var tokStart = idx
            while (tokStart > 0 && normalizedText[tokStart - 1].isLetterOrDigit()) {
                tokStart--
            }
            if (tokStart < idx) {
                var allDigits = true
                for (k in tokStart until idx) {
                    if (normalizedText[k] !in '0'..'9') {
                        allDigits = false
                        break
                    }
                }
                if (allDigits) continue
            }
            val code = readCodeAfterSeparator(normalizedText, idx + 1, requireClosingBracket = true)
            if (code != null) addUnique(code)
        }

        // Sparse non-Latin OCR fallback: when Latin ML Kit OCR reads a CJK/Thai/Arabic
        // modal like `(错误代码: 277)`, it often drops the non-Latin prefix & colon,
        // leaving only `277)` or `(277)`. Accept known Roblox codes right before `)` / `）` / `]`
        // when < 3 ASCII words appear, skipping colon timestamps (`1:277`) and word-prefixed
        // HUD values like `HP (277)`.
        if (codes.isEmpty()) {
            var asciiWordCount = 0
            var i = 0
            while (i < normalizedText.length) {
                while (i < normalizedText.length && !normalizedText[i].isAsciiAlnum()) i++
                val start = i
                var hasAlpha = false
                while (i < normalizedText.length && normalizedText[i].isAsciiAlnum()) {
                    if (normalizedText[i] in 'a'..'z' || normalizedText[i] in 'A'..'Z') hasAlpha = true
                    i++
                }
                if (i - start >= 2 && hasAlpha) asciiWordCount++
            }
            if (asciiWordCount < 3) {
                for (closeIdx in normalizedText.indices) {
                    val closeCh = normalizedText[closeIdx]
                    if (closeCh != ')' && closeCh != '）' && closeCh != ']') continue
                    var end = closeIdx
                    while (end > 0 && normalizedText[end - 1].isWhitespace()) end--
                    var start = end
                    while (start > 0) {
                        val c = normalizedText[start - 1]
                        if (c.isAsciiAlnum() || c == '|') start-- else break
                    }
                    if (start >= end) continue
                    var prevIdx = start - 1
                    while (prevIdx >= 0 && normalizedText[prevIdx].isWhitespace()) prevIdx--
                    if (prevIdx >= 0) {
                        val prevCh = normalizedText[prevIdx]
                        if (prevCh == ':') continue
                        if (prevCh == '(' || prevCh == '（' || prevCh == '[') {
                            var beforeOpen = prevIdx - 1
                            while (beforeOpen >= 0 && normalizedText[beforeOpen].isWhitespace()) beforeOpen--
                            if (beforeOpen >= 0 && normalizedText[beforeOpen].isAsciiAlnum()) continue
                        }
                    }
                    val code = parseOcrErrorCodeToken(normalizedText.substring(start, end))
                    if (code != null) addUnique(code)
                }
            }
        }

        return codes
    }

    private fun Char.isAsciiAlnum(): Boolean =
        this in '0'..'9' || this in 'a'..'z' || this in 'A'..'Z'

    private fun containsRuleWithBoundary(text: String, rule: String): Boolean {
        if (rule.isEmpty() || rule.length > text.length) return false
        var searchStart = 0
        while (searchStart <= text.length - rule.length) {
            val found = text.indexOf(rule, searchStart)
            if (found < 0) return false
            val afterIdx = found + rule.length
            val startOk = !rule[0].isLetterOrDigit() ||
                found == 0 ||
                !text[found - 1].isLetterOrDigit()
            val endOk = !rule[rule.length - 1].isLetterOrDigit() ||
                afterIdx >= text.length ||
                !text[afterIdx].isLetterOrDigit()
            if (startOk && endOk) return true
            searchStart = found + 1
        }
        return false
    }

    private fun detectExplicitBan(
        normalizedText: String,
        extractedCodes: List<Int> = extractErrorCodes(normalizedText),
    ): String? {
        if (normalizedText.isBlank()) return null
        val banCode = extractedCodes.firstOrNull { it in BAN_CODES }
        if (banCode != null) return "error code: $banCode"
        val phrase = BAN_PHRASES.firstOrNull { containsRuleWithBoundary(normalizedText, it) }
        if (phrase != null) return phrase
        return BAN_CODE_MARKERS.firstOrNull { containsRuleWithBoundary(normalizedText, it) }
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

    private fun detectExplicitKick(
        normalizedText: String,
        extractedCodes: List<Int> = extractErrorCodes(normalizedText),
    ): String? {
        if (normalizedText.isBlank()) return null
        val kickCode = extractedCodes.firstOrNull { it in KICK_CODES }
        if (kickCode != null) return "error code: $kickCode"
        return KICK_MARKERS.firstOrNull { containsRuleWithBoundary(normalizedText, it) }
    }

    private fun detectDisconnectCode(
        normalizedText: String,
        extractedCodes: List<Int> = extractErrorCodes(normalizedText),
    ): String? {
        if (normalizedText.isBlank()) return null
        val code = extractedCodes.firstOrNull { it in DISCONNECT_CODES }
        if (code != null) return "error code: $code"
        if (containsRuleWithBoundary(normalizedText, "disconnected") &&
            (normalizedText.contains("check your internet") ||
                normalizedText.contains("reconnect") ||
                normalizedText.contains("try again") ||
                normalizedText.contains("unknown error") ||
                normalizedText.contains("error code") ||
                normalizedText.contains("code:") ||
                containsRuleWithBoundary(normalizedText, "leave"))
        ) {
            return "disconnected modal"
        }
        return null
    }

    private fun detectHomeScreen(normalizedText: String): Boolean {
        if (normalizedText.isBlank()) return false
        if (normalizedText.contains("roblox is now roblox-vng") ||
            normalizedText.contains("go to roblox-vng app")
        ) {
            return true
        }
        var markers = HOME_PHRASE_MARKERS.count { normalizedText.contains(it) }
        val seenWords = HashSet<String>(4)
        var wordStart = -1
        for (i in 0..normalizedText.length) {
            val isWordChar = i < normalizedText.length &&
                (normalizedText[i].isLetterOrDigit())
            if (isWordChar) {
                if (wordStart < 0) wordStart = i
            } else if (wordStart >= 0) {
                val token = normalizedText.substring(wordStart, i)
                if (token in HOME_WORD_MARKERS && seenWords.add(token)) {
                    markers++
                    if (markers >= 2) return true
                }
                wordStart = -1
            }
        }
        return markers >= 2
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
        val state = stateFor(cfg.packageName)
        if (isKick) {
            pruneWindow(state.recentKickTimestamps, nowMs, KICK_WINDOW_MS)
            state.recentKickTimestamps.addLast(nowMs)
            if (state.recentKickTimestamps.size >= MAX_KICKS_IN_WINDOW) {
                val kickCount = state.recentKickTimestamps.size
                Log.w(TAG, "Repeated kicks ($kickCount/$MAX_KICKS_IN_WINDOW in 10m via $sourceLabel) on ${cfg.packageName} — stopping monitoring")
                EventLogStore.record(
                    fullMessage = "Monitoring stopped: ${cfg.packageName} kicked $kickCount times within 10 min ($reason via $sourceLabel)",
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

        pruneWindow(state.recentRecoveryTimestamps, nowMs, RECOVERY_WINDOW_MS)
        if (state.recentRecoveryTimestamps.size >= MAX_RECOVERIES_IN_WINDOW) {
            Log.w(
                TAG,
                "Recovery limit exceeded (>$MAX_RECOVERIES_IN_WINDOW in 15m on ${cfg.packageName}; latest: $reason via $sourceLabel) — stopping monitoring"
            )
            EventLogStore.record(
                fullMessage = "Monitoring stopped: ${cfg.packageName} relaunched >$MAX_RECOVERIES_IN_WINDOW times within 15 min (latest: $reason via $sourceLabel)",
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

        state.recentRecoveryTimestamps.addLast(nowMs)
        return state.recentRecoveryTimestamps.size
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val pkg = event.packageName?.toString()
        val type = event.eventType

        if (!pkg.isNullOrBlank()) {
            activePackage = pkg
        }

        if (automatedResetInProgress || initialLaunchInProgress) return

        val cfg = ConfigStore.load(this)
        if (!cfg.enabled) return

        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            !pkg.isNullOrBlank() &&
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
        ) {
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

        val activeTargets = ConfigStore.activeTargets(cfg)
        val matchedTarget = if (!pkg.isNullOrBlank()) {
            activeTargets.firstOrNull { it.packageName == pkg }
        } else {
            null
        }

        // Fast event-driven wake-up when the foreground window changes away from Roblox
        // (for example, Roblox closed or crashed to Home or back to Hoho Rejoiner).
        if (type == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            !pkg.isNullOrBlank() &&
            matchedTarget == null &&
            wasTargetVisible &&
            !isPausedForSetupOrEdit()
        ) {
            wakeMonitorLoop()
            return
        }

        if (matchedTarget == null) return
        lastActiveTargetPackage = matchedTarget.packageName
        if (initialLaunchInProgress) return

        if (type != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
            type != AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
        ) return

        val now = System.currentTimeMillis()
        if (now - lastScanMs < EVENT_THROTTLE_MS) return
        lastScanMs = now

        val requiredChecks = cfg.confirmChecks.coerceIn(1, 3)
        val matchedPkg = matchedTarget.packageName
        if (!RejoinEngine.canRejoinNow(matchedPkg, cfg.rejoinCooldownSeconds) || recoveryInProgress || scanInProgress) return
        val activeRoot = rootInActiveWindow ?: run {
            stateFor(matchedPkg).consecutiveBad = 0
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
                val extractedCodes = extractErrorCodes(screenText)
                val banMatch = detectExplicitBan(screenText, extractedCodes)
                if (banMatch != null) {
                    withContext(Dispatchers.Main.immediate) {
                        val latestConfig = ConfigStore.load(this@RejoinAccessibilityService)
                        val target = ConfigStore.activeTargets(latestConfig)
                            .firstOrNull { it.packageName == matchedPkg }
                        if (latestConfig.enabled && target != null) {
                            handleExperienceBanDetected(
                                ConfigStore.toTargetConfig(latestConfig, target),
                                banMatch,
                                "dialog",
                            )
                        }
                    }
                    return@launch
                }
                val kickMatch = detectExplicitKick(screenText, extractedCodes)
                val matchedRule = kickMatch
                    ?: detectDisconnectCode(screenText, extractedCodes)
                    ?: if (screenText.isNotEmpty()) {
                        rules.badText.firstOrNull { containsRuleWithBoundary(screenText, it) }
                    } else {
                        null
                    }
                val shouldRecover = withContext(Dispatchers.Main.immediate) {
                    val targetState = stateFor(matchedPkg)
                    if (matchedRule == null) {
                        targetState.consecutiveBad = 0
                        false
                    } else {
                        targetState.consecutiveBad++
                        if (targetState.consecutiveBad >= requiredChecks &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow(matchedPkg, cfg.rejoinCooldownSeconds)
                        ) {
                            recoveryInProgress = true
                            acquiredRecovery = true
                            targetState.consecutiveBad = 0
                            true
                        } else {
                            false
                        }
                    }
                }
                if (!shouldRecover || matchedRule == null) return@launch

                withContext(Dispatchers.Main.immediate) {
                    val latestConfig = ConfigStore.load(this@RejoinAccessibilityService)
                    val target = ConfigStore.activeTargets(latestConfig)
                        .firstOrNull { it.packageName == matchedPkg }
                    if (latestConfig.enabled && target != null) {
                        performDisconnectRecovery(
                            cfg = ConfigStore.toTargetConfig(latestConfig, target),
                            matchedRule = matchedRule,
                            sourceLabel = "dialog",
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
     */
    private fun startPeriodicOcrLoop() {
        ocrLoopJob?.cancel()
        ocrLoopJob = serviceScope.launch {
            waitOrWake(1_500L)
            while (isActive) {
                val cfg = ConfigStore.load(this@RejoinAccessibilityService)
                if (!cfg.enabled) {
                    wasTargetVisible = false
                    multiWindowObserved = false
                    cloneStates.clear()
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
                    cloneStates.values.forEach { st ->
                        st.consecutiveOcrBad = 0
                        st.consecutiveAbsent = 0
                        st.consecutiveHomeScans = 0
                        st.loadingScreenSinceMs = 0L
                        st.consecutiveLoadingScans = 0
                    }
                    ScreenOcrHelper.release()
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                if (automatedResetInProgress || initialLaunchInProgress) {
                    waitOrWake(600L)
                    continue
                }

                val healthyDelayMs = cfg.ocrIntervalSeconds.coerceIn(3, 120) * 1_000L
                val suspectDelayMs = (healthyDelayMs / 2).coerceIn(2_000L, 8_000L)
                val absenceDelayMs = cfg.absenceCheckSeconds.coerceIn(2, 60) * 1_000L
                val requiredChecks = cfg.confirmChecks.coerceIn(1, 3)

                val activeTargets = ConfigStore.activeTargets(cfg)
                val targetPkgSet = activeTargets.map { it.packageName }.toSet()
                val lookup = findAllTargetWindows(targetPkgSet)
                val visibleMap = lookup.visible
                if (visibleMap.size >= 2) {
                    multiWindowObserved = true
                }
                val trackEachCloneIndividually = activeTargets.size > 1 &&
                    (multiWindowObserved || RejoinEngine.supportsFreeformMultiWindow(this@RejoinAccessibilityService))

                // Update state for every currently visible clone.
                for ((pkg, winInfo) in visibleMap) {
                    val st = stateFor(pkg)
                    st.wasVisible = true
                    st.consecutiveAbsent = 0
                    st.lastBounds = Rect(winInfo.bounds)
                }

                // In multi-window / floating mode, check if any individual clone closed
                // even while other clones remain visible on screen.
                if (trackEachCloneIndividually && visibleMap.isNotEmpty() && !isPausedForSetupOrEdit() && !recoveryInProgress) {
                    var relaunchedMissing = false
                    var stoppedByLimit = false
                    for ((index, target) in activeTargets.withIndex()) {
                        if (visibleMap.containsKey(target.packageName)) continue
                        val st = stateFor(target.packageName)
                        val justDisappeared = st.wasVisible
                        st.wasVisible = false
                        st.consecutiveOcrBad = 0
                        if (!justDisappeared &&
                            RejoinEngine.millisSinceLastLaunch(target.packageName) < COLD_LAUNCH_GRACE_MS
                        ) {
                            st.consecutiveAbsent = 0
                            continue
                        }
                        if (!RejoinEngine.canRejoinNow(target.packageName, cfg.rejoinCooldownSeconds)) {
                            continue
                        }
                        st.consecutiveAbsent++
                        Log.i(
                            TAG,
                            "Clone ${target.packageName} not visible (absence check ${st.consecutiveAbsent}/$requiredChecks)"
                        )
                        if (st.consecutiveAbsent < requiredChecks) continue

                        st.consecutiveAbsent = 0
                        recoveryInProgress = true
                        try {
                            val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                            val latestTarget = ConfigStore.activeTargets(latestCfg).firstOrNull {
                                it.packageName == target.packageName
                            }
                            if (latestCfg.enabled && latestTarget != null && !isPausedForSetupOrEdit()) {
                                val latestTargetCfg = ConfigStore.toTargetConfig(latestCfg, latestTarget)
                                val recoveryCount = consumeRecoveryBudgetOrStop(
                                    cfg = latestTargetCfg,
                                    reason = "Roblox closed",
                                    sourceLabel = "absence",
                                    isKick = false,
                                )
                                if (recoveryCount == null) {
                                    stoppedByLimit = true
                                } else {
                                    val bounds = st.lastBounds ?: RejoinEngine.computeFreeformBounds(
                                        this@RejoinAccessibilityService,
                                        index,
                                        activeTargets.size,
                                    )
                                    updateStatusBadge(
                                        StatusOverlayManager.State.RECOVERING,
                                        "${latestTargetCfg.packageName} closed — relaunching ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW)",
                                    )
                                    EventLogStore.record(
                                        fullMessage = "Roblox closed — relaunching ${latestTargetCfg.packageName} ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                        hudMessage = "Closed ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW) -> launch",
                                    )
                                    val launched = RejoinEngine.launchDeeplink(
                                        ctx = this@RejoinAccessibilityService,
                                        cfg = latestTargetCfg,
                                        clearTask = true,
                                        webhookMessage = "Roblox closed — relaunched ${latestTargetCfg.packageName} ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                        launchBounds = bounds,
                                    )
                                    if (launched) {
                                        EventLogStore.record(
                                            fullMessage = "Relaunched ${latestTargetCfg.packageName}",
                                            hudMessage = "Relaunched ${latestTargetCfg.packageName}",
                                        )
                                        updateStatusBadge(
                                            StatusOverlayManager.State.STARTING,
                                            "Relaunched ${latestTargetCfg.packageName}",
                                        )
                                    } else {
                                        EventLogStore.record(
                                            fullMessage = "Relaunch blocked for ${latestTargetCfg.packageName} — allow Display Over Other Apps",
                                            hudMessage = "Relaunch blocked",
                                        )
                                        updateStatusBadge(
                                            StatusOverlayManager.State.ISSUE,
                                            "Launch blocked (allow overlay)",
                                        )
                                    }
                                    relaunchedMissing = true
                                }
                            }
                        } catch (e: Exception) {
                            Log.w(TAG, "Clone absence relaunch error for ${target.packageName}", e)
                        } finally {
                            recoveryInProgress = false
                        }
                        break
                    }
                    if (stoppedByLimit) {
                        waitOrWake(OCR_INTERVAL_IDLE_MS)
                        continue
                    }
                    if (relaunchedMissing) {
                        waitOrWake(MULTI_CLONE_LAUNCH_STAGGER_MS)
                        continue
                    }
                }

                if (visibleMap.isEmpty()) {
                    val relaunchIndex = activeTargets.indexOfFirst {
                        it.packageName == lastActiveTargetPackage
                    }.takeIf { it >= 0 } ?: 0
                    val relaunchTarget = activeTargets[relaunchIndex]
                    val relaunchCfg = ConfigStore.toTargetConfig(cfg, relaunchTarget)
                    val relaunchState = stateFor(relaunchTarget.packageName)
                    if (lookup.sawUnreadableAppWindow && wasTargetVisible && consecutiveUnreadable < 2) {
                        // Brief transient surface/rotation transition where win.root is null;
                        // cap deferral to 2 ticks so permanently unreadable multi-display windows
                        // on Android 15 never suppress crash recovery indefinitely.
                        consecutiveUnreadable++
                        waitOrWake(absenceDelayMs.coerceAtMost(2_500L))
                        continue
                    }
                    consecutiveUnreadable = 0
                    val justDisappeared = wasTargetVisible
                    wasTargetVisible = false
                    cloneStates.values.forEach { st ->
                        st.wasVisible = false
                        st.consecutiveOcrBad = 0
                    }
                    ScreenOcrHelper.release()

                    // Do not yank the user away while they are inside Android Settings
                    // or actively touching Hoho Rejoiner to edit settings.
                    if (isPausedForSetupOrEdit()) {
                        relaunchState.consecutiveAbsent = 0
                        updateStatusBadge(StatusOverlayManager.State.WAITING, "Paused while in settings")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    // While Roblox is still cold-starting from a recent launch request
                    // (it hasn't become visible yet), give it up to COLD_LAUNCH_GRACE_MS
                    // so Fast mode never double-launches mid-startup.
                    if (!justDisappeared && RejoinEngine.millisSinceLastLaunch(relaunchTarget.packageName) < COLD_LAUNCH_GRACE_MS) {
                        relaunchState.consecutiveAbsent = 0
                        updateStatusBadge(StatusOverlayManager.State.STARTING, "Waiting for Roblox…")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    if (recoveryInProgress || !RejoinEngine.canRejoinNow(relaunchTarget.packageName, cfg.rejoinCooldownSeconds)) {
                        updateStatusBadge(StatusOverlayManager.State.WAITING, "Cooldown active…")
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    relaunchState.consecutiveAbsent++
                    Log.i(
                        TAG,
                        "Target ${relaunchCfg.packageName} not visible (absence check ${relaunchState.consecutiveAbsent}/$requiredChecks)"
                    )
                    if (relaunchState.consecutiveAbsent < requiredChecks) {
                        updateStatusBadge(
                            StatusOverlayManager.State.WAITING,
                            "Roblox closed (${relaunchState.consecutiveAbsent}/$requiredChecks)",
                        )
                        waitOrWake(absenceDelayMs)
                        continue
                    }

                    var stoppedByLimit = false
                    recoveryInProgress = true
                    relaunchState.consecutiveAbsent = 0
                    try {
                        val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                        val latestTargets = ConfigStore.activeTargets(latestCfg)
                        val latestIdx = latestTargets.indexOfFirst {
                            it.packageName == relaunchTarget.packageName
                        }.takeIf { it >= 0 } ?: 0
                        val latestTarget = latestTargets[latestIdx]
                        val latestTargetCfg = ConfigStore.toTargetConfig(latestCfg, latestTarget)
                        if (latestCfg.enabled && !isPausedForSetupOrEdit()) {
                            val recoveryCount = consumeRecoveryBudgetOrStop(
                                cfg = latestTargetCfg,
                                reason = "Roblox closed",
                                sourceLabel = "absence",
                                isKick = false,
                            )
                            if (recoveryCount == null) {
                                stoppedByLimit = true
                            } else {
                                Log.i(
                                    TAG,
                                    "Target ${latestTargetCfg.packageName} absent (check $requiredChecks/$requiredChecks) - relaunching ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)"
                                )
                                updateStatusBadge(
                                    StatusOverlayManager.State.RECOVERING,
                                    "Roblox closed — relaunching ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW)",
                                )
                                EventLogStore.record(
                                    fullMessage = "Roblox closed — relaunching ${latestTargetCfg.packageName} ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                    hudMessage = "Closed ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW) -> launch",
                                )
                                val bounds = if (latestTargets.size > 1) {
                                    relaunchState.lastBounds ?: RejoinEngine.computeFreeformBounds(
                                        this@RejoinAccessibilityService,
                                        latestIdx,
                                        latestTargets.size,
                                    )
                                } else {
                                    null
                                }
                                val launched = RejoinEngine.launchDeeplink(
                                    ctx = this@RejoinAccessibilityService,
                                    cfg = latestTargetCfg,
                                    clearTask = true,
                                    webhookMessage = "Roblox closed — relaunched ${latestTargetCfg.packageName} ($recoveryCount/$MAX_RECOVERIES_IN_WINDOW in 15m)",
                                    launchBounds = bounds,
                                )
                                if (launched) {
                                    EventLogStore.record(
                                        fullMessage = "Relaunched ${latestTargetCfg.packageName}",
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

                // Select one visible Roblox target in round-robin order for OCR.
                val visibleTargets = activeTargets.filter { visibleMap.containsKey(it.packageName) }
                val rrIdx = roundRobinIndex % visibleTargets.size
                val matchedTarget = visibleTargets[rrIdx]
                roundRobinIndex = (rrIdx + 1) % visibleTargets.size
                val targetWin = visibleMap.getValue(matchedTarget.packageName)
                val targetState = stateFor(matchedTarget.packageName)

                // Target Roblox window is visible.
                lastActiveTargetPackage = matchedTarget.packageName
                val activeTargetCfg = ConfigStore.toTargetConfig(cfg, matchedTarget)
                wasTargetVisible = true
                targetState.consecutiveAbsent = 0
                consecutiveUnreadable = 0

                if (recoveryInProgress || !RejoinEngine.canRejoinNow(matchedTarget.packageName, cfg.rejoinCooldownSeconds)) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                val runningSummary = if (activeTargets.size > 1) {
                    "${visibleMap.size}/${activeTargets.size} clones running · OK"
                } else {
                    "Roblox running · OK"
                }

                if (!cfg.ocrEnabled) {
                    targetState.consecutiveOcrBad = 0
                    targetState.loadingScreenSinceMs = 0L
                    targetState.consecutiveLoadingScans = 0
                    ScreenOcrHelper.release()
                    updateStatusBadge(StatusOverlayManager.State.RUNNING, "$runningSummary (OCR off)")
                    waitOrWake(healthyDelayMs)
                    continue
                }

                val rules = ConfigStore.loadRules(this@RejoinAccessibilityService)
                val ocr = ScreenOcrHelper.scanScreen(
                    service = this@RejoinAccessibilityService,
                    displayId = targetWin.displayId,
                    centerCrop = cfg.ocrCenterCrop,
                    windowBounds = if (visibleMap.size > 1 || multiWindowObserved) targetWin.bounds else null,
                )

                val ocrText = ocr?.fullText.orEmpty()
                val ocrCodes = if (ocrText.isNotBlank()) extractErrorCodes(ocrText) else emptyList()
                val banMatch = if (ocrText.isNotBlank()) detectExplicitBan(ocrText, ocrCodes) else null
                if (banMatch != null) {
                    targetState.consecutiveOcrBad = 0
                    targetState.consecutiveHomeScans = 0
                    handleExperienceBanDetected(activeTargetCfg, banMatch, "OCR")
                    waitOrWake(OCR_INTERVAL_IDLE_MS)
                    continue
                }

                val kickMatch = if (ocrText.isNotBlank()) detectExplicitKick(ocrText, ocrCodes) else null
                val matchedRule = kickMatch
                    ?: if (ocrText.isNotBlank()) detectDisconnectCode(ocrText, ocrCodes) else null
                    ?: if (ocrText.isNotBlank()) {
                        rules.badText.firstOrNull { containsRuleWithBoundary(ocrText, it) }
                    } else {
                        null
                    }

                if (matchedRule == null) {
                    targetState.consecutiveOcrBad = 0
                    val isLoadingScreen = ocrText.isNotBlank() &&
                        LOADING_STALL_MARKERS.any { ocrText.contains(it) }
                    if (isLoadingScreen) {
                        targetState.consecutiveHomeScans = 0
                        val nowMs = System.currentTimeMillis()
                        if (targetState.loadingScreenSinceMs == 0L) {
                            targetState.loadingScreenSinceMs = nowMs
                        }
                        targetState.consecutiveLoadingScans++
                        val elapsedMs = nowMs - targetState.loadingScreenSinceMs
                        if (targetState.consecutiveLoadingScans >= LOADING_STALL_MIN_SCANS &&
                            elapsedMs >= LOADING_STALL_TIMEOUT_MS &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow(matchedTarget.packageName, cfg.rejoinCooldownSeconds)
                        ) {
                            targetState.loadingScreenSinceMs = 0L
                            targetState.consecutiveLoadingScans = 0
                            recoveryInProgress = true
                            try {
                                val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                                val latestTarget = ConfigStore.activeTargets(latestCfg).firstOrNull {
                                    it.packageName == matchedTarget.packageName
                                }
                                if (latestCfg.enabled && latestTarget != null) {
                                    performDisconnectRecovery(
                                        cfg = ConfigStore.toTargetConfig(latestCfg, latestTarget),
                                        matchedRule = "loading stall (${elapsedMs / 1000L}s)",
                                        sourceLabel = "OCR",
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
                        targetState.loadingScreenSinceMs = 0L
                        targetState.consecutiveLoadingScans = 0
                    }

                    if (RejoinEngine.millisSinceLastLaunch(matchedTarget.packageName) >= COLD_LAUNCH_GRACE_MS &&
                        detectHomeScreen(ocrText)
                    ) {
                        targetState.consecutiveHomeScans++
                        val homeChecksNeeded = requiredChecks.coerceAtLeast(2)
                        if (targetState.consecutiveHomeScans >= homeChecksNeeded &&
                            !recoveryInProgress &&
                            RejoinEngine.canRejoinNow(matchedTarget.packageName, cfg.rejoinCooldownSeconds)
                        ) {
                            targetState.consecutiveHomeScans = 0
                            recoveryInProgress = true
                            try {
                                val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                                val latestTarget = ConfigStore.activeTargets(latestCfg).firstOrNull {
                                    it.packageName == matchedTarget.packageName
                                }
                                if (latestCfg.enabled && latestTarget != null) {
                                    performDisconnectRecovery(
                                        cfg = ConfigStore.toTargetConfig(latestCfg, latestTarget),
                                        matchedRule = "Roblox Home screen",
                                        sourceLabel = "OCR",
                                    )
                                }
                            } catch (e: Exception) {
                                Log.w(TAG, "Home screen recovery error", e)
                                EventLogStore.record(
                                    fullMessage = "Home screen recovery error: ${e.message ?: "unknown"}",
                                    hudMessage = "Recovery error",
                                )
                            } finally {
                                recoveryInProgress = false
                            }
                            waitOrWake((cfg.rejoinCooldownSeconds * 1_000L).coerceAtLeast(COLD_LAUNCH_GRACE_MS))
                            continue
                        }
                        updateStatusBadge(
                            StatusOverlayManager.State.RECOVERING,
                            "On Home screen (${targetState.consecutiveHomeScans}/$homeChecksNeeded)…",
                        )
                        waitOrWake(suspectDelayMs)
                        continue
                    } else {
                        targetState.consecutiveHomeScans = 0
                    }

                    updateStatusBadge(StatusOverlayManager.State.RUNNING, runningSummary)
                    val nextDelay = if (visibleTargets.size > 1) {
                        (healthyDelayMs / visibleTargets.size).coerceAtLeast(2_500L)
                    } else {
                        healthyDelayMs
                    }
                    waitOrWake(nextDelay)
                    continue
                }

                targetState.loadingScreenSinceMs = 0L
                targetState.consecutiveLoadingScans = 0
                targetState.consecutiveHomeScans = 0

                targetState.consecutiveOcrBad++
                Log.i(
                    TAG,
                    "Screen OCR detected '$matchedRule' for ${matchedTarget.packageName} on display=${targetWin.displayId} (check ${targetState.consecutiveOcrBad}/$requiredChecks)"
                )

                if (targetState.consecutiveOcrBad < requiredChecks) {
                    updateStatusBadge(
                        StatusOverlayManager.State.RECOVERING,
                        "Confirming issue (${targetState.consecutiveOcrBad}/$requiredChecks)…",
                    )
                    waitOrWake(suspectDelayMs)
                    continue
                }

                if (recoveryInProgress || !RejoinEngine.canRejoinNow(matchedTarget.packageName, cfg.rejoinCooldownSeconds)) {
                    waitOrWake(suspectDelayMs)
                    continue
                }

                recoveryInProgress = true
                targetState.consecutiveOcrBad = 0
                try {
                    val latestCfg = ConfigStore.load(this@RejoinAccessibilityService)
                    val latestTarget = ConfigStore.activeTargets(latestCfg).firstOrNull {
                        it.packageName == matchedTarget.packageName
                    }
                    if (latestCfg.enabled && latestTarget != null) {
                        performDisconnectRecovery(
                            cfg = ConfigStore.toTargetConfig(latestCfg, latestTarget),
                            matchedRule = matchedRule,
                            sourceLabel = "OCR",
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

    private fun isNetworkAvailable(): Boolean {
        return try {
            val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return true
            val network = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(network) ?: return false
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        } catch (_: Exception) {
            // Fail open on OEMs that restrict ConnectivityManager queries.
            true
        }
    }

    /**
     * Full disconnect recovery pipeline (no flaky Reconnect button taps, never clears storage/cache):
     *  1. Checks internet connectivity first so offline phones pause in "Waiting for network"
     *     instead of burning the 5-in-15m recovery budget.
     *  2. Force-stops Roblox cleanly via automated Android App Info.
     *  3. Relaunches the saved experience fresh with FLAG_ACTIVITY_CLEAR_TASK.
     *  4. Logs every real step accurately into [EventLogStore].
     */
    private suspend fun performDisconnectRecovery(
        cfg: RejoinConfig,
        matchedRule: String,
        sourceLabel: String,
        isKick: Boolean = false,
    ) {
        if (!isNetworkAvailable()) {
            Log.i(TAG, "Device offline — deferring recovery for '$matchedRule' until network returns")
            updateStatusBadge(
                StatusOverlayManager.State.WAITING,
                "Waiting for network…",
            )
            return
        }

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
        automatedResetInProgress = true
        try {
            val res = withTimeoutOrNull(12_000L) {
                AppResetHelper.forceStopViaAppInfo(
                    service = this@RejoinAccessibilityService,
                    targetPackage = cfg.packageName,
                    isStillEnabled = { ConfigStore.load(this@RejoinAccessibilityService).enabled },
                )
            }
            if (res == null) {
                Log.w(TAG, "App Info force-stop hit 12s safety timeout — falling back to fresh launch")
            } else if (res.aborted) {
                Log.i(TAG, "Force-stop aborted because monitoring was stopped")
                return
            } else {
                forceStopped = res.forceStopped
            }
        } finally {
            automatedResetInProgress = false
        }

        if (forceStopped) {
            Log.i(TAG, "App Info force-stop succeeded for ${cfg.packageName}")
            EventLogStore.record(
                fullMessage = "Force-stopped Roblox",
                hudMessage = "Force-stopped Roblox",
            )
        } else {
            Log.w(TAG, "App Info force-stop skipped/unconfirmed for ${cfg.packageName} — falling back to Home + fresh task relaunch")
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

        val latestCfg = ConfigStore.load(this)
        if (!latestCfg.enabled) return
        val latestTargets = ConfigStore.activeTargets(latestCfg)
        val targetIdx = latestTargets.indexOfFirst { it.packageName == cfg.packageName }
        val relaunchCfg = if (targetIdx >= 0) {
            ConfigStore.toTargetConfig(latestCfg, latestTargets[targetIdx])
        } else {
            cfg
        }
        val bounds = if (latestTargets.size > 1) {
            stateFor(relaunchCfg.packageName).lastBounds ?: RejoinEngine.computeFreeformBounds(
                this,
                targetIdx.coerceAtLeast(0),
                latestTargets.size,
            )
        } else {
            null
        }

        val resetDetail = if (forceStopped) "force-stopped" else "fresh launch"

        val launched = RejoinEngine.launchDeeplink(
            ctx = this,
            cfg = relaunchCfg,
            clearTask = true,
            webhookMessage = "Detected '$matchedRule' ($sourceLabel) -> $resetDetail -> relaunched ${relaunchCfg.packageName}",
            launchBounds = bounds,
        )
        if (launched) {
            stateFor(relaunchCfg.packageName).wasVisible = false
            if (latestTargets.size <= 1) {
                wasTargetVisible = false
            }
            Log.i(TAG, "Relaunched ${relaunchCfg.packageName} ($resetDetail)")
            EventLogStore.record(
                fullMessage = "Relaunched ${relaunchCfg.packageName} ($resetDetail)",
                hudMessage = "Relaunched ${relaunchCfg.packageName}",
            )
            updateStatusBadge(StatusOverlayManager.State.STARTING, "Relaunched ${relaunchCfg.packageName}")
        } else {
            Log.w(TAG, "Automatic disconnect relaunch failed for ${relaunchCfg.packageName}")
            EventLogStore.record(
                fullMessage = "Relaunch failed for ${relaunchCfg.packageName} — allow Display Over Other Apps",
                hudMessage = "Relaunch blocked",
            )
            updateStatusBadge(StatusOverlayManager.State.ISSUE, "Launch blocked (allow overlay)")
        }
    }

    private fun extractSafeRuleTag(matchedRule: String): String {
        val code = RULE_CODE_REGEX.find(matchedRule)?.groupValues?.getOrNull(1)
        if (code != null) return "#$code"
        return "popup"
    }

    /**
     * Locates all visible application windows hosting any package in [targetPackages]
     * across all displays, filtering out non-application and tiny/zero-size zombie windows.
     */
    private fun findAllTargetWindows(targetPackages: Set<String>): MultiWindowLookupResult {
        var sawAnyWindow = false
        var sawUnreadableAppWindow = false
        val found = LinkedHashMap<String, TargetWindowInfo>()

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
                        if (pkg == null || pkg !in targetPackages) continue

                        val bounds = Rect()
                        win.getBoundsInScreen(bounds)
                        if (bounds.width() < 50 || bounds.height() < 50) continue

                        found.putIfAbsent(pkg, TargetWindowInfo(displayId = displayId, bounds = bounds))
                        activePackage = pkg
                        activeDisplayId = displayId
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
                    if (pkg == null || pkg !in targetPackages) continue

                    val bounds = Rect()
                    win.getBoundsInScreen(bounds)
                    if (bounds.width() < 50 || bounds.height() < 50) continue

                    found.putIfAbsent(pkg, TargetWindowInfo(displayId = Display.DEFAULT_DISPLAY, bounds = bounds))
                    activePackage = pkg
                }
            }
            if (sawAnyWindow && !sawUnreadableAppWindow && found.isEmpty()) {
                if (activePackage in targetPackages) {
                    activePackage = null
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Window inspection fallback", e)
        }
        return MultiWindowLookupResult(
            visible = found,
            sawUnreadableAppWindow = sawUnreadableAppWindow,
        )
    }

    private fun isPausedForSetupOrEdit(): Boolean {
        if (automatedResetInProgress) return false
        val recentlyEditedOurUi =
            System.currentTimeMillis() - lastUserEditMs < USER_EDIT_GRACE_MS
        var sawFocused = false
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = windowsOnAllDisplays
                val latestActivePkg = activePackage
                for (i in 0 until perDisplay.size()) {
                    val displayId = perDisplay.keyAt(i)
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        if (!win.isFocused || win.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                        sawFocused = true
                        val root = try { win.root } catch (_: Exception) { null }
                        val pkg = try { root?.packageName?.toString() } catch (_: Exception) { null }
                        root.recycleCompat()
                        if (pkg == null) continue
                        if (pkg == packageName && recentlyEditedOurUi) {
                            return true
                        }
                        // On Android 15 multi-display, each display can report a focused window;
                        // only treat Settings as pausing recovery if it is on the active display
                        // or matches the most recent accessibility event package.
                        if (pkg in SETUP_PACKAGES &&
                            (latestActivePkg == null || latestActivePkg in SETUP_PACKAGES || displayId == activeDisplayId)
                        ) {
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

    private fun collectText(node: AccessibilityNodeInfo?): String {
        if (node == null) return ""
        val sb = StringBuilder(256)
        collectTextInto(node, sb, depth = 0, budget = intArrayOf(0))
        return if (sb.length > 3000) sb.substring(0, 3000) else sb.toString()
    }

    private fun collectTextInto(
        node: AccessibilityNodeInfo?,
        sb: StringBuilder,
        depth: Int,
        budget: IntArray,
    ) {
        if (node == null || depth > 10 || budget[0] >= 150 || sb.length >= 3000) return
        budget[0]++
        try {
            node.text?.let { sb.append(it).append(' ') }
            node.contentDescription?.let { sb.append(it).append(' ') }
            for (i in 0 until node.childCount) {
                if (budget[0] >= 150 || sb.length >= 3000) break
                val child = node.getChild(i) ?: continue
                try {
                    collectTextInto(child, sb, depth + 1, budget)
                } catch (e: Exception) {
                    Log.d(TAG, "Accessibility node changed during text scan", e)
                } finally {
                    child.recycleCompat()
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Accessibility tree unavailable", e)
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
            val largeIcon = notificationLargeIcon ?: try {
                BitmapFactory.decodeResource(resources, R.drawable.hoho_logo).also {
                    notificationLargeIcon = it
                }
            } catch (_: Exception) {
                null
            }
            val notif: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
                .setContentTitle(getString(R.string.notification_title))
                .setContentText(statusLine)
                .setSubText("Hoho Hub")
                .setSmallIcon(R.drawable.ic_stat_hoho)
                .setLargeIcon(largeIcon)
                .setColor(0xFF0EA5E9.toInt())
                .setContentIntent(openAppPi)
                .addAction(R.drawable.ic_stop_square, "Stop monitoring", stopPi)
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
