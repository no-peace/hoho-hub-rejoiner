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

    private enum class BannerTone(val borderColor: Int, val bgColor: Int) {
        INFO(Color.parseColor("#6638BDF8"), Color.parseColor("#F5131B2A")),
        SUCCESS(Color.parseColor("#7722C55E"), Color.parseColor("#F510231B")),
        WARN(Color.parseColor("#77F59E0B"), Color.parseColor("#F5241C0E")),
        ERROR(Color.parseColor("#88EF4444"), Color.parseColor("#F5261317")),
    }

    companion object {
        // Application-scoped update coroutine prevents screen rotation from cancelling
        // an in-progress APK download and serializes auto-check vs pending-install.
        private val updateScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        private val placeIdPattern = Regex("^(?!0+$)[0-9]{1,20}$")
        @Volatile private var activeUpdateJob: Job? = null
    }

    private lateinit var binding: ActivityMainBinding
    private var gameSearchJob: Job? = null
    private var placeVerifyJob: Job? = null
    private var bannerDismissJob: Job? = null
    private var suppressPlaceVerifyWatcher = false
    private var pendingUpdateFile: File? = null
    private var pendingUpdateVersion: String? = null
    private var notificationPermissionRequested = false

    private val notificationPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) {
                showBanner(
                    "Notifications disabled — monitoring still works, but the Stop notification will be hidden.",
                    BannerTone.WARN,
                    long = true,
                )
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

        binding.inAppToastCard.setOnClickListener { hideBanner() }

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
                showBanner(e.message ?: "Save a valid target first.", BannerTone.WARN, long = true)
                return@setOnClickListener
            }
            if (!isPackageInstalled(next.packageName)) {
                showBanner(
                    "Roblox (${next.packageName}) is not installed on this device.",
                    BannerTone.ERROR,
                    long = true,
                )
                return@setOnClickListener
            }
            if (!isAccessibilityEnabled()) {
                showBanner(
                    "Enable Hoho Rejoiner in Step 1 · Accessibility first.",
                    BannerTone.WARN,
                    long = true,
                )
                return@setOnClickListener
            }
            if (RejoinAccessibilityService.instance == null) {
                showBanner(
                    "Toggle Hoho Rejoiner off and back on in Accessibility settings so the service connects.",
                    BannerTone.WARN,
                    long = true,
                )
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
            refreshStatus()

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
                    showBanner(
                        "Could not open Roblox. Check your target link or Place ID.",
                        BannerTone.ERROR,
                        long = true,
                    )
                }
            }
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
                label = "Balanced"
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
                refreshStatus()
                refreshUpdateSummary()
                appendLog(
                    "Saved ${cfg.packageName} (OCR ${cfg.ocrIntervalSeconds}s, crash ${cfg.absenceCheckSeconds}s, cooldown ${cfg.rejoinCooldownSeconds}s, checks ${cfg.confirmChecks}, HUD ${if (cfg.showOverlay) "On" else "Off"})"
                )
                showBanner("Configuration saved.", BannerTone.SUCCESS)
            } catch (e: IllegalArgumentException) {
                showBanner(e.message ?: "Check your settings.", BannerTone.ERROR, long = true)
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
                showBanner(msg, BannerTone.WARN, long = true)
                return@setOnClickListener
            }
            if (!isPackageInstalled(cfg.packageName)) {
                val msg = "Roblox (${cfg.packageName}) is not installed on this device."
                appendLog("Test launch blocked: $msg")
                showBanner(msg, BannerTone.ERROR, long = true)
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
                showBanner(
                    if (ok) "Launch request sent." else "Could not launch. Check your settings.",
                    if (ok) BannerTone.SUCCESS else BannerTone.ERROR,
                    long = !ok,
                )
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
            showBanner(
                "Enter whole numbers for all Speed & Timing fields.",
                BannerTone.WARN,
                long = true,
            )
            return null
        }
        return RejoinConfig(
            packageName = binding.inputPackage.text.toString().ifBlank { "com.roblox.client" },
            placeId = binding.inputPlaceId.text.toString(),
            privateLink = binding.inputPrivateLink.text.toString(),
            webhookUrl = binding.inputWebhook.text.toString(),
            enabled = enabled,
            autoUpdate = binding.checkAutoUpdate.isChecked,
            showOverlay = binding.checkShowOverlay.isChecked,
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
        syncPresetHighlights(ocrS, absenceS, cooldownS, confirms)
        showBanner("Loaded $label preset — tap Save settings to apply.", BannerTone.INFO)
    }

    private fun syncPresetHighlights(
        ocrS: Int,
        absenceS: Int,
        cooldownS: Int,
        confirms: Int,
    ) {
        val isFast = ocrS == 6 && absenceS == 3 && cooldownS == 5 && confirms == 1
        val isBalanced = ocrS == 12 && absenceS == 6 && cooldownS == 10 && confirms == 2
        val isLowRam = ocrS == 20 && absenceS == 10 && cooldownS == 20 && confirms == 2

        fun stylePreset(btn: android.widget.Button, selected: Boolean) {
            btn.setBackgroundResource(
                if (selected) R.drawable.bg_preset_selected else R.drawable.bg_preset_unselected
            )
            btn.setTextColor(
                ContextCompat.getColor(
                    this,
                    if (selected) R.color.hoho_accent_bright else R.color.hoho_text_secondary
                )
            )
        }

        stylePreset(binding.btnPresetFast, isFast)
        stylePreset(binding.btnPresetBalanced, isBalanced)
        stylePreset(binding.btnPresetLowRam, isLowRam)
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
        syncPresetHighlights(
            cfg.ocrIntervalSeconds,
            cfg.absenceCheckSeconds,
            cfg.rejoinCooldownSeconds,
            cfg.confirmChecks,
        )
        binding.checkAutoUpdate.isChecked = cfg.autoUpdate
        binding.checkShowOverlay.isChecked = cfg.showOverlay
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
                showBanner("Enter a numeric Place ID first.", BannerTone.WARN)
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
                if (placeIdPattern.matches(raw)) {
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
                    setColor(Color.parseColor("#171E2E"))
                    cornerRadius = dp(10).toFloat()
                    setStroke(dp(1), Color.parseColor("#223047"))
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
                setTextColor(ContextCompat.getColor(this@MainActivity, R.color.hoho_text_primary))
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
                setTextColor(ContextCompat.getColor(this@MainActivity, R.color.hoho_text_secondary))
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
                typeface = Typeface.MONOSPACE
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
        binding.placeVerifyStatus.setTextColor(Color.parseColor("#22C55E"))
        binding.placeVerifyStatus.text = "✓ Verified: ${item.name} (ID ${item.placeId}$suffix)"
        showBanner("Selected ${item.name} (${item.placeId}) — tap Save settings.", BannerTone.SUCCESS)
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

    private fun refreshStatus() {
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
        val ocrSummary = if (!cfg.ocrEnabled) {
            "OCR off"
        } else if (cfg.ocrCenterCrop) {
            "OCR ${cfg.ocrIntervalSeconds}s (center)"
        } else {
            "OCR ${cfg.ocrIntervalSeconds}s (full)"
        }
        val speedLine = "$ocrSummary · Crash ${cfg.absenceCheckSeconds}s · Cooldown ${cfg.rejoinCooldownSeconds}s · Checks ${cfg.confirmChecks}"

        // Hero status badge + summary + primary CTA styling
        when {
            cfg.enabled && a11yEnabled && serviceConnected -> {
                binding.heroStatusBadge.text = "● ACTIVE"
                stylePill(
                    binding.heroStatusBadge,
                    bgColor = Color.parseColor("#2422C55E"),
                    strokeColor = Color.parseColor("#6622C55E"),
                    textColor = Color.parseColor("#4ADE80"),
                )
            }
            cfg.enabled -> {
                binding.heroStatusBadge.text = "◌ WAITING"
                stylePill(
                    binding.heroStatusBadge,
                    bgColor = Color.parseColor("#24F59E0B"),
                    strokeColor = Color.parseColor("#66F59E0B"),
                    textColor = Color.parseColor("#FBBF24"),
                )
            }
            else -> {
                binding.heroStatusBadge.text = "○ PAUSED"
                stylePill(
                    binding.heroStatusBadge,
                    bgColor = Color.parseColor("#2494A3B8"),
                    strokeColor = Color.parseColor("#4494A3B8"),
                    textColor = Color.parseColor("#94A3B8"),
                )
            }
        }
        binding.heroSummaryText.text = "${cfg.packageName} · $speedLine"

        if (cfg.enabled) {
            binding.btnToggleMonitoring.text = "Stop monitoring"
            binding.btnToggleMonitoring.setBackgroundResource(R.drawable.bg_btn_danger)
            binding.btnToggleMonitoring.setTextColor(Color.WHITE)
        } else {
            binding.btnToggleMonitoring.text = "Start monitoring"
            binding.btnToggleMonitoring.setBackgroundResource(R.drawable.bg_btn_primary)
            binding.btnToggleMonitoring.setTextColor(
                ContextCompat.getColor(this, R.color.hoho_text_on_accent)
            )
        }

        // Readiness badge & next-step callout
        val coreReady = robloxInstalled && hasValidTarget && a11yEnabled && serviceConnected
        val allRecommended = coreReady && batteryUnrestricted && overlayAllowed && notificationsAllowed
        if (allRecommended) {
            binding.readinessBadge.text = "ALL READY"
            stylePill(
                binding.readinessBadge,
                bgColor = Color.parseColor("#2422C55E"),
                strokeColor = Color.parseColor("#5522C55E"),
                textColor = Color.parseColor("#4ADE80"),
            )
            styleBannerBox(
                binding.nextStepBanner,
                bgColor = Color.parseColor("#1A22C55E"),
                strokeColor = Color.parseColor("#4422C55E"),
            )
        } else if (coreReady) {
            binding.readinessBadge.text = "READY"
            stylePill(
                binding.readinessBadge,
                bgColor = Color.parseColor("#240EA5E9"),
                strokeColor = Color.parseColor("#5538BDF8"),
                textColor = Color.parseColor("#38BDF8"),
            )
            styleBannerBox(
                binding.nextStepBanner,
                bgColor = Color.parseColor("#1A0EA5E9"),
                strokeColor = Color.parseColor("#4438BDF8"),
            )
        } else {
            binding.readinessBadge.text = "SETUP NEEDED"
            stylePill(
                binding.readinessBadge,
                bgColor = Color.parseColor("#24F59E0B"),
                strokeColor = Color.parseColor("#55F59E0B"),
                textColor = Color.parseColor("#FBBF24"),
            )
            styleBannerBox(
                binding.nextStepBanner,
                bgColor = Color.parseColor("#1AF59E0B"),
                strokeColor = Color.parseColor("#44F59E0B"),
            )
        }
        binding.nextStepBanner.text = nextStep

        // Dynamic permission button labels + auto-hide restricted-setting hint once enabled
        binding.btnAccessibility.text = if (a11yEnabled && serviceConnected) {
            "✓ 1 · Accessibility connected"
        } else if (a11yEnabled) {
            "◌ 1 · Accessibility enabled (reconnect)"
        } else {
            "1 · Enable Accessibility"
        }
        binding.btnAccessibility.setTextColor(
            ContextCompat.getColor(
                this,
                if (a11yEnabled && serviceConnected) R.color.hoho_ok else R.color.hoho_text_primary
            )
        )
        binding.restrictedSettingHint.visibility = if (a11yEnabled) View.GONE else View.VISIBLE

        binding.btnBattery.text = if (batteryUnrestricted) "✓ 2 · Battery" else "2 · Battery"
        binding.btnBattery.setTextColor(
            ContextCompat.getColor(
                this,
                if (batteryUnrestricted) R.color.hoho_ok else R.color.hoho_text_primary
            )
        )

        binding.btnOverlay.text = if (overlayAllowed) "✓ 3 · HUD" else "3 · Floating HUD"
        binding.btnOverlay.setTextColor(
            ContextCompat.getColor(
                this,
                if (overlayAllowed) R.color.hoho_ok else R.color.hoho_text_primary
            )
        )

        binding.statusText.text = buildString {
            append(if (robloxInstalled) "✓" else "✕")
            append(" Roblox app     ")
            append(if (robloxInstalled) "Installed (${cfg.packageName})" else "Not found (${cfg.packageName})")
            append("\n")
            append(if (hasValidTarget) "✓" else "✕")
            append(" Target saved   ")
            append(if (hasValidTarget) "Ready" else "Missing Place ID or link")
            append("\n")
            append(if (a11yEnabled && serviceConnected) "✓" else "!")
            append(" Accessibility  ")
            append(
                when {
                    a11yEnabled && serviceConnected -> "Enabled · Connected"
                    a11yEnabled -> "Enabled · Not connected"
                    else -> "Needs setup"
                }
            )
            append("\n")
            append(if (batteryUnrestricted) "✓" else "·")
            append(" Battery        ")
            append(if (batteryUnrestricted) "Unrestricted" else "Optimized (recommended)")
            append("\n")
            append(if (overlayAllowed) "✓" else "·")
            append(" Floating HUD   ")
            append(if (overlayAllowed) "Allowed" else "Not granted")
            append("\n")
            append(if (notificationsAllowed) "✓" else "·")
            append(" Notifications  ")
            append(if (notificationsAllowed) "Allowed" else "Disabled")
            append("\n")
            append("· State          ")
            append(monitoringLabel)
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
            showBanner("Display over other apps is already allowed.", BannerTone.SUCCESS)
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
            showBanner("Battery optimization is already unrestricted.", BannerTone.SUCCESS)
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
                    showBanner(msg, BannerTone.SUCCESS)
                }
            }
            is GitHubUpdater.UpdateOutcome.Disabled -> {
                val msg = "${rulesNote}GitHub app rollout is currently paused by the maintainer."
                refreshUpdateSummary(if (interactive || rulesNote.isNotEmpty()) msg else null)
                if (interactive) {
                    appendLog(msg)
                    showBanner(msg, BannerTone.WARN)
                }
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
                showBanner(msg, BannerTone.WARN, long = true)
                openInstallPermissionSettings()
            }
            is GitHubUpdater.UpdateOutcome.Failed -> {
                val msg = "${rulesNote}${outcome.reason}"
                refreshUpdateSummary(if (interactive || rulesNote.isNotEmpty()) msg else null)
                if (interactive) {
                    appendLog("Update check: $msg")
                    showBanner(msg, BannerTone.ERROR, long = true)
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
            showBanner(
                "Enable 'Install unknown apps' for Hoho Rejoiner in Android Settings.",
                BannerTone.WARN,
                long = true,
            )
        }
    }

    private fun showBanner(
        message: String,
        tone: BannerTone = BannerTone.INFO,
        long: Boolean = false,
    ) {
        if (isFinishing || isDestroyed) return
        bannerDismissJob?.cancel()
        val density = resources.displayMetrics.density
        val card = binding.inAppToastCard
        card.background = GradientDrawable().apply {
            setColor(tone.bgColor)
            cornerRadius = 14f * density
            setStroke((1.2f * density).toInt().coerceAtLeast(1), tone.borderColor)
        }
        binding.inAppToastText.text = message
        card.animate().cancel()
        if (card.visibility != View.VISIBLE) {
            card.alpha = 0f
            card.translationY = 24f * density
            card.visibility = View.VISIBLE
        }
        card.animate()
            .alpha(1f)
            .translationY(0f)
            .setDuration(190L)
            .start()
        bannerDismissJob = lifecycleScope.launch {
            delay(if (long) 4_200L else 2_600L)
            hideBanner()
        }
    }

    private fun hideBanner() {
        bannerDismissJob?.cancel()
        val card = binding.inAppToastCard
        if (card.visibility != View.VISIBLE) return
        val density = resources.displayMetrics.density
        card.animate().cancel()
        card.animate()
            .alpha(0f)
            .translationY(16f * density)
            .setDuration(150L)
            .withEndAction {
                card.visibility = View.GONE
            }
            .start()
    }

    private fun stylePill(view: TextView, bgColor: Int, strokeColor: Int, textColor: Int) {
        val density = resources.displayMetrics.density
        view.background = GradientDrawable().apply {
            setColor(bgColor)
            cornerRadius = 999f * density
            setStroke((1f * density).toInt().coerceAtLeast(1), strokeColor)
        }
        view.setTextColor(textColor)
    }

    private fun styleBannerBox(view: TextView, bgColor: Int, strokeColor: Int) {
        val density = resources.displayMetrics.density
        view.background = GradientDrawable().apply {
            setColor(bgColor)
            cornerRadius = 11f * density
            setStroke((1f * density).toInt().coerceAtLeast(1), strokeColor)
        }
    }

    private fun appendLog(msg: String) {
        EventLogStore.record(msg)
        binding.logText.text = EventLogStore.formatForActivity()
    }
}
