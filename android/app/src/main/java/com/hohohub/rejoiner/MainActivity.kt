package com.hohohub.rejoiner

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import android.text.TextUtils
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import com.hohohub.rejoiner.databinding.ActivityMainBinding
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

class MainActivity : AppCompatActivity() {

    private lateinit var binding: ActivityMainBinding
    private var rootCheckJob: Job? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)

        loadIntoUi()
        refreshStatus()

        binding.btnAccessibility.setOnClickListener {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }

        binding.btnBattery.setOnClickListener {
            requestBatteryUnrestricted()
        }

        binding.btnToggleMonitoring.setOnClickListener {
            val current = ConfigStore.load(this)
            val next = current.copy(enabled = !current.enabled)
            try {
                ConfigStore.validate(next)
                ConfigStore.save(this, next)
                refreshStatus()
                appendLog(if (next.enabled) "Monitoring enabled" else "Monitoring paused")
            } catch (e: IllegalArgumentException) {
                Toast.makeText(this, e.message ?: "Save a valid target first", Toast.LENGTH_LONG).show()
            }
        }

        binding.btnRefreshRoot.setOnClickListener {
            refreshStatus(force = true)
        }

        binding.btnSave.setOnClickListener {
            val cfg = RejoinConfig(
                packageName = binding.inputPackage.text.toString().ifBlank { "com.roblox.client" },
                placeId = binding.inputPlaceId.text.toString(),
                privateLink = binding.inputPrivateLink.text.toString(),
                webhookUrl = binding.inputWebhook.text.toString(),
                useRoot = binding.checkUseRoot.isChecked,
                enabled = ConfigStore.load(this).enabled,
            )
            try {
                ConfigStore.save(this, cfg)
                if (cfg.useRoot) refreshStatus(force = true)
                appendLog("Configuration saved for ${cfg.packageName}")
                Toast.makeText(this, "Configuration saved", Toast.LENGTH_SHORT).show()
            } catch (e: IllegalArgumentException) {
                Toast.makeText(this, e.message ?: "Check your settings", Toast.LENGTH_LONG).show()
            }
        }

        binding.btnTestRejoin.setOnClickListener {
            val cfg = ConfigStore.load(this)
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
    }

    override fun onResume() {
        super.onResume()
        refreshStatus()
    }

    private fun loadIntoUi() {
        val cfg = ConfigStore.load(this)
        binding.inputPackage.setText(cfg.packageName)
        binding.inputPlaceId.setText(cfg.placeId)
        binding.inputPrivateLink.setText(cfg.privateLink)
        binding.inputWebhook.setText(cfg.webhookUrl)
        binding.checkUseRoot.isChecked = cfg.useRoot
        binding.btnToggleMonitoring.text =
            if (cfg.enabled) "Stop monitoring" else "Start monitoring"
    }

    private fun refreshStatus(force: Boolean = false) {
        val cfg = ConfigStore.load(this)
        binding.statusText.text = buildString {
            append("Monitoring: ")
            append(if (cfg.enabled) "Enabled" else "Paused")
            append("\nAccessibility: ")
            append(if (isAccessibilityEnabled()) "Enabled" else "Needs setup")
            append("\nMonitoring service: ")
            append(if (RejoinAccessibilityService.instance != null) "Connected" else "Not connected")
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
        val expected = "$packageName/${RejoinAccessibilityService::class.java.canonicalName}"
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
                if (splitter.next().equals(expected, ignoreCase = true)) return true
            }
            false
        } catch (_: Exception) {
            false
        }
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

    private fun appendLog(msg: String) {
        val old = binding.logText.text?.toString() ?: ""
        binding.logText.text = "$msg\n$old".take(2000)
    }
}
