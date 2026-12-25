package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import kotlinx.coroutines.delay
import java.util.Locale

/**
 * Automates a clean Force Stop of the target Roblox package on non-root Android
 * devices via Android's App Info settings page, then exits Settings so the caller
 * can launch Roblox fresh.
 *
 * Safety guarantees:
 *  - Force-stop ONLY: never opens Storage & cache and strictly forbids clicking any
 *    destructive or storage-related action ("clear data", "clear storage", "clear cache",
 *    "storage", "delete", "uninstall", "archive", "disable", "manage space") so Roblox
 *    login and app data can never be touched.
 *  - Checks [isStillEnabled] before every step so stopping monitoring aborts immediately.
 *  - Always bounded by tight timeouts; if an OEM skin uses unfamiliar labels, returns
 *    cleanly and lets the caller fall back to a Home + fresh CLEAR_TASK relaunch.
 */
object AppResetHelper {
    private const val TAG = "HohoReset"

    data class ForceStopResult(
        val forceStopped: Boolean,
        val aborted: Boolean = false,
    )

    private val SETTINGS_PACKAGES = setOf(
        "com.android.settings",
        "com.android.settings.intelligence",
        "com.miui.securitycenter",
        "com.oplus.appdetail",
        "com.coloros.appdetail",
        "com.samsung.android.lool",
        "com.vivo.appmanager",
        "com.huawei.systemmanager",
        "com.hihonor.systemmanager",
    )

    private val FORCE_STOP_VIEW_IDS = setOf(
        "force_stop_button",
        "right_button",
        "button3",
    )

    private val CONFIRM_VIEW_IDS = setOf(
        "button1",
    )

    private val FORBIDDEN_ACTION_WORDS = listOf(
        "uninstall",
        "archive",
        "storage",
        "clear data",
        "clear storage",
        "clear cache",
        "delete",
        "erase",
        "manage space",
        "disable",
        "remove",
        "all data",
    )

    private val FORCE_STOP_LABELS = listOf(
        "force stop",
        "end now",
    )

    private val EXACT_CONFIRM_LABELS = setOf(
        "ok",
        "confirm",
    )

    private val BUTTON_ONLY_CONFIRM_LABELS = setOf(
        "force stop",
        "stop",
    )

    private val CONFIRM_STOP_LABELS = listOf(
        "ok",
        "confirm",
        "force stop",
        "stop",
    )

    suspend fun forceStopViaAppInfo(
        service: AccessibilityService,
        targetPackage: String,
        isStillEnabled: () -> Boolean,
    ): ForceStopResult {
        if (!isStillEnabled()) return ForceStopResult(forceStopped = false, aborted = true)

        val opened = try {
            val intent = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:$targetPackage")
            ).apply {
                addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or
                        Intent.FLAG_ACTIVITY_CLEAR_TASK or
                        Intent.FLAG_ACTIVITY_CLEAR_TOP or
                        Intent.FLAG_ACTIVITY_NO_ANIMATION or
                        Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS
                )
            }
            service.startActivity(intent)
            true
        } catch (e: Exception) {
            Log.w(TAG, "Could not open App Info for $targetPackage", e)
            false
        }

        if (!opened) {
            return ForceStopResult(forceStopped = false)
        }

        if (!waitForSettingsWindow(service, timeoutMs = 3_000L, isStillEnabled = isStillEnabled)) {
            Log.w(TAG, "Timed out waiting for App Info screen")
            return ForceStopResult(
                forceStopped = false,
                aborted = !isStillEnabled(),
            )
        }
        delay(220L)

        var forceStopped = false
        val forceStopOutcome = waitAndClickForceStop(
            service = service,
            timeoutMs = 3_000L,
            isStillEnabled = isStillEnabled,
        )
        when (forceStopOutcome) {
            ClickOutcome.CLICKED -> {
                delay(300L)
                val confirmed = waitAndClickConfirm(
                    service = service,
                    timeoutMs = 2_400L,
                    isStillEnabled = isStillEnabled,
                )
                forceStopped = confirmed
                if (confirmed) {
                    Log.i(TAG, "Force-stopped $targetPackage via App Info")
                    delay(400L)
                } else {
                    // Some OEM skins stop immediately without a confirmation dialog; check if
                    // Force stop is now disabled.
                    val recheck = clickMatchingControl(
                        service = service,
                        allowedLabels = FORCE_STOP_LABELS,
                        exactOnly = false,
                        dryRunCheckDisabled = true,
                    )
                    if (recheck == ClickOutcome.FOUND_DISABLED) {
                        Log.i(TAG, "Force-stopped $targetPackage via App Info (no dialog)")
                        forceStopped = true
                    } else {
                        Log.w(TAG, "Force stop confirmation dialog was not found")
                    }
                }
            }
            ClickOutcome.FOUND_DISABLED -> {
                Log.i(TAG, "$targetPackage Force stop button already disabled (already stopped)")
                forceStopped = true
            }
            ClickOutcome.NOT_FOUND -> {
                Log.w(TAG, "Force stop button not found on App Info screen")
            }
        }

        if (!isStillEnabled()) {
            return ForceStopResult(forceStopped = forceStopped, aborted = true)
        }

        // Leave Settings cleanly before relaunching Roblox.
        try {
            service.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME)
        } catch (_: Exception) {
        }
        delay(400L)

        return ForceStopResult(
            forceStopped = forceStopped,
            aborted = !isStillEnabled(),
        )
    }

    private enum class ClickOutcome {
        CLICKED,
        FOUND_DISABLED,
        NOT_FOUND,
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

    private suspend fun waitForSettingsWindow(
        service: AccessibilityService,
        timeoutMs: Long,
        isStillEnabled: () -> Boolean,
    ): Boolean {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline && isStillEnabled()) {
            val roots = collectSettingsRoots(service, includeSystemDialogs = false)
            val ready = roots.isNotEmpty()
            roots.forEach { it.recycleCompat() }
            if (ready) return true
            delay(180L)
        }
        return false
    }

    private suspend fun waitAndClickForceStop(
        service: AccessibilityService,
        timeoutMs: Long,
        isStillEnabled: () -> Boolean,
    ): ClickOutcome {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline && isStillEnabled()) {
            val outcome = clickMatchingControl(
                service = service,
                allowedLabels = FORCE_STOP_LABELS,
                exactOnly = false,
            )
            if (outcome == ClickOutcome.CLICKED || outcome == ClickOutcome.FOUND_DISABLED) {
                return outcome
            }
            delay(200L)
        }
        return ClickOutcome.NOT_FOUND
    }

    private suspend fun waitAndClickConfirm(
        service: AccessibilityService,
        timeoutMs: Long,
        isStillEnabled: () -> Boolean,
    ): Boolean {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline && isStillEnabled()) {
            val roots = collectSettingsRoots(service, includeSystemDialogs = true)
            var clicked = false
            try {
                for (root in roots) {
                    val outcome = findAndClickInTree(
                        node = root,
                        allowedLabels = CONFIRM_STOP_LABELS,
                        exactOnly = true,
                        confirmDialogMode = true,
                        dryRunCheckDisabled = false,
                    )
                    if (outcome == ClickOutcome.CLICKED) {
                        clicked = true
                        break
                    }
                }
            } finally {
                roots.forEach { it.recycleCompat() }
            }
            if (clicked) return true
            delay(180L)
        }
        return false
    }

    private fun clickMatchingControl(
        service: AccessibilityService,
        allowedLabels: List<String>,
        exactOnly: Boolean,
        dryRunCheckDisabled: Boolean = false,
    ): ClickOutcome {
        val roots = collectSettingsRoots(service, includeSystemDialogs = false)
        try {
            var sawDisabled = false
            for (root in roots) {
                val res = findAndClickInTree(
                    node = root,
                    allowedLabels = allowedLabels,
                    exactOnly = exactOnly,
                    confirmDialogMode = false,
                    dryRunCheckDisabled = dryRunCheckDisabled,
                )
                if (res == ClickOutcome.CLICKED) return ClickOutcome.CLICKED
                if (res == ClickOutcome.FOUND_DISABLED) sawDisabled = true
            }
            return if (sawDisabled) ClickOutcome.FOUND_DISABLED else ClickOutcome.NOT_FOUND
        } finally {
            roots.forEach { it.recycleCompat() }
        }
    }

    private fun collectSettingsRoots(
        service: AccessibilityService,
        includeSystemDialogs: Boolean,
    ): List<AccessibilityNodeInfo> {
        val result = ArrayList<AccessibilityNodeInfo>()
        try {
            val active = service.rootInActiveWindow
            if (active != null) {
                val pkg = active.packageName?.toString().orEmpty()
                if (isAllowedResetPackage(pkg, includeSystemDialogs)) {
                    result.add(active)
                } else {
                    active.recycleCompat()
                }
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val perDisplay = service.windowsOnAllDisplays
                for (i in 0 until perDisplay.size()) {
                    val winList = perDisplay.valueAt(i) ?: continue
                    for (win in winList) {
                        if (win.type != AccessibilityWindowInfo.TYPE_APPLICATION &&
                            !(includeSystemDialogs && win.type == AccessibilityWindowInfo.TYPE_SYSTEM)
                        ) continue
                        val root = try { win.root } catch (_: Exception) { null } ?: continue
                        val pkg = root.packageName?.toString().orEmpty()
                        if (isAllowedResetPackage(pkg, includeSystemDialogs)) {
                            result.add(root)
                        } else {
                            root.recycleCompat()
                        }
                    }
                }
            } else {
                for (win in service.windows) {
                    if (win.type != AccessibilityWindowInfo.TYPE_APPLICATION &&
                        !(includeSystemDialogs && win.type == AccessibilityWindowInfo.TYPE_SYSTEM)
                    ) continue
                    val root = try { win.root } catch (_: Exception) { null } ?: continue
                    val pkg = root.packageName?.toString().orEmpty()
                    if (isAllowedResetPackage(pkg, includeSystemDialogs)) {
                        result.add(root)
                    } else {
                        root.recycleCompat()
                    }
                }
            }
        } catch (_: Exception) {
        }
        return result
    }

    private fun isAllowedResetPackage(pkg: String, includeSystemDialogs: Boolean): Boolean {
        if (pkg.isBlank()) return false
        if (includeSystemDialogs && pkg == "android") return true
        return pkg in SETTINGS_PACKAGES
    }

    private fun findAndClickInTree(
        node: AccessibilityNodeInfo?,
        allowedLabels: List<String>,
        exactOnly: Boolean,
        confirmDialogMode: Boolean,
        dryRunCheckDisabled: Boolean,
        depth: Int = 0,
        budget: IntArray = intArrayOf(0),
    ): ClickOutcome {
        if (node == null || depth > 20 || budget[0] >= 600) return ClickOutcome.NOT_FOUND
        budget[0]++

        var sawDisabled = false
        try {
            val labelText = extractNodeLabel(node)
            val cls = node.className?.toString().orEmpty()
            val viewId = node.viewIdResourceName.orEmpty()
            val shortViewId = viewId.substringAfterLast('/', "").lowercase(Locale.US)
            val hasForbiddenWord = labelText.isNotEmpty() &&
                FORBIDDEN_ACTION_WORDS.any { labelText.contains(it) }

            val matchedByLabel = labelText.isNotEmpty() &&
                isLabelSafeAndMatching(labelText, allowedLabels, exactOnly)
            // Locale-independent fallback for non-English Android Settings screens:
            // match known Force Stop / AlertDialog positive button resource IDs while
            // still blocking any node whose label mentions a forbidden destructive word.
            val matchedByResourceId = !hasForbiddenWord && if (!confirmDialogMode) {
                shortViewId in FORCE_STOP_VIEW_IDS &&
                    (shortViewId == "force_stop_button" || cls.endsWith("Button") || node.isClickable)
            } else {
                shortViewId in CONFIRM_VIEW_IDS &&
                    (cls.endsWith("Button") || node.isClickable)
            }

            if (matchedByLabel || matchedByResourceId) {
                val allowedByNodeType = if (!confirmDialogMode) {
                    true
                } else if (matchedByResourceId) {
                    true
                } else if (labelText in EXACT_CONFIRM_LABELS) {
                    // Android 15 Material dialogs often render "OK" as a non-clickable TextView
                    // inside a clickable button container, so walk up to the clickable ancestor.
                    true
                } else if (labelText in BUTTON_ONLY_CONFIRM_LABELS) {
                    cls.endsWith("Button") || viewId.endsWith("button1") || node.isClickable
                } else {
                    false
                }
                if (allowedByNodeType) {
                    val attempt = tryClickSelfOrAncestor(node, dryRunCheckDisabled = dryRunCheckDisabled)
                    if (attempt == ClickOutcome.CLICKED) return ClickOutcome.CLICKED
                    if (attempt == ClickOutcome.FOUND_DISABLED) sawDisabled = true
                }
            }

            for (i in 0 until node.childCount) {
                if (budget[0] >= 600) break
                val child = node.getChild(i) ?: continue
                val res = try {
                    findAndClickInTree(
                        node = child,
                        allowedLabels = allowedLabels,
                        exactOnly = exactOnly,
                        confirmDialogMode = confirmDialogMode,
                        dryRunCheckDisabled = dryRunCheckDisabled,
                        depth = depth + 1,
                        budget = budget,
                    )
                } finally {
                    child.recycleCompat()
                }
                if (res == ClickOutcome.CLICKED) return ClickOutcome.CLICKED
                if (res == ClickOutcome.FOUND_DISABLED) sawDisabled = true
            }
        } catch (_: Exception) {
        }
        return if (sawDisabled) ClickOutcome.FOUND_DISABLED else ClickOutcome.NOT_FOUND
    }

    private fun extractNodeLabel(node: AccessibilityNodeInfo): String {
        val text = node.text?.toString()?.trim().orEmpty()
        if (text.isNotEmpty()) return text.lowercase(Locale.US)
        val desc = node.contentDescription?.toString()?.trim().orEmpty()
        return desc.lowercase(Locale.US)
    }

    private fun isLabelSafeAndMatching(
        normalized: String,
        allowedLabels: List<String>,
        exactOnly: Boolean,
    ): Boolean {
        if (normalized.length > 40) return false
        if (FORBIDDEN_ACTION_WORDS.any { normalized.contains(it) }) return false
        return if (exactOnly) {
            allowedLabels.any { normalized == it }
        } else {
            allowedLabels.any { normalized == it || normalized.contains(it) }
        }
    }

    private fun tryClickSelfOrAncestor(
        node: AccessibilityNodeInfo,
        dryRunCheckDisabled: Boolean = false,
    ): ClickOutcome {
        if (!node.isEnabled) return ClickOutcome.FOUND_DISABLED
        var current: AccessibilityNodeInfo? = node
        var ownedParent: AccessibilityNodeInfo? = null
        var hops = 0
        try {
            while (current != null && hops < 5) {
                if (!current.isEnabled) return ClickOutcome.FOUND_DISABLED
                if (current.isClickable) {
                    if (dryRunCheckDisabled) return ClickOutcome.NOT_FOUND
                    return if (current.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
                        ClickOutcome.CLICKED
                    } else {
                        ClickOutcome.NOT_FOUND
                    }
                }
                val parent = current.parent
                ownedParent.recycleCompat()
                ownedParent = parent
                current = parent
                hops++
            }
            return ClickOutcome.NOT_FOUND
        } finally {
            ownedParent.recycleCompat()
        }
    }
}
