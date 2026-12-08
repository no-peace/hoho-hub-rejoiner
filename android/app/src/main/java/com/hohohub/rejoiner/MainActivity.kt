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
import com.hohohub.rejoiner.databinding.ActivityMainBinding

class MainActivity : AppCompatActivity() {

    private lateinit var binding: ActivityMainBinding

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

        binding.btnSave.setOnClickListener {
            val cfg = RejoinConfig(
                packageName = binding.inputPackage.text.toString().ifBlank { "com.roblox.client" },
                placeId = binding.inputPlaceId.text.toString(),
                privateLink = binding.inputPrivateLink.text.toString(),
                webhookUrl = binding.inputWebhook.text.toString(),
                useRoot = binding.checkUseRoot.isChecked,
                enabled = true,
            )
            if (cfg.placeId.isBlank() && cfg.privateLink.isBlank()) {
                Toast.makeText(this, "Need Place ID or private link", Toast.LENGTH_LONG).show()
                return@setOnClickListener
            }
            ConfigStore.save(this, cfg)
            appendLog("Config saved for ${cfg.packageName}")
            Toast.makeText(this, "Saved", Toast.LENGTH_SHORT).show()
        }

        binding.btnTestRejoin.setOnClickListener {
            val cfg = ConfigStore.load(this)
            val ok = RejoinEngine.launchDeeplink(this, cfg)
            appendLog(if (ok) "Test rejoin sent" else "Test rejoin failed")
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
    }

    private fun refreshStatus() {
        val a11y = isAccessibilityEnabled()
        val root = RootHelper.hasRoot()
        binding.statusText.text = buildString {
            append("Accessibility: ").append(if (a11y) "ON" else "OFF – enable it")
            append("\nRoot: ").append(if (root) "YES" else "NO (non-root mode still works)")
            append("\nService instance: ")
            append(if (RejoinAccessibilityService.instance != null) "running" else "not bound yet")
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
            Toast.makeText(this, "Already unrestricted", Toast.LENGTH_SHORT).show()
            return
        }
        try {
            val i = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(i)
        } catch (_: Exception) {
            startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
        }
    }

    private fun appendLog(msg: String) {
        val old = binding.logText.text?.toString() ?: ""
        binding.logText.text = "$msg\n$old".take(2000)
    }
}
