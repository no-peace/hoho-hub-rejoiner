package com.hohohub.rejoiner

import android.content.Context
import com.scottyab.rootbeer.RootBeer
import com.topjohnwu.superuser.Shell
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume

/**
 * Root access is optional. All shell creation and execution happens off the UI thread.
 * libsu caches the shell and handles root-manager permission prompts safely.
 */
object RootHelper {
    private val configured = AtomicBoolean(false)
    private val packagePattern = Regex("^[A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z][A-Za-z0-9_]*)+$")

    private fun configureShell() {
        if (configured.compareAndSet(false, true)) {
            Shell.setDefaultBuilder(Shell.Builder.create().setTimeout(20))
        }
    }

    private suspend fun obtainShell(): Shell =
        suspendCancellableCoroutine { continuation ->
            configureShell()
            Shell.getShell(null, Shell.GetShellCallback { shell ->
                if (continuation.isActive) continuation.resume(shell)
            })
        }

    /**
     * Heuristic device-level root indicator check. A positive result suggests
     * common root traces; a negative result does not prove the device is unrooted.
     */
    suspend fun checkDeviceRootIndicators(context: Context): Boolean =
        withContext(Dispatchers.IO) {
            try {
                RootBeer(context.applicationContext).apply { setLogging(false) }.isRooted()
            } catch (_: Exception) {
                false
            } catch (_: LinkageError) {
                false
            }
        }

    /**
     * Returns true only when this app has a usable root shell.
     * A false result intentionally does not claim whether the device is unrooted
     * or the user denied the root-manager prompt.
     */
    suspend fun checkRoot(forceRefresh: Boolean = false): Boolean =
        withContext(Dispatchers.IO) {
            try {
                if (forceRefresh) {
                    Shell.getCachedShell()?.waitAndClose(2, TimeUnit.SECONDS)
                }
                obtainShell().isRoot
            } catch (_: Exception) {
                false
            }
        }

    suspend fun forceStop(packageName: String): Boolean = withContext(Dispatchers.IO) {
        if (!packagePattern.matches(packageName)) return@withContext false
        try {
            val shell = Shell.getCachedShell() ?: obtainShell()
            if (!shell.isRoot) return@withContext false
            val command = Shell.cmd("am force-stop $packageName").enqueue()
            try {
                command.get(6, TimeUnit.SECONDS).isSuccess
            } finally {
                if (!command.isDone) command.cancel(true)
            }
        } catch (_: Exception) {
            false
        }
    }
}
