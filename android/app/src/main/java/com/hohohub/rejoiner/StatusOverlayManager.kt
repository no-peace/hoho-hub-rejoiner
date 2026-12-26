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
    enum class State(val label: String, val dotColor: Int) {
        STARTING("Starting", Color.parseColor("#F59E0B")),
        RUNNING("Running", Color.parseColor("#22C55E")),
        FLOATING("Floating", Color.parseColor("#38BDF8")),
        RECOVERING("Working", Color.parseColor("#F59E0B")),
        WAITING("Waiting", Color.parseColor("#94A3B8")),
        ISSUE("Check app", Color.parseColor("#EF4444")),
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
    private var expandedDotDrawable: GradientDrawable? = null
    private var minimizedDotDrawable: GradientDrawable? = null
    private var statusTitleView: TextView? = null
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
                    val minVisibleW = if (isMinimized) dp(64) else dp(236)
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
            val visibleW = view.width.takeIf { it > 0 } ?: if (isMinimized) dp(64) else dp(236)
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
        expandedDotDrawable = null
        minimizedDotDrawable = null
        statusTitleView = null
        logBodyView = null
        isShowing = false
    }

    private fun refreshViews() {
        expandedDotDrawable?.setColor(currentState.dotColor)
        minimizedDotDrawable?.setColor(currentState.dotColor)
        statusTitleView?.text = "Hoho · ${currentState.label}"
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

        // --- Expanded compact dark translucent card ---
        val card = LinearLayout(service).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#E0111622"))
                cornerRadius = dp(10).toFloat()
                setStroke(dp(1), Color.parseColor("#66475569"))
            }
            setPadding(dp(8), dp(6), dp(8), dp(7))
            layoutParams = FrameLayout.LayoutParams(dp(236), FrameLayout.LayoutParams.WRAP_CONTENT)
        }

        val header = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            )
        }

        val headerLogo = ImageView(service).apply {
            setImageResource(R.drawable.hoho_logo)
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Hoho Hub"
            layoutParams = LinearLayout.LayoutParams(dp(18), dp(18)).apply {
                marginEnd = dp(5)
            }
        }

        val expDotDrawable = makeCircle(currentState.dotColor)
        val dot = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(dp(8), dp(8)).apply {
                marginEnd = dp(6)
            }
            background = expDotDrawable
        }

        val title = TextView(service).apply {
            text = "Hoho · ${currentState.label}"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setTypeface(Typeface.DEFAULT_BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val btnMin = makeHeaderButton("—", Color.parseColor("#33FFFFFF")) {
            isMinimized = true
            ConfigStore.saveOverlayMinimized(service, true)
            refreshViews()
        }

        val btnStop = makeHeaderButton("■", Color.parseColor("#CCDC2626")) {
            onStopRequested()
        }.apply {
            (layoutParams as LinearLayout.LayoutParams).marginStart = dp(5)
        }

        header.addView(headerLogo)
        header.addView(dot)
        header.addView(title)
        header.addView(btnMin)
        header.addView(btnStop)

        attachDragTouchListener(header, params, onTap = null)

        val logView = TextView(service).apply {
            setTextColor(Color.parseColor("#CBD5E1"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f)
            typeface = Typeface.MONOSPACE
            maxLines = MAX_LINES + 1
            setLineSpacing(dp(1).toFloat(), 1f)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                topMargin = dp(4)
            }
        }

        card.addView(header)
        card.addView(logView)

        // --- Minimized compact draggable pill ---
        val pill = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#E6111622"))
                cornerRadius = dp(16).toFloat()
                setStroke(dp(1), Color.parseColor("#8838BDF8"))
            }
            setPadding(dp(9), dp(6), dp(9), dp(6))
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
                marginEnd = dp(5)
            }
        }

        val minDotDrawable = makeCircle(currentState.dotColor)
        val minDot = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(dp(8), dp(8))
            background = minDotDrawable
        }

        pill.addView(minLogo)
        pill.addView(minDot)

        attachDragTouchListener(pill, params) {
            isMinimized = false
            ConfigStore.saveOverlayMinimized(service, false)
            refreshViews()
        }

        container.addView(card)
        container.addView(pill)

        expandedCard = card
        minimizedPill = pill
        expandedDotDrawable = expDotDrawable
        minimizedDotDrawable = minDotDrawable
        statusTitleView = title
        logBodyView = logView

        return container
    }

    private fun makeHeaderButton(
        symbol: String,
        bgColor: Int,
        onClick: () -> Unit,
    ): TextView {
        return TextView(service).apply {
            text = symbol
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setTypeface(Typeface.DEFAULT_BOLD)
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                setColor(bgColor)
                cornerRadius = dp(6).toFloat()
            }
            layoutParams = LinearLayout.LayoutParams(dp(24), dp(22))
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
                        val visibleW = view?.width?.takeIf { it > 0 } ?: if (isMinimized) dp(64) else dp(236)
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
