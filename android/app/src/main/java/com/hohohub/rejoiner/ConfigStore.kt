package com.hohohub.rejoiner

import android.content.Context
import java.net.URI

data class RejoinConfig(
    val packageName: String = "com.roblox.client",
    val placeId: String = "",
    val privateLink: String = "",
    val webhookUrl: String = "",
    val useRoot: Boolean = false,
    val enabled: Boolean = false,
)

object ConfigStore {
    private const val PREFS = "hoho_rejoiner"
    private val packagePattern = Regex("^[A-Za-z0-9_]+(?:\\.[A-Za-z0-9_]+)+$")
    private val placePattern = Regex("^[0-9]{1,20}$")

    fun load(ctx: Context): RejoinConfig {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return RejoinConfig(
            packageName = p.getString("package", "com.roblox.client") ?: "com.roblox.client",
            placeId = p.getString("place_id", "") ?: "",
            privateLink = p.getString("private_link", "") ?: "",
            webhookUrl = p.getString("webhook", "") ?: "",
            useRoot = p.getBoolean("use_root", false),
            enabled = p.getBoolean("enabled", false),
        )
    }

    fun save(ctx: Context, cfg: RejoinConfig) {
        validate(cfg)
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("package", cfg.packageName.trim())
            .putString("place_id", cfg.placeId.trim())
            .putString("private_link", cfg.privateLink.trim())
            .putString("webhook", cfg.webhookUrl.trim())
            .putBoolean("use_root", cfg.useRoot)
            .putBoolean("enabled", cfg.enabled)
            .apply()
    }

    fun validate(cfg: RejoinConfig) {
        require(packagePattern.matches(cfg.packageName.trim())) {
            "Enter a valid Android package name, for example com.roblox.client."
        }
        require(cfg.placeId.isBlank() || placePattern.matches(cfg.placeId.trim())) {
            "Place ID must contain only numbers."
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
                uri.userInfo == null && (uri.port == -1 || uri.port == 443)
            val validRoblox = uri.scheme.equals("roblox", true)
            require(validHttps || validRoblox) {
                "Use an HTTPS Roblox link or a roblox:// link."
            }
        }
        if (cfg.webhookUrl.isNotBlank()) {
            val uri = try { URI(cfg.webhookUrl.trim()) } catch (_: Exception) {
                throw IllegalArgumentException("The Discord webhook URL is invalid.")
            }
            val host = uri.host?.lowercase().orEmpty()
            require(uri.scheme.equals("https", true) &&
                (host == "discord.com" || host == "discordapp.com") &&
                uri.path.startsWith("/api/webhooks/") && uri.userInfo == null) {
                "Webhook must be a Discord HTTPS webhook URL."
            }
        }
    }

    fun buildDeeplink(cfg: RejoinConfig): String {
        validate(cfg)
        if (cfg.privateLink.isNotBlank()) return cfg.privateLink.trim()
        return "roblox://experiences/start?placeId=${cfg.placeId.trim()}"
    }
}
