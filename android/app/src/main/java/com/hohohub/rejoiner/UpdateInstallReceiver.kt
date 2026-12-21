package com.hohohub.rejoiner

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import android.widget.Toast

/**
 * Receives commit results from Android's PackageInstaller session so updates
 * downloaded in-app can finish installing without opening a browser or file manager.
 */
class UpdateInstallReceiver : BroadcastReceiver() {

    companion object {
        private const val TAG = "HohoUpdater"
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
                        Log.w(TAG, "Could not open system update confirmation", e)
                        Toast.makeText(
                            context,
                            "Open Hoho Rejoiner to confirm the update install.",
                            Toast.LENGTH_LONG
                        ).show()
                    }
                }
            }

            PackageInstaller.STATUS_SUCCESS -> {
                Log.i(TAG, "In-app update installed successfully")
                Toast.makeText(
                    context,
                    "Hoho Rejoiner updated successfully.",
                    Toast.LENGTH_LONG
                ).show()
            }

            PackageInstaller.STATUS_FAILURE_ABORTED -> {
                Log.i(TAG, "Update installation cancelled by user")
                Toast.makeText(
                    context,
                    "Update installation was cancelled.",
                    Toast.LENGTH_SHORT
                ).show()
            }

            else -> {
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
}
