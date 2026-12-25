package com.hohohub.rejoiner

import android.Manifest
import android.annotation.SuppressLint
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import android.text.Editable
import android.text.TextUtils
import android.text.TextWatcher
import android.util.TypedValue
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import com.hohohub.rejoiner.databinding.ActivityMainBinding
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.File

class MainActivity : AppCompatActivity() {

    companion object {
        // Application-scoped update coroutine prevents screen rotation from cancelling
        // an in-progress APK download and serializes auto-check vs pending-install.
        private val updateScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        @Volatile private var activeUpdateJob: Job? = null
    }

    private lateinit var binding: ActivityMainBinding
    private var rootCheckJob: Job? = null
    private var gameSearchJob: Job? = null
    private var placeVerifyJob: Job? = null
    private var suppressPlaceVerifyWatcher = false
    private var pendingUpdateFile: File? = null
    private var pendingUpdateVersion: String? = null
    private var notificationPermissionRequested = false

    private val notificationPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) {
                Toast.makeText(
                    this,
                    "Notifications disabled — monitoring still works, but the Stop notification will be hidden.",
                    Toast.LENGTH_LONG
                ).show()
            }
            refreshStatus()
        }
    private val eventLogListener: () -> Unit = {
        runOnUiThread {
            if (!isFinishing && !isDestroyed) {
                binding.logText.text = EventLogStore.formatForActivity()
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)

        loadIntoUi()
        setupRobloxGameSearchAndVerify()
        refreshStatus()
        refreshUpdateSummary()
        requestNotificationPermissionIfNeeded()
        lifecycleScope.launch(Dispatchers.IO) {
            GitHubUpdater.cleanupStaleUpdateApks(this@MainActivity)
        }

        binding.btnAccessibility.setOnClickListener {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }

        binding.btnBattery.setOnClickListener {
            requestBatteryUnrestricted()
        }

        binding.btnOverlay.setOnClickListener {
            requestOverlayPermission()
        }

        binding.btnToggleMonitoring.setOnClickListener {
            val current = ConfigStore.load(this)
            if (current.enabled) {
                ConfigStore.setEnabled(this, false)
                RejoinAccessibilityService.notifyMonitoringChanged(enabled = false, reason = "Stopped")
                refreshStatus()
                appendLog("Monitoring stopped")
                return@setOnClickListener
            }

            val next = readConfigFromUi(enabled = true) ?: return@setOnClickListener
            try {
                ConfigStore.validate(next)
            } catch (e: IllegalArgumentException) {
                Toast.makeText(this, e.message ?: "Save a valid target first", Toast.LENGTH_LONG).show()
                return@setOnClickListener
            }
            if (!isPackageInstalled(next.packageName)) {
                Toast.makeText(
                    this,
                    "Roblox (${next.packageName}) is not installed on this device.",
                    Toast.LENGTH_LONG
                ).show()
                return@setOnClickListener
            }
            if (!isAccessibilityEnabled()) {
                Toast.makeText(
                    this,
                    "Enable Hoho Rejoiner in Step 1 · Accessibility first.",
                    Toast.LENGTH_LONG
                ).show()
                return@setOnClickListener
            }
            if (RejoinAccessibilityService.instance == null) {
                Toast.makeText(
                    this,
                    "Toggle Hoho Rejoiner off and back on in Accessibility settings so the service connects.",
                    Toast.LENGTH_LONG
                ).show()
                return@setOnClickListener
            }

            ConfigStore.save(this, next)
            // Mark cooldown before waking the service so the monitor loop does not
            // fire a duplicate relaunch while this initial launch is opening Roblox.
            RejoinEngine.markRejoin()
            EventLogStore.record(
                fullMessage = "Monitoring started — opening ${next.packageName}",
                hudMessage = "Opening Roblox…",
            )
            RejoinAccessibilityService.notifyMonitoringChanged(
                enabled = true,
                reason = "Opening Roblox…",
            )
            refreshStatus(force = next.useRoot)

            binding.btnToggleMonitoring.isEnabled = false
            binding.btnToggleMonitoring.text = "Opening Roblox…"
            lifecycleScope.launch {
                val ok = RejoinEngine.launchDeeplink(this@MainActivity, next)
                binding.btnToggleMonitoring.isEnabled = true
                refreshStatus()
                if (ok) {
                    EventLogStore.record(
                        fullMessage = "Launched ${next.packageName} into saved experience",
                        hudMessage = "Roblox launched",
                    )
                    RejoinAccessibilityService.notifyLaunchResult(
                        StatusOverlayManager.State.STARTING,
                        "Roblox launched",
                    )
                } else {
                    EventLogStore.record(
                        fullMessage = "Monitoring enabled, but initial launch failed; check target settings",
                        hudMessage = "Launch failed",
                    )
                    RejoinAccessibilityService.notifyLaunchResult(
                        StatusOverlayManager.State.ISSUE,
                        "Launch failed",
                    )
                }
                if (!ok) {
                    Toast.makeText(
                        this@MainActivity,
                        "Could not open Roblox. Check your target link or Place ID.",
                        Toast.LENGTH_LONG
                    ).show()
                }
            }
        }

        binding.btnRefreshRoot.setOnClickListener {
            refreshStatus(force = true)
        }

        binding.btnPresetFast.setOnClickListener {
            applySpeedFields(ocrS = 6, absenceS = 3, cooldownS = 5, confirms = 1, label = "Fast")
        }

        binding.btnPresetBalanced.setOnClickListener {
            applySpeedFields(
                ocrS = 12,
                absenceS = 6,
                cooldownS = 10,
                confirms = 2,
                label = "Balanced (default)"
            )
        }

        binding.btnPresetLowRam.setOnClickListener {
            applySpeedFields(ocrS = 20, absenceS = 10, cooldownS = 20, confirms = 2, label = "Low RAM")
        }

        binding.btnSave.setOnClickListener {
            val existing = ConfigStore.load(this)
            val cfg = readConfigFromUi(enabled = existing.enabled) ?: return@setOnClickListener
            try {
                ConfigStore.save(this, cfg)
                if (cfg.enabled) {
                    RejoinAccessibilityService.notifyMonitoringChanged(enabled = true)
                }
                refreshStatus(force = cfg.useRoot)
                refreshUpdateSummary()
                appendLog(
                    "Saved ${cfg.packageName} (OCR ${cfg.ocrIntervalSeconds}s, crash ${cfg.absenceCheckSeconds}s, cooldown ${cfg.rejoinCooldownSeconds}s, checks ${cfg.confirmChecks}, HUD ${if (cfg.showOverlay) "On" else "Off"})"
                )
                Toast.makeText(this, "Configuration saved", Toast.LENGTH_SHORT).show()
            } catch (e: IllegalArgumentException) {
                Toast.makeText(this, e.message ?: "Check your settings", Toast.LENGTH_LONG).show()
            }
        }

        binding.checkAutoUpdate.setOnCheckedChangeListener { _, isChecked ->
            ConfigStore.setAutoUpdate(this, isChecked)
            refreshUpdateSummary()
        }

        binding.btnCheckUpdate.setOnClickListener {
            runUpdateCheck(force = true)
        }

        binding.btnTestRejoin.setOnClickListener {
            val existing = ConfigStore.load(this)
            val cfg = readConfigFromUi(enabled = existing.enabled) ?: return@setOnClickListener
            try {
                ConfigStore.validate(cfg)
            } catch (e: IllegalArgumentException) {
                val msg = e.message ?: "Enter a valid Place ID or Roblox link first."
                appendLog("Test launch blocked: $msg")
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                return@setOnClickListener
            }
            if (!isPackageInstalled(cfg.packageName)) {
                val msg = "Roblox (${cfg.packageName}) is not installed on this device."
                appendLog("Test launch blocked: $msg")
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                return@setOnClickListener
            }
            binding.btnTestRejoin.isEnabled = false
            binding.btnTestRejoin.text = "Sending test…"
            lifecycleScope.launch {
                val ok = RejoinEngine.launchDeeplink(this@MainActivity, cfg)
                binding.btnTestRejoin.isEnabled = true
                binding.btnTestRejoin.text = getString(R.string.test_rejoin)
                appendLog(
                    if (ok) "Android accepted the launch request"
                    else "Test launch failed; check target and app installation"
                )
                Toast.makeText(
                    this@MainActivity,
                    if (ok) "Launch request sent" else "Could not launch. Check your settings.",
                    Toast.LENGTH_LONG
                ).show()
            }
        }

        if (ConfigStore.load(this).autoUpdate && GitHubUpdater.isDueForAutoCheck(this)) {
            runUpdateCheck(force = false)
        }
    }

    override fun onResume() {
        super.onResume()
        RejoinAccessibilityService.onExternalStateChanged = { _ ->
            runOnUiThread {
                if (!isFinishing && !isDestroyed) {
                    refreshStatus()
                }
            }
        }
        EventLogStore.addListener(eventLogListener)
        binding.logText.text = EventLogStore.formatForActivity()
        refreshStatus()
        refreshUpdateSummary()
        resumePendingUpdateIfPermitted()
    }

    override fun onPause() {
        RejoinAccessibilityService.onExternalStateChanged = null
        EventLogStore.removeListener(eventLogListener)
        super.onPause()
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        RejoinAccessibilityService.noteUserEditing()
    }

    private fun readConfigFromUi(enabled: Boolean): RejoinConfig? {
        val ocrS = binding.inputOcrInterval.text.toString().trim().toIntOrNull()
        val absenceS = binding.inputAbsenceInterval.text.toString().trim().toIntOrNull()
        val cooldownS = binding.inputRejoinCooldown.text.toString().trim().toIntOrNull()
        val confirms = binding.inputConfirmChecks.text.toString().trim().toIntOrNull()
        if (ocrS == null || absenceS == null || cooldownS == null || confirms == null) {
            Toast.makeText(
                this,
                "Enter whole numbers for all Speed & Timing fields.",
                Toast.LENGTH_LONG
            ).show()
            return null
        }
        return RejoinConfig(
            packageName = binding.inputPackage.text.toString().ifBlank { "com.roblox.client" },
            placeId = binding.inputPlaceId.text.toString(),
            privateLink = binding.inputPrivateLink.text.toString(),
            webhookUrl = binding.inputWebhook.text.toString(),
            useRoot = binding.checkUseRoot.isChecked,
            enabled = enabled,
            autoUpdate = binding.checkAutoUpdate.isChecked,
            showOverlay = binding.checkShowOverlay.isChecked,
            keepFloatingWindow = binding.checkKeepFloating.isChecked,
            ocrEnabled = binding.checkOcrEnabled.isChecked,
            ocrCenterCrop = binding.checkOcrCenterCrop.isChecked,
            ocrIntervalSeconds = ocrS,
            absenceCheckSeconds = absenceS,
            rejoinCooldownSeconds = cooldownS,
            confirmChecks = confirms,
        )
    }

    private fun applySpeedFields(
        ocrS: Int,
        absenceS: Int,
        cooldownS: Int,
        confirms: Int,
        label: String,
    ) {
        binding.inputOcrInterval.setText(ocrS.toString())
        binding.inputAbsenceInterval.setText(absenceS.toString())
        binding.inputRejoinCooldown.setText(cooldownS.toString())
        binding.inputConfirmChecks.setText(confirms.toString())
        Toast.makeText(
            this,
            "Loaded $label preset — tap Save settings to apply",
            Toast.LENGTH_SHORT
        ).show()
    }

    private fun loadIntoUi() {
        val cfg = ConfigStore.load(this)
        suppressPlaceVerifyWatcher = true
        binding.inputPackage.setText(cfg.packageName)
        binding.inputPlaceId.setText(cfg.placeId)
        binding.inputPrivateLink.setText(cfg.privateLink)
        suppressPlaceVerifyWatcher = false
        binding.inputWebhook.setText(cfg.webhookUrl)
        binding.inputOcrInterval.setText(cfg.ocrIntervalSeconds.toString())
        binding.inputAbsenceInterval.setText(cfg.absenceCheckSeconds.toString())
        binding.inputRejoinCooldown.setText(cfg.rejoinCooldownSeconds.toString())
        binding.inputConfirmChecks.setText(cfg.confirmChecks.toString())
        binding.checkUseRoot.isChecked = cfg.useRoot
        binding.checkAutoUpdate.isChecked = cfg.autoUpdate
        binding.checkShowOverlay.isChecked = cfg.showOverlay
        binding.checkKeepFloating.isChecked = cfg.keepFloatingWindow
        binding.checkOcrEnabled.isChecked = cfg.ocrEnabled
        binding.checkOcrCenterCrop.isChecked = cfg.ocrCenterCrop
        binding.btnToggleMonitoring.text =
            if (cfg.enabled) "Stop monitoring" else "Start monitoring"
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun setupRobloxGameSearchAndVerify() {
        // Allow smooth vertical scrolling inside the suggestions box within the outer ScrollView.
        binding.gameSuggestionsScroll.setOnTouchListener { v, _ ->
            v.parent?.requestDisallowInterceptTouchEvent(true)
            false
        }

        binding.btnSearchGame.setOnClickListener {
            triggerGameSearch(binding.inputGameSearch.text.toString(), debounceMs = 0L)
        }

        binding.inputGameSearch.setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_SEARCH || actionId == EditorInfo.IME_ACTION_DONE) {
                triggerGameSearch(binding.inputGameSearch.text.toString(), debounceMs = 0L)
                true
            } else {
                false
            }
        }

        binding.inputGameSearch.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                val q = s?.toString()?.trim().orEmpty()
                if (q.length < 2) {
                    gameSearchJob?.cancel()
                    binding.gameSearchStatus.visibility = View.GONE
                    binding.gameSuggestionsScroll.visibility = View.GONE
                    binding.gameSuggestionsList.removeAllViews()
                    return
                }
                triggerGameSearch(q, debounceMs = 450L)
            }
        })

        binding.btnVerifyPlaceId.setOnClickListener {
            val raw = binding.inputPlaceId.text.toString().trim()
            if (raw.isEmpty()) {
                Toast.makeText(this, "Enter a numeric Place ID first.", Toast.LENGTH_SHORT).show()
                return@setOnClickListener
            }
            triggerPlaceVerification(raw, debounceMs = 0L)
        }

        binding.inputPlaceId.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                if (suppressPlaceVerifyWatcher) return
                val raw = s?.toString()?.trim().orEmpty()
                if (raw.isEmpty()) {
                    placeVerifyJob?.cancel()
                    binding.placeVerifyStatus.visibility = View.GONE
                    return
                }
                if (Regex("^(?!0+$)[0-9]{1,20}$").matches(raw)) {
                    triggerPlaceVerification(raw, debounceMs = 700L)
                } else {
                    placeVerifyJob?.cancel()
                    binding.placeVerifyStatus.visibility = View.GONE
                }
            }
        })
    }

    private fun triggerGameSearch(rawQuery: String, debounceMs: Long) {
        val query = rawQuery.trim()
        gameSearchJob?.cancel()
        if (query.isEmpty()) {
            binding.gameSearchStatus.visibility = View.GONE
            binding.gameSuggestionsScroll.visibility = View.GONE
            binding.gameSuggestionsList.removeAllViews()
            return
        }
        gameSearchJob = lifecycleScope.launch {
            if (debounceMs > 0L) {
                delay(debounceMs)
            }
            binding.gameSearchStatus.visibility = View.VISIBLE
            binding.gameSearchStatus.text = "Searching Roblox for \"$query\"…"
            val result = RobloxApi.searchGames(query, limit = 12)
            if (isFinishing || isDestroyed) return@launch
            renderGameSuggestions(query, result)
        }
    }

    private fun renderGameSuggestions(query: String, result: RobloxApi.SearchResult) {
        val list = binding.gameSuggestionsList
        list.removeAllViews()
        if (result.items.isEmpty()) {
            binding.gameSearchStatus.visibility = View.VISIBLE
            binding.gameSearchStatus.text = "No Roblox games matched \"$query\"."
            binding.gameSuggestionsScroll.visibility = View.GONE
            return
        }

        binding.gameSearchStatus.visibility = View.VISIBLE
        binding.gameSearchStatus.text = if (result.fromFallback) {
            "Offline catalog (${result.items.size}) — tap a game to auto-fill Place ID:"
        } else {
            "Found ${result.items.size} game(s) — scroll and tap one to auto-fill Place ID:"
        }

        val density = resources.displayMetrics.density
        fun dp(v: Int) = (v * density + 0.5f).toInt()

        for (item in result.items) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(10), dp(8), dp(10), dp(8))
                isClickable = true
                isFocusable = true
                background = GradientDrawable().apply {
                    setColor(Color.parseColor("#18808080"))
                    cornerRadius = dp(8).toFloat()
                }
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                ).apply {
                    bottomMargin = dp(6)
                }
            }

            val titleView = TextView(this).apply {
                text = item.name
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                setTypeface(Typeface.DEFAULT_BOLD)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }

            val players = RobloxApi.formatPlayerCount(item.playing)
            val subText = buildString {
                append("Place ID: ")
                append(item.placeId)
                if (players.isNotEmpty()) {
                    append(" · ")
                    append(players)
                }
                if (item.creator.isNotEmpty()) {
                    append(" · ")
                    append(item.creator)
                }
            }
            val subView = TextView(this).apply {
                text = subText
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }

            row.addView(titleView)
            row.addView(subView)
            row.setOnClickListener {
                selectGameSuggestion(item)
            }
            list.addView(row)
        }
        binding.gameSuggestionsScroll.visibility = View.VISIBLE
        binding.gameSuggestionsScroll.scrollTo(0, 0)
    }

    private fun selectGameSuggestion(item: RobloxApi.GameSuggestion) {
        placeVerifyJob?.cancel()
        suppressPlaceVerifyWatcher = true
        binding.inputPlaceId.setText(item.placeId)
        binding.inputPrivateLink.setText("")
        suppressPlaceVerifyWatcher = false

        binding.gameSuggestionsScroll.visibility = View.GONE
        binding.gameSuggestionsList.removeAllViews()
        binding.gameSearchStatus.visibility = View.GONE

        val players = RobloxApi.formatPlayerCount(item.playing)
        val suffix = if (players.isNotEmpty()) " · $players" else ""
        binding.placeVerifyStatus.visibility = View.VISIBLE
        binding.placeVerifyStatus.setTextColor(Color.parseColor("#16A34A"))
        binding.placeVerifyStatus.text = "✓ Verified: ${item.name} (ID ${item.placeId}$suffix)"
        Toast.makeText(
            this,
            "Selected ${item.name} (${item.placeId}) — tap Save settings",
            Toast.LENGTH_SHORT
        ).show()
    }

    private fun triggerPlaceVerification(placeId: String, debounceMs: Long) {
        placeVerifyJob?.cancel()
        placeVerifyJob = lifecycleScope.launch {
            if (debounceMs > 0L) {
                delay(debounceMs)
            }
            binding.placeVerifyStatus.visibility = View.VISIBLE
            binding.placeVerifyStatus.setTextColor(Color.parseColor("#64748B"))
            binding.placeVerifyStatus.text = "Checking Place ID $placeId on Roblox…"
            when (val res = RobloxApi.verifyPlaceId(placeId)) {
                is RobloxApi.PlaceVerifyResult.Valid -> {
                    val players = RobloxApi.formatPlayerCount(res.game.playing)
                    val suffix = if (players.isNotEmpty()) " · $players" else ""
                    binding.placeVerifyStatus.setTextColor(Color.parseColor("#16A34A"))
                    binding.placeVerifyStatus.text =
                        "✓ Verified: ${res.game.name} (ID ${res.game.placeId}$suffix)"
                }
                is RobloxApi.PlaceVerifyResult.NotFound -> {
                    binding.placeVerifyStatus.setTextColor(Color.parseColor("#DC2626"))
                    binding.placeVerifyStatus.text =
                        "✗ Place ID $placeId was not found on Roblox. Check the number."
                }
                is RobloxApi.PlaceVerifyResult.Unavailable -> {
                    binding.placeVerifyStatus.setTextColor(Color.parseColor("#D97706"))
                    binding.placeVerifyStatus.text =
                        "Could not verify online (${res.reason}). You can still save."
                }
            }
        }
    }

    private fun refreshStatus(force: Boolean = false) {
        val cfg = ConfigStore.load(this)
        val hasValidTarget = try {
            ConfigStore.validate(cfg)
            true
        } catch (_: Exception) {
            false
        }
        val robloxInstalled = isPackageInstalled(cfg.packageName)
        val a11yEnabled = isAccessibilityEnabled()
        val serviceConnected = RejoinAccessibilityService.instance != null
        val batteryUnrestricted = isBatteryUnrestricted()
        val overlayAllowed = isOverlayAllowed()
        val notificationsAllowed = isNotificationsAllowed()
        val monitoringLabel = when {
            !cfg.enabled -> "Paused"
            !a11yEnabled || !serviceConnected -> "Enabled (waiting for Accessibility)"
            else -> "Enabled"
        }
        val nextStep = when {
            !robloxInstalled ->
                "Install Roblox (${cfg.packageName}) or update the Android package name below."
            !hasValidTarget ->
                "Enter a Place ID or Roblox private link below and tap 'Save settings'."
            !a11yEnabled ->
                "Tap 'Step 1 · Enable Accessibility' and enable Hoho Rejoiner. (Android 13-15: if greyed out, open Settings → Apps → Hoho Rejoiner → 3-dot menu → Allow restricted settings.)"
            !serviceConnected ->
                "Toggle Hoho Rejoiner off and back on in Accessibility settings so the service connects."
            !batteryUnrestricted ->
                "Recommended: Tap 'Step 2 · Allow Unrestricted Battery' so Android does not stop monitoring."
            !overlayAllowed ->
                "Recommended: Tap 'Step 3 · Allow Display Over Other Apps' for the status HUD & reliable Android 10-15 background relaunches."
            !notificationsAllowed ->
                "Recommended: Allow Notifications in Android Settings so the active Stop notification can appear."
            !cfg.enabled ->
                "Tap 'Start monitoring' above to open Roblox and start watching."
            else ->
                "All requirements met. Monitoring is active."
        }
        binding.statusText.text = buildString {
            append("Monitoring: ")
            append(monitoringLabel)
            append("\nRoblox app: ")
            append(if (robloxInstalled) "Installed (${cfg.packageName})" else "Not found (${cfg.packageName})")
            append("\nTarget saved: ")
            append(if (hasValidTarget) "Ready" else "Missing Place ID or link")
            append("\nAccessibility: ")
            append(if (a11yEnabled) "Enabled" else "Needs setup")
            append("\nMonitoring service: ")
            append(if (serviceConnected) "Connected" else "Not connected")
            append("\nBattery: ")
            append(if (batteryUnrestricted) "Unrestricted" else "Optimized (recommended to allow unrestricted)")
            append("\nDisplay over other apps: ")
            append(if (overlayAllowed) "Allowed" else "Not granted (recommended for HUD & relaunch)")
            append("\nNotifications: ")
            append(if (notificationsAllowed) "Allowed" else "Disabled (recommended for Stop notification)")
            append("\nSpeed: ")
            val ocrSummary = if (!cfg.ocrEnabled) {
                "OCR off"
            } else if (cfg.ocrCenterCrop) {
                "OCR ${cfg.ocrIntervalSeconds}s (center)"
            } else {
                "OCR ${cfg.ocrIntervalSeconds}s (full)"
            }
            append("$ocrSummary · Crash ${cfg.absenceCheckSeconds}s · Cooldown ${cfg.rejoinCooldownSeconds}s · Checks ${cfg.confirmChecks}")
            append("\n\nNext step: ")
            append(nextStep)
        }
        binding.btnToggleMonitoring.text =
            if (cfg.enabled) "Stop monitoring" else "Start monitoring"

        if (!force && !binding.checkUseRoot.isChecked) {
            binding.rootStatusText.text = "Root access: not checked (optional)"
            binding.rootHelpText.text =
                "Normal mode does not require root. Tap the check button to inspect common root indicators and this app's root permission."
            return
        }
        if (!force && rootCheckJob?.isActive == true) return

        rootCheckJob?.cancel()
        binding.rootStatusText.text = "Root access: checking…"
        rootCheckJob = lifecycleScope.launch {
            val deviceLooksRooted = RootHelper.checkDeviceRootIndicators(this@MainActivity)
            val appHasRoot = RootHelper.checkRoot(forceRefresh = force)

            binding.rootStatusText.text = if (deviceLooksRooted) {
                "Device root check: common root indicators found"
            } else {
                "Device root check: no common indicators found"
            }
            binding.rootHelpText.text = when {
                appHasRoot ->
                    "App root permission: granted. Root force-stop is available. Root-indicator checks are heuristic."
                deviceLooksRooted ->
                    "App root permission: unavailable. The device looks rooted, but its root manager may not have granted this app access."
                else ->
                    "App root permission: unavailable. The device may be unrooted or root may be hidden. Normal monitoring does not require root."
            }
        }
    }

    private fun isAccessibilityEnabled(): Boolean {
        val expectedComponent = ComponentName(this, RejoinAccessibilityService::class.java)
        val expectedFlat = expectedComponent.flattenToString()
        val expectedShort = expectedComponent.flattenToShortString()
        return try {
            val enabled = Settings.Secure.getInt(
                contentResolver,
                Settings.Secure.ACCESSIBILITY_ENABLED
            )
            if (enabled != 1) return false
            val setting = Settings.Secure.getString(
                contentResolver,
                Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES
            ) ?: return false
            val splitter = TextUtils.SimpleStringSplitter(':')
            splitter.setString(setting)
            while (splitter.hasNext()) {
                val entry = splitter.next().trim()
                val parsed = ComponentName.unflattenFromString(entry)
                if (parsed == expectedComponent ||
                    entry.equals(expectedFlat, ignoreCase = true) ||
                    entry.equals(expectedShort, ignoreCase = true)
                ) {
                    return true
                }
            }
            false
        } catch (_: Exception) {
            false
        }
    }

    private fun isPackageInstalled(pkg: String): Boolean {
        val trimmed = pkg.trim()
        if (trimmed.isBlank()) return false
        val foundDirect = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.getPackageInfo(
                    trimmed,
                    android.content.pm.PackageManager.PackageInfoFlags.of(0)
                )
            } else {
                @Suppress("DEPRECATION")
                packageManager.getPackageInfo(trimmed, 0)
            }
            true
        } catch (_: Exception) {
            false
        }
        if (foundDirect) return true

        // On Android 11+, cloned Roblox packages aren't listed by exact name in <queries>,
        // but they ARE visible via the declared roblox:// VIEW intent query.
        return try {
            val probeIntent = Intent(
                Intent.ACTION_VIEW,
                Uri.parse("roblox://experiences/start?placeId=1")
            ).setPackage(trimmed)
            val resolved = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.queryIntentActivities(
                    probeIntent,
                    android.content.pm.PackageManager.ResolveInfoFlags.of(0)
                )
            } else {
                @Suppress("DEPRECATION")
                packageManager.queryIntentActivities(probeIntent, 0)
            }
            resolved.isNotEmpty()
        } catch (_: Exception) {
            false
        }
    }

    private fun isNotificationsAllowed(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        return ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.POST_NOTIFICATIONS
        ) == PackageManager.PERMISSION_GRANTED
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (notificationPermissionRequested || isNotificationsAllowed()) return
        notificationPermissionRequested = true
        notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
    }

    private fun isOverlayAllowed(): Boolean {
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.M || Settings.canDrawOverlays(this)
    }

    private fun requestOverlayPermission() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        if (Settings.canDrawOverlays(this)) {
            Toast.makeText(this, "Display over other apps is already allowed", Toast.LENGTH_SHORT).show()
            return
        }
        try {
            val intent = Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.parse("package:$packageName")
            )
            startActivity(intent)
        } catch (_: Exception) {
            startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION))
        }
    }

    private fun isBatteryUnrestricted(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return true
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        return pm.isIgnoringBatteryOptimizations(packageName)
    }

    private fun requestBatteryUnrestricted() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        if (pm.isIgnoringBatteryOptimizations(packageName)) {
            Toast.makeText(this, "Battery optimization is already unrestricted", Toast.LENGTH_SHORT).show()
            return
        }
        try {
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
        } catch (_: Exception) {
            startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }

    private fun refreshUpdateSummary(detail: String? = null) {
        val cfg = ConfigStore.load(this)
        val rules = ConfigStore.loadRules(this)
        val version = GitHubUpdater.currentAppVersion(this)
        val autoLabel = if (cfg.autoUpdate) "On" else "Off"
        binding.updateStatusText.text = buildString {
            append("App v")
            append(version)
            append(" · Live rules v")
            append(rules.rulesVersion)
            append(" · Auto-update: ")
            append(autoLabel)
            if (!detail.isNullOrBlank()) {
                append("\n")
                append(detail)
            }
        }
    }

    private fun showUpdateProgress(indeterminate: Boolean, percent: Int? = null) {
        binding.updateProgressBar.visibility = View.VISIBLE
        binding.updateProgressBar.isIndeterminate = indeterminate
        if (!indeterminate && percent != null) {
            binding.updateProgressBar.progress = percent.coerceIn(0, 100)
        }
    }

    private fun hideUpdateProgress() {
        binding.updateProgressBar.visibility = View.GONE
        binding.updateProgressBar.isIndeterminate = false
        binding.updateProgressBar.progress = 0
    }

    private fun runUpdateCheck(force: Boolean) {
        if (activeUpdateJob?.isActive == true) return
        val cfg = ConfigStore.load(this)
        val appCtx = applicationContext
        if (force) {
            binding.btnCheckUpdate.isEnabled = false
            binding.btnCheckUpdate.text = "Checking GitHub…"
            showUpdateProgress(indeterminate = true)
            refreshUpdateSummary("Checking GitHub for updates…")
        }

        activeUpdateJob = updateScope.launch {
            try {
                val outcome = GitHubUpdater.checkAndApply(
                    context = appCtx,
                    force = force,
                    allowRootSilentInstall = cfg.useRoot,
                    onProgress = { progress ->
                        runOnUiThread {
                            if (isFinishing || isDestroyed) return@runOnUiThread
                            if (force || progress.isActiveTransfer) {
                                binding.btnCheckUpdate.isEnabled = false
                                showUpdateProgress(progress.indeterminate, progress.percent)
                                binding.btnCheckUpdate.text = when {
                                    progress.percent != null -> "Downloading… ${progress.percent}%"
                                    progress.isActiveTransfer -> "Updating…"
                                    else -> "Checking GitHub…"
                                }
                                refreshUpdateSummary(progress.message)
                            }
                        }
                    }
                )
                if (!isFinishing && !isDestroyed) {
                    handleUpdateOutcome(outcome, interactive = force)
                }
            } finally {
                if (!isFinishing && !isDestroyed) {
                    hideUpdateProgress()
                    binding.btnCheckUpdate.isEnabled = true
                    binding.btnCheckUpdate.text = "Check & install update now"
                }
            }
        }
    }

    private fun handleUpdateOutcome(outcome: GitHubUpdater.UpdateOutcome, interactive: Boolean) {
        val rulesNote = when (outcome) {
            is GitHubUpdater.UpdateOutcome.UpToDate -> outcome.rulesUpdatedTo
            is GitHubUpdater.UpdateOutcome.Disabled -> outcome.rulesUpdatedTo
            is GitHubUpdater.UpdateOutcome.InstalledSilently -> outcome.rulesUpdatedTo
            is GitHubUpdater.UpdateOutcome.InstallPrompted -> outcome.rulesUpdatedTo
            is GitHubUpdater.UpdateOutcome.NeedsInstallPermission -> outcome.rulesUpdatedTo
            is GitHubUpdater.UpdateOutcome.Failed -> outcome.rulesUpdatedTo
        }?.let { v ->
            appendLog("Live detection rules updated to v$v (no restart needed)")
            "Live rules updated to v$v. "
        } ?: ""

        when (outcome) {
            is GitHubUpdater.UpdateOutcome.UpToDate -> {
                val msg = "${rulesNote}You are on the latest release (v${outcome.currentVersion})."
                refreshUpdateSummary(if (interactive || rulesNote.isNotEmpty()) msg else null)
                if (interactive) {
                    appendLog(msg)
                    Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()
                }
            }
            is GitHubUpdater.UpdateOutcome.Disabled -> {
                val msg = "${rulesNote}GitHub app rollout is currently paused by the maintainer."
                refreshUpdateSummary(if (interactive || rulesNote.isNotEmpty()) msg else null)
                if (interactive) {
                    appendLog(msg)
                    Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()
                }
            }
            is GitHubUpdater.UpdateOutcome.InstalledSilently -> {
                val msg = "${rulesNote}Installed v${outcome.newVersion} in the background."
                refreshUpdateSummary(msg)
                appendLog(msg)
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
            }
            is GitHubUpdater.UpdateOutcome.InstallPrompted -> {
                val msg = "${rulesNote}Verified v${outcome.newVersion}; confirm the Android update prompt to finish."
                refreshUpdateSummary(msg)
                appendLog(msg)
            }
            is GitHubUpdater.UpdateOutcome.NeedsInstallPermission -> {
                pendingUpdateFile = outcome.stagedFile
                pendingUpdateVersion = outcome.newVersion
                ConfigStore.savePendingUpdate(this, outcome.stagedFile.absolutePath, outcome.newVersion)
                val msg = "${rulesNote}Verified v${outcome.newVersion}. Allow 'Install unknown apps' once to finish."
                refreshUpdateSummary(msg)
                appendLog(msg)
                Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                openInstallPermissionSettings()
            }
            is GitHubUpdater.UpdateOutcome.Failed -> {
                val msg = "${rulesNote}${outcome.reason}"
                refreshUpdateSummary(if (interactive || rulesNote.isNotEmpty()) msg else null)
                if (interactive) {
                    appendLog("Update check: $msg")
                    Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    private fun resumePendingUpdateIfPermitted() {
        if (activeUpdateJob?.isActive == true) return
        var staged = pendingUpdateFile
        var version = pendingUpdateVersion
        if (staged == null || version == null) {
            val saved = ConfigStore.loadPendingUpdate(this) ?: return
            val savedFile = File(saved.first)
            if (!savedFile.isFile || savedFile.length() <= 0L) {
                ConfigStore.clearPendingUpdate(this)
                return
            }
            staged = savedFile
            version = saved.second
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !packageManager.canRequestPackageInstalls()
        ) {
            return
        }
        pendingUpdateFile = null
        pendingUpdateVersion = null
        ConfigStore.clearPendingUpdate(this)
        val stagedFile = staged
        val targetVersion = version
        val appCtx = applicationContext
        activeUpdateJob = updateScope.launch {
            if (!isFinishing && !isDestroyed) {
                binding.btnCheckUpdate.isEnabled = false
                binding.btnCheckUpdate.text = "Installing…"
                showUpdateProgress(indeterminate = true)
                refreshUpdateSummary("Installing verified update v$targetVersion…")
            }
            try {
                val ok = GitHubUpdater.installVerifiedStagedFile(appCtx, stagedFile)
                val msg = if (ok) {
                    "Verified v$targetVersion; confirm the Android update prompt to finish."
                } else {
                    "Could not start Android installer for v$targetVersion."
                }
                if (!isFinishing && !isDestroyed) {
                    refreshUpdateSummary(msg)
                    appendLog(msg)
                }
            } finally {
                if (!isFinishing && !isDestroyed) {
                    hideUpdateProgress()
                    binding.btnCheckUpdate.isEnabled = true
                    binding.btnCheckUpdate.text = "Check & install update now"
                }
            }
        }
    }

    private fun openInstallPermissionSettings() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        try {
            val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
        } catch (_: Exception) {
            Toast.makeText(
                this,
                "Enable 'Install unknown apps' for Hoho Rejoiner in Android Settings.",
                Toast.LENGTH_LONG
            ).show()
        }
    }

    private fun appendLog(msg: String) {
        EventLogStore.record(msg)
        binding.logText.text = EventLogStore.formatForActivity()
    }
}
