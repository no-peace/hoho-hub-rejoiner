package com.hohohub.rejoiner

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.graphics.BitmapFactory
import android.os.Build
import android.util.Log
import android.widget.Toast
import androidx.core.app.NotificationCompat

/**
 * Receives commit results from Android's PackageInstaller session so updates
 * downloaded in-app can finish installing without opening a browser or file manager.
 */
class UpdateInstallReceiver : BroadcastReceiver() {

    companion object {
        private const val TAG = "HohoUpdater"
        private const val UPDATE_CHANNEL_ID = "rejoiner_updates"
        private const val UPDATE_NOTIF_ID = 4202
        const val ACTION_INSTALL_RESULT = "com.hohohub.rejoiner.ACTION_UPDATE_INSTALL_RESULT"
    }

    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(
            PackageInstaller.EXTRA_STATUS,
            PackageInstaller.STATUS_FAILURE
        )
        val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)

        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirmIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirmIntent != null) {
                    confirmIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    try {
                        context.startActivity(confirmIntent)
                    } catch (e: Exception) {
                        Log.w(TAG, "Direct update confirmation blocked (BAL); posting notification", e)
                        postConfirmNotification(context, confirmIntent)
                        Toast.makeText(
                            context,
                            "Tap the Hoho Rejoiner notification to confirm the update install.",
                            Toast.LENGTH_LONG
                        ).show()
                    }
                }
            }

            PackageInstaller.STATUS_SUCCESS -> {
                ConfigStore.clearPendingUpdate(context)
                GitHubUpdater.cleanupStaleUpdateApks(context)
                Log.i(TAG, "In-app update installed successfully")
                Toast.makeText(
                    context,
                    "Hoho Rejoiner updated successfully.",
                    Toast.LENGTH_LONG
                ).show()
            }

            PackageInstaller.STATUS_FAILURE_ABORTED -> {
                GitHubUpdater.cleanupStaleUpdateApks(context)
                Log.i(TAG, "Update installation cancelled by user")
                Toast.makeText(
                    context,
                    "Update installation was cancelled.",
                    Toast.LENGTH_SHORT
                ).show()
            }

            else -> {
                GitHubUpdater.cleanupStaleUpdateApks(context)
                Log.w(TAG, "Update installation failed (status=$status): $message")
                val detail = message?.takeIf { it.isNotBlank() } ?: "status $status"
                Toast.makeText(
                    context,
                    "Update install failed: $detail",
                    Toast.LENGTH_LONG
                ).show()
            }
        }
    }

    private fun postConfirmNotification(context: Context, confirmIntent: Intent) {
        try {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val ch = NotificationChannel(
                    UPDATE_CHANNEL_ID,
                    "App updates",
                    NotificationManager.IMPORTANCE_HIGH
                )
                nm.createNotificationChannel(ch)
            }
            val pi = PendingIntent.getActivity(
                context,
                UPDATE_NOTIF_ID,
                confirmIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val largeIcon = try {
                BitmapFactory.decodeResource(context.resources, R.drawable.hoho_logo)
            } catch (_: Exception) {
                null
            }
            val notif = NotificationCompat.Builder(context, UPDATE_CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_stat_hoho)
                .setLargeIcon(largeIcon)
                .setColor(0xFF0EA5E9.toInt())
                .setSubText("Hoho Hub")
                .setContentTitle("Hoho Rejoiner update ready")
                .setContentText("Tap to confirm installing the verified update.")
                .setContentIntent(pi)
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .build()
            nm.notify(UPDATE_NOTIF_ID, notif)
        } catch (e: Exception) {
            Log.w(TAG, "Could not post update confirmation notification", e)
        }
    }
}
