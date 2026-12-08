package com.hohohub.rejoiner

import android.content.Context

data class RejoinConfig(
    val packageName: String = "com.roblox.client",
    val placeId: String = "",
    val privateLink: String = "",
    val webhookUrl: String = "",
    val useRoot: Boolean = true,
    val enabled: Boolean = true,
)

object ConfigStore {
    private const val PREFS = "hoho_rejoiner"

    fun load(ctx: Context): RejoinConfig {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return RejoinConfig(
            packageName = p.getString("package", "com.roblox.client") ?: "com.roblox.client",
            placeId = p.getString("place_id", "") ?: "",
            privateLink = p.getString("private_link", "") ?: "",
            webhookUrl = p.getString("webhook", "") ?: "",
            useRoot = p.getBoolean("use_root", true),
            enabled = p.getBoolean("enabled", true),
        )
    }

    fun save(ctx: Context, cfg: RejoinConfig) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("package", cfg.packageName.trim())
            .putString("place_id", cfg.placeId.trim())
            .putString("private_link", cfg.privateLink.trim())
            .putString("webhook", cfg.webhookUrl.trim())
            .putBoolean("use_root", cfg.useRoot)
            .putBoolean("enabled", cfg.enabled)
            .apply()
    }

    fun buildDeeplink(cfg: RejoinConfig): String {
        if (cfg.privateLink.isNotBlank()) return cfg.privateLink.trim()
        require(cfg.placeId.isNotBlank()) { "placeId or privateLink required" }
        return "roblox://experiences/start?placeId=${cfg.placeId.trim()}"
    }
}
