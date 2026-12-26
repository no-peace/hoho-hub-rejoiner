package com.hohohub.rejoiner

import android.os.Handler
import android.os.Looper
import java.text.SimpleDateFormat
import java.util.ArrayDeque
import java.util.Date
import java.util.Locale
import java.util.concurrent.CopyOnWriteArraySet

/**
 * Single source of truth for timestamped activity events shared between
 * RejoinAccessibilityService, StatusOverlayManager (floating HUD), and MainActivity.
 *
 * Separates real lifecycle/recovery events from routine loop heartbeats so the HUD
 * and MainActivity logs stay accurate, synchronized, and never lose relaunch entries.
 *
 * Every entry carries both a full human-readable message (for MainActivity) and a
 * short OCR-safe HUD message that never contains Roblox disconnect-rule keywords
 * (preventing the floating HUD from ever triggering fullscreen OCR).
 */
object EventLogStore {
    private const val MAX_ENTRIES = 60
    private const val DEDUP_WINDOW_MS = 2_000L

    data class Entry(
        val timestampMs: Long,
        val timeText: String,
        val fullMessage: String,
        val hudMessage: String,
    )

    private val mainHandler = Handler(Looper.getMainLooper())
    private val lock = Any()
    private val timeFormat = SimpleDateFormat("HH:mm:ss", Locale.US)
    private val entries = ArrayDeque<Entry>(MAX_ENTRIES + 1)
    private val listeners = CopyOnWriteArraySet<() -> Unit>()

    private val ocrUnsafeTokens = listOf(
        "disconnected",
        "connection lost",
        "lost connection",
        "lost connection due to",
        "error code",
        "error 256",
        "error 257",
        "error 260",
        "error 261",
        "error 262",
        "error 264",
        "error 266",
        "error 267",
        "error 268",
        "error 269",
        "error 270",
        "error 271",
        "error 272",
        "error 273",
        "error 274",
        "error 275",
        "error 276",
        "error 277",
        "error 278",
        "error 279",
        "error 291",
        "error 292",
        "error 517",
        "error 529",
        "error 600",
        "error 610",
        "error 769",
        "error 772",
        "error 1026",
        "code:256",
        "code: 256",
        "code:267",
        "code: 267",
        "code:268",
        "code: 268",
        "code:277",
        "code: 277",
        "code:279",
        "code: 279",
        "code:600",
        "code: 600",
        "banned",
        "you were kicked",
        "kicked from",
        "left the game",
        "network error",
        "please check your internet",
        "unable to connect",
        "failed to connect",
        "roblox has stopped",
        "joining server",
        "connecting to server",
        "loading...",
        "please wait",
    )

    @Volatile
    private var dynamicUnsafeTokens: List<String> = emptyList()

    fun updateDynamicUnsafeTokens(rules: Collection<String>) {
        dynamicUnsafeTokens = rules
            .map { it.trim().lowercase(Locale.US) }
            .filter { it.length >= 4 }
            .distinct()
    }

    fun record(fullMessage: String, hudMessage: String = fullMessage) {
        val cleanFull = fullMessage.trim()
        if (cleanFull.isEmpty()) return
        val cleanHud = sanitizeForHud(hudMessage.trim().ifEmpty { cleanFull })
        val now = System.currentTimeMillis()

        synchronized(lock) {
            val prev = entries.peekLast()
            if (prev != null &&
                prev.fullMessage == cleanFull &&
                now - prev.timestampMs < DEDUP_WINDOW_MS
            ) {
                return
            }
            val timeText = timeFormat.format(Date(now))
            entries.addLast(
                Entry(
                    timestampMs = now,
                    timeText = timeText,
                    fullMessage = cleanFull,
                    hudMessage = cleanHud,
                )
            )
            while (entries.size > MAX_ENTRIES) {
                entries.removeFirst()
            }
        }
        notifyListeners()
    }

    fun recentForHud(maxLines: Int = 4): List<String> {
        synchronized(lock) {
            if (entries.isEmpty()) return emptyList()
            val list = entries.toList()
            val start = (list.size - maxLines).coerceAtLeast(0)
            return list.subList(start, list.size).map { "${it.timeText} ${it.hudMessage}" }
        }
    }

    fun formatForActivity(maxLines: Int = 40): String {
        synchronized(lock) {
            if (entries.isEmpty()) return "Activity log appears here."
            val list = entries.toList()
            val start = (list.size - maxLines).coerceAtLeast(0)
            return list.subList(start, list.size)
                .asReversed()
                .joinToString("\n") { "${it.timeText} · ${it.fullMessage}" }
        }
    }

    fun addListener(listener: () -> Unit) {
        listeners.add(listener)
    }

    fun removeListener(listener: () -> Unit) {
        listeners.remove(listener)
    }

    private fun notifyListeners() {
        val dispatch = {
            for (listener in listeners) {
                try {
                    listener()
                } catch (_: Exception) {
                }
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            dispatch()
        } else {
            mainHandler.post(dispatch)
        }
    }

    private fun sanitizeForHud(raw: String): String {
        val low = raw.lowercase(Locale.US)
        if (ocrUnsafeTokens.any { low.contains(it) } ||
            dynamicUnsafeTokens.any { low.contains(it) }
        ) {
            return "Recovery event"
        }
        return raw.take(36)
    }
}
