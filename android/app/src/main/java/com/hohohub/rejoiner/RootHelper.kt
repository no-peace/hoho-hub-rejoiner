package com.hohohub.rejoiner

import android.content.Context
import android.os.Build
import com.topjohnwu.superuser.Shell
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Root access is optional. All shell creation and execution happens off the UI thread.
 * libsu caches the shell and handles root-manager permission prompts safely.
 */
object RootHelper {
    private val configured = AtomicBoolean(false)
    private val packagePattern = Regex("^[A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z][A-Za-z0-9_]*)+$")
    private val safeFileNamePattern = Regex("^[A-Za-z0-9._-]+$")
    private val commonSuPaths = arrayOf(
        "/system/bin/su",
        "/system/xbin/su",
        "/sbin/su",
        "/su/bin/su",
        "/vendor/bin/su",
        "/data/local/su",
        "/data/local/bin/su",
        "/data/local/xbin/su",
    )

    private fun configureShell() {
        if (configured.compareAndSet(false, true)) {
            try {
                Shell.setDefaultBuilder(Shell.Builder.create().setTimeout(20))
            } catch (_: IllegalStateException) {
                // Main shell was already initialized elsewhere; keep existing builder.
            }
        }
    }

    private fun obtainShellBlocking(): Shell? {
        configureShell()
        return try {
            Shell.getShell()
        } catch (_: Exception) {
            null
        }
    }

    /**
     * Lightweight, pure-Kotlin device-level root indicator check (zero native JNI
     * libraries and zero root-manager package queries). A positive result suggests
     * common root traces; a negative result does not prove the device is unrooted.
     */
    suspend fun checkDeviceRootIndicators(@Suppress("UNUSED_PARAMETER") context: Context): Boolean =
        withContext(Dispatchers.IO) {
            try {
                if (commonSuPaths.any { File(it).exists() }) return@withContext true
                val pathDirs = System.getenv("PATH")?.split(':').orEmpty()
                if (pathDirs.any { dir -> dir.isNotBlank() && File(dir, "su").exists() }) {
                    return@withContext true
                }
                Build.TAGS?.contains("test-keys") == true
            } catch (_: Exception) {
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
                obtainShellBlocking()?.isRoot == true
            } catch (_: Exception) {
                false
            }
        }

    suspend fun forceStop(packageName: String): Boolean = withContext(Dispatchers.IO) {
        if (!packagePattern.matches(packageName)) return@withContext false
        try {
            val shell = Shell.getCachedShell() ?: obtainShellBlocking() ?: return@withContext false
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

    /**
     * Optional silent install for rooted devices only. Strictly validates that
     * the staged file sits inside the app's private cache directory.
     */
    suspend fun installUpdateSilently(context: Context, stagedFile: java.io.File): Boolean =
        withContext(Dispatchers.IO) {
            try {
                if (!stagedFile.isFile || stagedFile.length() <= 0L) return@withContext false
                val cacheRoot = context.cacheDir.canonicalFile.toPath()
                val canonical = stagedFile.canonicalFile
                if (!canonical.toPath().startsWith(cacheRoot)) return@withContext false
                val safeName = canonical.name
                if (!safeFileNamePattern.matches(safeName)) return@withContext false

                val shell = Shell.getCachedShell() ?: obtainShellBlocking() ?: return@withContext false
                if (!shell.isRoot) return@withContext false

                val size = canonical.length()
                val srcQuoted = "'" + canonical.absolutePath.replace("'", "'\\''") + "'"
                // Stream directly into pm install via stdin and remove the staged cache APK
                // inside the same root command so self-upgrade never leaves a 45+ MB orphan APK
                // behind when Android restarts our process mid-install.
                val command = Shell.cmd(
                    "pm install -r -S $size < $srcQuoted; rc=\$?; rm -f $srcQuoted; exit \$rc"
                ).enqueue()
                try {
                    command.get(60, TimeUnit.SECONDS).isSuccess
                } finally {
                    if (!command.isDone) command.cancel(true)
                }
            } catch (_: Exception) {
                false
            }
        }

    /**
     * Optional root screencap fallback (used when AccessibilityService.takeScreenshot
     * is unavailable on Android < 11 or multi-display emulators). Writes strictly
     * inside the app's private cache directory.
     */
    suspend fun captureScreenToCache(
        context: Context,
        destFile: java.io.File,
        displayId: Int = android.view.Display.DEFAULT_DISPLAY,
    ): Boolean =
        withContext(Dispatchers.IO) {
            try {
                val cacheRoot = context.cacheDir.canonicalFile.toPath()
                val canonical = destFile.canonicalFile
                if (!canonical.toPath().startsWith(cacheRoot)) return@withContext false
                if (!safeFileNamePattern.matches(canonical.name)) return@withContext false

                val shell = Shell.getCachedShell() ?: obtainShellBlocking() ?: return@withContext false
                if (!shell.isRoot) return@withContext false

                val destQuoted = "'" + canonical.absolutePath.replace("'", "'\\''") + "'"
                val captureCmd = if (displayId > 0) {
                    "screencap -d $displayId -p $destQuoted && chmod 644 $destQuoted"
                } else {
                    "screencap -p $destQuoted && chmod 644 $destQuoted"
                }
                val command = Shell.cmd(captureCmd).enqueue()
                val ok = try {
                    command.get(8, TimeUnit.SECONDS).isSuccess
                } finally {
                    if (!command.isDone) command.cancel(true)
                }
                ok && canonical.isFile && canonical.length() > 0L
            } catch (_: Exception) {
                false
            }
        }
}
