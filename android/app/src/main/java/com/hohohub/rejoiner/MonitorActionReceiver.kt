package com.hohohub.rejoiner

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Handles explicit notification actions (such as tapping "Stop monitoring"
 * directly from the active foreground notification).
 */
class MonitorActionReceiver : BroadcastReceiver() {

    companion object {
        const val ACTION_STOP_MONITORING = "com.hohohub.rejoiner.ACTION_STOP_MONITORING"
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == ACTION_STOP_MONITORING) {
            RejoinAccessibilityService.stopMonitoringFromExternal(context)
        }
    }
}
