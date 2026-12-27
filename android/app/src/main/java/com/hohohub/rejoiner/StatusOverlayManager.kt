package com.hohohub.rejoiner

import android.accessibilityservice.AccessibilityService
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.TextUtils
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.abs

/**
 * Ultra-lightweight floating on-screen status HUD built with plain Android Views
 * (~1-2 MB RAM, 0% idle CPU, completely detached when monitoring stops).
 *
 * Reads real timestamped events directly from [EventLogStore] so routine loop
 * heartbeats (which only change the header state badge) never overwrite actual
 * disconnect / force-stop / relaunch entries.
 */
class StatusOverlayManager(
    private val service: AccessibilityService,
    private val onStopRequested: () -> Unit,
) {
    enum class State(val label: String, val shortLabel: String, val dotColor: Int, val borderColor: Int, val pillBgColor: Int) {
        STARTING(
            "Starting",
            "BOOT",
            Color.parseColor("#F59E0B"),
            Color.parseColor("#66F59E0B"),
            Color.parseColor("#29F59E0B"),
        ),
        RUNNING(
            "Running",
            "LIVE",
            Color.parseColor("#22C55E"),
            Color.parseColor("#6622C55E"),
            Color.parseColor("#2922C55E"),
        ),
        RECOVERING(
            "Working",
            "FIX",
            Color.parseColor("#38BDF8"),
            Color.parseColor("#7738BDF8"),
            Color.parseColor("#290EA5E9"),
        ),
        WAITING(
            "Waiting",
            "WAIT",
            Color.parseColor("#94A3B8"),
            Color.parseColor("#5594A3B8"),
            Color.parseColor("#2494A3B8"),
        ),
        ISSUE(
            "Check app",
            "ALERT",
            Color.parseColor("#EF4444"),
            Color.parseColor("#88EF4444"),
            Color.parseColor("#2EEF4444"),
        ),
    }

    companion object {
        private const val TAG = "HohoHud"
        private const val MAX_LINES = 4
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val wm: WindowManager? =
        service.getSystemService(Context.WINDOW_SERVICE) as? WindowManager

    private var rootView: FrameLayout? = null
    private var layoutParams: WindowManager.LayoutParams? = null
    private var expandedCard: LinearLayout? = null
    private var minimizedPill: LinearLayout? = null
    private var expandedCardBg: GradientDrawable? = null
    private var minimizedPillBg: GradientDrawable? = null
    private var statusBadgeBg: GradientDrawable? = null
    private var expandedDotDrawable: GradientDrawable? = null
    private var minimizedDotDrawable: GradientDrawable? = null
    private var statusTitleView: TextView? = null
    private var minimizedTagView: TextView? = null
    private var logBodyView: TextView? = null

    private var isShowing = false
    private var isMinimized = false
    private var currentState: State = State.STARTING

    private val logListener: () -> Unit = {
        runOnMain {
            if (isShowing) refreshViews()
        }
    }

    fun show() {
        runOnMain {
            if (isShowing && rootView != null) {
                refreshViews()
                return@runOnMain
            }
            val windowManager = wm ?: return@runOnMain
            try {
                isMinimized = ConfigStore.loadOverlayMinimized(service)
                val (savedX, savedY) = ConfigStore.loadOverlayPosition(service)
                val overlayType = resolveWindowType()
                val params = WindowManager.LayoutParams(
                    WindowManager.LayoutParams.WRAP_CONTENT,
                    WindowManager.LayoutParams.WRAP_CONTENT,
                    overlayType,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                        WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                    PixelFormat.TRANSLUCENT,
                ).apply {
                    gravity = Gravity.TOP or Gravity.START
                    val metrics = service.resources.displayMetrics
                    val minVisibleW = if (isMinimized) dp(64) else dp(248)
                    val maxX = (metrics.widthPixels - minVisibleW).coerceAtLeast(0)
                    val maxY = (metrics.heightPixels - dp(64)).coerceAtLeast(0)
                    x = savedX.coerceIn(0, maxX)
                    y = savedY.coerceIn(0, maxY)
                }

                val root = buildViews(params)
                windowManager.addView(root, params)
                rootView = root
                layoutParams = params
                isShowing = true
                EventLogStore.addListener(logListener)
                refreshViews()
            } catch (e: Exception) {
                Log.w(TAG, "Could not attach status HUD: ${e.message}")
                cleanupReferences()
            }
        }
    }

    fun hide() {
        runOnMain {
            EventLogStore.removeListener(logListener)
            val view = rootView
            if (view != null && isShowing) {
                try {
                    wm?.removeViewImmediate(view)
                } catch (_: Exception) {
                    try {
                        wm?.removeView(view)
                    } catch (_: Exception) {
                    }
                }
            }
            cleanupReferences()
        }
    }

    /**
     * Updates ONLY the header status dot & label — does NOT touch event log history.
     */
    fun updateState(state: State) {
        runOnMain {
            currentState = state
            if (isShowing) {
                refreshViews()
            }
        }
    }

    /**
     * Re-clamps the overlay position after a screen rotation or display size change
     * so the HUD never disappears off-screen.
     */
    fun clampToDisplay() {
        runOnMain {
            val view = rootView ?: return@runOnMain
            val params = layoutParams ?: return@runOnMain
            if (!isShowing) return@runOnMain
            val metrics = service.resources.displayMetrics
            val visibleW = view.width.takeIf { it > 0 } ?: if (isMinimized) dp(64) else dp(248)
            val visibleH = view.height.takeIf { it > 0 } ?: dp(64)
            val maxX = (metrics.widthPixels - visibleW).coerceAtLeast(0)
            val maxY = (metrics.heightPixels - visibleH).coerceAtLeast(0)
            val clampedX = params.x.coerceIn(0, maxX)
            val clampedY = params.y.coerceIn(0, maxY)
            if (clampedX != params.x || clampedY != params.y) {
                params.x = clampedX
                params.y = clampedY
                try {
                    wm?.updateViewLayout(view, params)
                } catch (_: Exception) {
                }
            }
        }
    }

    private fun resolveWindowType(): Int {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && Settings.canDrawOverlays(service)) {
            return WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
        }
        return WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY
    }

    private fun cleanupReferences() {
        rootView = null
        layoutParams = null
        expandedCard = null
        minimizedPill = null
        expandedCardBg = null
        minimizedPillBg = null
        statusBadgeBg = null
        expandedDotDrawable = null
        minimizedDotDrawable = null
        statusTitleView = null
        minimizedTagView = null
        logBodyView = null
        isShowing = false
    }

    private fun refreshViews() {
        expandedDotDrawable?.setColor(currentState.dotColor)
        minimizedDotDrawable?.setColor(currentState.dotColor)
        expandedCardBg?.setStroke(dp(1), currentState.borderColor)
        minimizedPillBg?.setStroke(dp(1), currentState.borderColor)
        statusBadgeBg?.setColor(currentState.pillBgColor)
        statusTitleView?.text = currentState.label.uppercase()
        statusTitleView?.setTextColor(currentState.dotColor)
        minimizedTagView?.text = currentState.shortLabel
        minimizedTagView?.setTextColor(currentState.dotColor)
        val recent = EventLogStore.recentForHud(MAX_LINES)
        logBodyView?.text = if (recent.isEmpty()) {
            "Monitoring active"
        } else {
            recent.joinToString("\n")
        }
        expandedCard?.visibility = if (isMinimized) View.GONE else View.VISIBLE
        minimizedPill?.visibility = if (isMinimized) View.VISIBLE else View.GONE
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun buildViews(params: WindowManager.LayoutParams): FrameLayout {
        val container = FrameLayout(service)

        // --- Expanded Obsidian glass HUD card ---
        val cardBg = GradientDrawable().apply {
            setColor(Color.parseColor("#EB0E1420"))
            cornerRadius = dp(14).toFloat()
            setStroke(dp(1), currentState.borderColor)
        }
        val card = LinearLayout(service).apply {
            orientation = LinearLayout.VERTICAL
            background = cardBg
            setPadding(dp(10), dp(8), dp(10), dp(9))
            layoutParams = FrameLayout.LayoutParams(dp(248), FrameLayout.LayoutParams.WRAP_CONTENT)
        }

        val header = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
        }

        val logoWrap = FrameLayout(service).apply {
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#2238BDF8"))
                cornerRadius = dp(7).toFloat()
                setStroke(dp(1), Color.parseColor("#4438BDF8"))
            }
            setPadding(dp(3), dp(3), dp(3), dp(3))
            layoutParams = LinearLayout.LayoutParams(dp(24), dp(24)).apply {
                marginEnd = dp(7)
            }
        }
        val headerLogo = ImageView(service).apply {
            setImageResource(R.drawable.hoho_logo)
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Hoho Hub"
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
        }
        logoWrap.addView(headerLogo)

        val badgeBg = GradientDrawable().apply {
            setColor(currentState.pillBgColor)
            cornerRadius = dp(999).toFloat()
        }
        val statusBadge = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = badgeBg
            setPadding(dp(7), dp(3), dp(8), dp(3))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
        }

        val expDotDrawable = makeCircle(currentState.dotColor)
        val dot = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(dp(7), dp(7)).apply {
                marginEnd = dp(5)
            }
            background = expDotDrawable
        }

        val title = TextView(service).apply {
            text = currentState.label.uppercase()
            setTextColor(currentState.dotColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f)
            typeface = Typeface.MONOSPACE
            setTypeface(typeface, Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        statusBadge.addView(dot)
        statusBadge.addView(title)

        val spacer = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(0, dp(1), 1f)
        }

        val btnMin = makeHeaderButton("—", Color.parseColor("#243044"), Color.parseColor("#CBD5E1")) {
            isMinimized = true
            ConfigStore.saveOverlayMinimized(service, true)
            refreshViews()
        }

        val btnStop = makeHeaderButton("■", Color.parseColor("#D9DC2626"), Color.WHITE) {
            onStopRequested()
        }.apply {
            (layoutParams as LinearLayout.LayoutParams).marginStart = dp(5)
        }

        header.addView(logoWrap)
        header.addView(statusBadge)
        header.addView(spacer)
        header.addView(btnMin)
        header.addView(btnStop)

        attachDragTouchListener(header, params, onTap = null)

        val logView = TextView(service).apply {
            setTextColor(Color.parseColor("#CBD5E1"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f)
            typeface = Typeface.MONOSPACE
            maxLines = MAX_LINES + 1
            setLineSpacing(dp(2).toFloat(), 1f)
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#CC080B10"))
                cornerRadius = dp(9).toFloat()
                setStroke(dp(1), Color.parseColor("#33223047"))
            }
            setPadding(dp(8), dp(6), dp(8), dp(6))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                topMargin = dp(7)
            }
        }

        card.addView(header)
        card.addView(logView)

        // --- Minimized compact draggable Obsidian capsule pill ---
        val pillBg = GradientDrawable().apply {
            setColor(Color.parseColor("#F00E1420"))
            cornerRadius = dp(999).toFloat()
            setStroke(dp(1), currentState.borderColor)
        }
        val pill = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = pillBg
            setPadding(dp(8), dp(6), dp(10), dp(6))
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
            )
        }

        val minLogo = ImageView(service).apply {
            setImageResource(R.drawable.hoho_logo)
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Hoho Hub"
            layoutParams = LinearLayout.LayoutParams(dp(20), dp(20)).apply {
                marginEnd = dp(6)
            }
        }

        val minDotDrawable = makeCircle(currentState.dotColor)
        val minDot = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(dp(7), dp(7)).apply {
                marginEnd = dp(5)
            }
            background = minDotDrawable
        }

        val minTag = TextView(service).apply {
            text = currentState.shortLabel
            setTextColor(currentState.dotColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f)
            typeface = Typeface.MONOSPACE
            setTypeface(typeface, Typeface.BOLD)
            maxLines = 1
        }

        pill.addView(minLogo)
        pill.addView(minDot)
        pill.addView(minTag)

        attachDragTouchListener(pill, params) {
            isMinimized = false
            ConfigStore.saveOverlayMinimized(service, false)
            refreshViews()
        }

        container.addView(card)
        container.addView(pill)

        expandedCard = card
        minimizedPill = pill
        expandedCardBg = cardBg
        minimizedPillBg = pillBg
        statusBadgeBg = badgeBg
        expandedDotDrawable = expDotDrawable
        minimizedDotDrawable = minDotDrawable
        statusTitleView = title
        minimizedTagView = minTag
        logBodyView = logView

        return container
    }

    private fun makeHeaderButton(
        symbol: String,
        bgColor: Int,
        fgColor: Int,
        onClick: () -> Unit,
    ): TextView {
        return TextView(service).apply {
            text = symbol
            setTextColor(fgColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setTypeface(Typeface.DEFAULT_BOLD)
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                setColor(bgColor)
                cornerRadius = dp(7).toFloat()
            }
            layoutParams = LinearLayout.LayoutParams(dp(26), dp(24))
            setOnClickListener { onClick() }
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun attachDragTouchListener(
        target: View,
        params: WindowManager.LayoutParams,
        onTap: (() -> Unit)?,
    ) {
        val touchSlop = dp(6)
        var startX = 0
        var startY = 0
        var downRawX = 0f
        var downRawY = 0f
        var dragged = false

        target.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    startX = params.x
                    startY = params.y
                    downRawX = event.rawX
                    downRawY = event.rawY
                    dragged = false
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = (event.rawX - downRawX).toInt()
                    val dy = (event.rawY - downRawY).toInt()
                    if (!dragged && (abs(dx) > touchSlop || abs(dy) > touchSlop)) {
                        dragged = true
                    }
                    if (dragged) {
                        val metrics = service.resources.displayMetrics
                        val view = rootView
                        val visibleW = view?.width?.takeIf { it > 0 } ?: if (isMinimized) dp(64) else dp(248)
                        val visibleH = view?.height?.takeIf { it > 0 } ?: dp(64)
                        val maxX = (metrics.widthPixels - visibleW).coerceAtLeast(0)
                        val maxY = (metrics.heightPixels - visibleH).coerceAtLeast(0)
                        params.x = (startX + dx).coerceIn(0, maxX)
                        params.y = (startY + dy).coerceIn(0, maxY)
                        if (view != null && isShowing) {
                            try {
                                wm?.updateViewLayout(view, params)
                            } catch (_: Exception) {
                            }
                        }
                    }
                    true
                }
                MotionEvent.ACTION_UP -> {
                    if (dragged) {
                        ConfigStore.saveOverlayPosition(service, params.x, params.y)
                    } else {
                        onTap?.invoke()
                    }
                    true
                }
                else -> false
            }
        }
    }

    private fun makeCircle(color: Int): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(color)
        }

    private fun dp(value: Int): Int =
        (value * service.resources.displayMetrics.density + 0.5f).toInt()

    private fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            mainHandler.post(block)
        }
    }
}
