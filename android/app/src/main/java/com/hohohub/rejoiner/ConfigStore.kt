package com.hohohub.rejoiner

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI

data class TargetProfile(
    val packageName: String,
    val placeId: String = "",
    val privateLink: String = "",
    val enabled: Boolean = true,
    val label: String = "",
)

data class RejoinConfig(
    val packageName: String = "com.roblox.client",
    val placeId: String = "",
    val privateLink: String = "",
    val webhookUrl: String = "",
    val enabled: Boolean = false,
    val autoUpdate: Boolean = true,
    val showOverlay: Boolean = true,
    val ocrEnabled: Boolean = true,
    val ocrCenterCrop: Boolean = true,
    val ocrIntervalSeconds: Int = 12,
    val absenceCheckSeconds: Int = 6,
    val rejoinCooldownSeconds: Int = 10,
    val confirmChecks: Int = 2,
    val profiles: List<TargetProfile> = emptyList(),
)

data class DetectionRules(
    val rulesVersion: Int,
    val badText: List<String>,
)

object ConfigStore {
    private const val PREFS = "hoho_rejoiner"
    private const val RULES_SEP = "\n"
    private val packagePattern = Regex("^[A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z][A-Za-z0-9_]*)+$")
    private val placePattern = Regex("^(?!0+$)[0-9]{1,20}$")
    private val robloxPlaceQueryPattern = Regex("^placeId=(?!0+$)[0-9]{1,20}$")
    private val discordWebhookPathPattern = Regex("^/api/webhooks/[0-9]+/[A-Za-z0-9._-]+/?$")
    private val publicGamePathPattern = Regex("^/games/((?!0+$)[0-9]{1,20})(?:/.*)?$")

    @Volatile private var cachedConfig: RejoinConfig? = null
    @Volatile private var cachedRules: DetectionRules? = null

    val DEFAULT_BAD_TEXT = listOf(
        "disconnected from the game",
        "disconnected from this experience",
        "you were disconnected from this experience",
        "disconnected for being idle",
        "lost connection to the game server",
        "lost connection to game server",
        "lost connection due to",
        "connection lost",
        "lost connection",
        "error code: 256",
        "error code 256",
        "error code: 266",
        "error code 266",
        "error code: 268",
        "error code 268",
        "error 268",
        "error code: 272",
        "error code 272",
        "error code: 277",
        "error code 277",
        "error 277",
        "code:277",
        "code: 277",
        "error code: 278",
        "error code 278",
        "error 278",
        "error code: 279",
        "error code 279",
        "error 279",
        "code:279",
        "code: 279",
        "error code: 529",
        "error code 529",
        "error code: 1026",
        "error code 1026",
        "please check your internet",
        "roblox has stopped",
        "left the game",
        "you were kicked",
        "kicked from",
        "network error",
        "unable to connect",
        "failed to connect"
    )

    fun load(ctx: Context): RejoinConfig {
        cachedConfig?.let { return it }
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return RejoinConfig(
            packageName = p.getString("package", "com.roblox.client") ?: "com.roblox.client",
            placeId = p.getString("place_id", "") ?: "",
            privateLink = p.getString("private_link", "") ?: "",
            webhookUrl = p.getString("webhook", "") ?: "",
            enabled = p.getBoolean("enabled", false),
            autoUpdate = p.getBoolean("auto_update", true),
            showOverlay = p.getBoolean("show_overlay", true),
            ocrEnabled = p.getBoolean("ocr_enabled", true),
            ocrCenterCrop = p.getBoolean("ocr_center_crop", true),
            ocrIntervalSeconds = p.getInt("ocr_interval_s", 12).coerceIn(3, 120),
            absenceCheckSeconds = p.getInt("absence_check_s", 6).coerceIn(2, 60),
            rejoinCooldownSeconds = p.getInt("rejoin_cooldown_s", 10).coerceIn(3, 120),
            confirmChecks = p.getInt("confirm_checks", 2).coerceIn(1, 3),
            profiles = decodeProfiles(p.getString("profiles_json", null)),
        ).also { cachedConfig = it }
    }

    fun save(ctx: Context, cfg: RejoinConfig) {
        val enabledProfiles = cfg.profiles.filter { it.enabled && it.packageName.isNotBlank() }
        if (enabledProfiles.isNotEmpty()) {
            for (profile in enabledProfiles) {
                validate(toTargetConfig(cfg, profile))
            }
        } else {
            validate(cfg)
        }
        val normalizedProfiles = cfg.profiles.map { profile ->
            profile.copy(
                packageName = profile.packageName.trim(),
                placeId = profile.placeId.trim(),
                privateLink = profile.privateLink.trim(),
                label = profile.label.trim(),
            )
        }
        val normalized = cfg.copy(
            packageName = cfg.packageName.trim(),
            placeId = cfg.placeId.trim(),
            privateLink = cfg.privateLink.trim(),
            webhookUrl = cfg.webhookUrl.trim(),
            profiles = normalizedProfiles,
        )
        cachedConfig = normalized
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("package", normalized.packageName)
            .putString("place_id", normalized.placeId)
            .putString("private_link", normalized.privateLink)
            .putString("webhook", normalized.webhookUrl)
            .remove("use_root")
            .putBoolean("enabled", normalized.enabled)
            .putBoolean("auto_update", normalized.autoUpdate)
            .putBoolean("show_overlay", normalized.showOverlay)
            .putBoolean("ocr_enabled", normalized.ocrEnabled)
            .putBoolean("ocr_center_crop", normalized.ocrCenterCrop)
            .putInt("ocr_interval_s", normalized.ocrIntervalSeconds)
            .putInt("absence_check_s", normalized.absenceCheckSeconds)
            .putInt("rejoin_cooldown_s", normalized.rejoinCooldownSeconds)
            .putInt("confirm_checks", normalized.confirmChecks)
            .putString("profiles_json", encodeProfiles(normalized.profiles))
            .apply()
    }

    fun activeTargets(cfg: RejoinConfig): List<TargetProfile> {
        val enabled = cfg.profiles.filter { it.enabled && it.packageName.isNotBlank() }
        if (enabled.isNotEmpty()) return enabled
        return listOf(
            TargetProfile(
                packageName = cfg.packageName,
                placeId = cfg.placeId,
                privateLink = cfg.privateLink,
                enabled = true,
                label = cfg.packageName,
            )
        )
    }

    fun toTargetConfig(base: RejoinConfig, target: TargetProfile): RejoinConfig = base.copy(
        packageName = target.packageName.trim(),
        placeId = target.placeId.trim(),
        privateLink = target.privateLink.trim(),
        profiles = emptyList(),
    )

    private fun encodeProfiles(profiles: List<TargetProfile>): String {
        val arr = JSONArray()
        for (item in profiles) {
            arr.put(
                JSONObject()
                    .put("package", item.packageName)
                    .put("place_id", item.placeId)
                    .put("private_link", item.privateLink)
                    .put("enabled", item.enabled)
                    .put("label", item.label)
            )
        }
        return arr.toString()
    }

    private fun decodeProfiles(raw: String?): List<TargetProfile> {
        if (raw.isNullOrBlank()) return emptyList()
        return try {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val obj = arr.optJSONObject(i) ?: continue
                    val pkg = obj.optString("package", "").trim()
                    if (pkg.isBlank()) continue
                    add(
                        TargetProfile(
                            packageName = pkg,
                            placeId = obj.optString("place_id", "").trim(),
                            privateLink = obj.optString("private_link", "").trim(),
                            enabled = obj.optBoolean("enabled", true),
                            label = obj.optString("label", "").trim(),
                        )
                    )
                }
            }
        } catch (_: Exception) {
            emptyList()
        }
    }

    fun setEnabled(ctx: Context, enabled: Boolean) {
        cachedConfig = cachedConfig?.copy(enabled = enabled)
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putBoolean("enabled", enabled)
            .apply()
    }

    fun setAutoUpdate(ctx: Context, enabled: Boolean) {
        cachedConfig = cachedConfig?.copy(autoUpdate = enabled)
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putBoolean("auto_update", enabled)
            .apply()
    }

    fun loadOverlayPosition(ctx: Context): Pair<Int, Int> {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return Pair(p.getInt("overlay_x", 16), p.getInt("overlay_y", 140))
    }

    fun saveOverlayPosition(ctx: Context, x: Int, y: Int) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putInt("overlay_x", x)
            .putInt("overlay_y", y)
            .apply()
    }

    fun loadOverlayMinimized(ctx: Context): Boolean =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean("overlay_minimized", false)

    fun saveOverlayMinimized(ctx: Context, minimized: Boolean) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putBoolean("overlay_minimized", minimized)
            .apply()
    }

    fun loadRules(ctx: Context): DetectionRules {
        cachedRules?.let { return it }
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val version = p.getInt("rules_version", 6)
        val rawBad = p.getString("rules_bad_text", null)
        // Migrate older cached rules (< v6) to pick up Error 256 / lost connection due to.
        val bad = if (version < 6) {
            DEFAULT_BAD_TEXT
        } else {
            rawBad?.split(RULES_SEP)?.map { it.trim() }?.filter { it.isNotEmpty() && it != "disconnected" }
                ?.takeIf { it.isNotEmpty() } ?: DEFAULT_BAD_TEXT
        }
        return DetectionRules(version.coerceAtLeast(6), bad).also { cachedRules = it }
    }

    fun saveRules(ctx: Context, rules: DetectionRules) {
        val sanitized = rules.badText.filter { it != "disconnected" }
        cachedRules = DetectionRules(rules.rulesVersion, sanitized)
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putInt("rules_version", rules.rulesVersion)
            .putString("rules_bad_text", sanitized.joinToString(RULES_SEP))
            .remove("rules_click_labels")
            .apply()
    }

    fun savePendingUpdate(ctx: Context, filePath: String, version: String) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("pending_update_path", filePath)
            .putString("pending_update_version", version)
            .apply()
    }

    fun loadPendingUpdate(ctx: Context): Pair<String, String>? {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val path = p.getString("pending_update_path", null)?.takeIf { it.isNotBlank() } ?: return null
        val ver = p.getString("pending_update_version", null)?.takeIf { it.isNotBlank() } ?: return null
        return Pair(path, ver)
    }

    fun clearPendingUpdate(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .remove("pending_update_path")
            .remove("pending_update_version")
            .apply()
    }

    fun lastUpdateCheckMs(ctx: Context): Long =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getLong("last_update_check_ms", 0L)

    fun recordUpdateCheckMs(ctx: Context, nowMs: Long = System.currentTimeMillis()) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putLong("last_update_check_ms", nowMs)
            .apply()
    }

    fun validate(cfg: RejoinConfig) {
        val enabledProfiles = cfg.profiles.filter { it.enabled }
        if (enabledProfiles.isNotEmpty()) {
            for (profile in enabledProfiles) {
                validate(toTargetConfig(cfg, profile))
            }
            return
        }
        require(cfg.packageName.trim().length <= 255 && packagePattern.matches(cfg.packageName.trim())) {
            "Enter a valid Android package name, for example com.roblox.client."
        }
        require(cfg.placeId.isBlank() || placePattern.matches(cfg.placeId.trim())) {
            "Place ID must be a positive number."
        }
        require(cfg.privateLink.isNotBlank() || cfg.placeId.isNotBlank()) {
            "Enter a Place ID or a Roblox share/private-server link."
        }
        require(cfg.privateLink.isBlank() || cfg.placeId.isBlank()) {
            "Use either a Place ID or a Roblox link, not both."
        }
        if (cfg.privateLink.isNotBlank()) {
            val uri = try { URI(cfg.privateLink.trim()) } catch (_: Exception) {
                throw IllegalArgumentException("The Roblox link is not a valid URL.")
            }
            val host = uri.host?.lowercase().orEmpty()
            val validHttps = uri.scheme.equals("https", true) &&
                (host == "roblox.com" || host.endsWith(".roblox.com")) &&
                uri.path.isNotBlank() && uri.userInfo == null &&
                (uri.port == -1 || uri.port == 443) && uri.fragment == null
            val validRoblox = uri.scheme.equals("roblox", true) &&
                uri.host == "experiences" && uri.path == "/start" &&
                uri.query?.split("&")?.any { robloxPlaceQueryPattern.matches(it) } == true
            require(validHttps || validRoblox) {
                "Use an HTTPS Roblox link or a roblox:// link."
            }
        }
        if (cfg.webhookUrl.isNotBlank()) {
            val uri = try { URI(cfg.webhookUrl.trim()) } catch (_: Exception) {
                throw IllegalArgumentException("The Discord webhook URL is invalid.")
            }
            val host = uri.host?.lowercase().orEmpty()
            val validDiscordHost = host == "discord.com" ||
                host == "discordapp.com" ||
                host == "canary.discord.com" ||
                host == "ptb.discord.com"
            require(uri.scheme.equals("https", true) &&
                validDiscordHost &&
                discordWebhookPathPattern.matches(uri.path.orEmpty()) &&
                uri.userInfo == null && (uri.port == -1 || uri.port == 443) &&
                uri.query == null && uri.fragment == null) {
                "Webhook must be a Discord HTTPS webhook URL."
            }
        }
        require(cfg.ocrIntervalSeconds in 3..120) {
            "Screen scan interval must be between 3 and 120 seconds."
        }
        require(cfg.absenceCheckSeconds in 2..60) {
            "Crash check interval must be between 2 and 60 seconds."
        }
        require(cfg.rejoinCooldownSeconds in 3..120) {
            "Rejoin cooldown must be between 3 and 120 seconds."
        }
        require(cfg.confirmChecks in 1..3) {
            "Confirmation checks must be 1, 2, or 3."
        }
    }

    /**
     * Extracts a public Place ID from a standard Roblox game URL such as
     * https://www.roblox.com/games/2753915549/Blox-Fruits (when it is not a
     * private-server link), so Roblox joins the experience directly instead
     * of stopping on the game details page.
     */
    private fun extractPublicGamePlaceId(rawUrl: String): String? {
        val uri = try { URI(rawUrl.trim()) } catch (_: Exception) { return null }
        if (!uri.scheme.equals("https", true)) return null
        val host = uri.host?.lowercase().orEmpty()
        if (host != "roblox.com" && !host.endsWith(".roblox.com")) return null
        val query = uri.rawQuery.orEmpty()
        val hasPrivateParam = query.split("&").any { pair ->
            val key = pair.substringBefore("=", "")
            key.equals("privateServerLinkCode", ignoreCase = true) ||
                key.equals("linkCode", ignoreCase = true) ||
                key.equals("code", ignoreCase = true)
        }
        if (hasPrivateParam) {
            return null
        }
        val match = publicGamePathPattern.matchEntire(uri.path.orEmpty())
        return match?.groupValues?.getOrNull(1)
    }

    fun buildDeeplink(cfg: RejoinConfig): String {
        validate(cfg)
        if (cfg.privateLink.isNotBlank()) {
            val trimmed = cfg.privateLink.trim()
            val publicPlaceId = extractPublicGamePlaceId(trimmed)
            if (publicPlaceId != null) {
                return "roblox://experiences/start?placeId=$publicPlaceId"
            }
            return trimmed
        }
        return "roblox://experiences/start?placeId=${cfg.placeId.trim()}"
    }
}
