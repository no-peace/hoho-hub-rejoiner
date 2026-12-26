package com.hohohub.rejoiner

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.SystemClock
import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.security.MessageDigest
import java.util.Locale

/**
 * Two-layer GitHub auto-updater:
 *  1. Zero-APK live rules sync (updates/rules.json): silently updates disconnect
 *     text patterns and reconnect button labels with no package install or restart.
 *  2. Full in-app GitHub release update (updates/stable.json + GitHub Releases):
 *     downloads into private cache with real-time progress callbacks, verifies
 *     SHA-256 against SHA256SUMS.txt, and installs via PackageInstaller.Session
 *     (or silent root install when root mode is enabled).
 */
object GitHubUpdater {
    private const val TAG = "HohoUpdater"
    private const val REPO_OWNER = "no-peace"
    private const val REPO_NAME = "hoho-hub-rejoiner"
    private const val HOST_RAW = "raw.githubusercontent.com"
    private const val HOST_API = "api.github.com"
    private const val HOST_GITHUB = "github.com"

    private const val AUTO_CHECK_INTERVAL_MS = 24L * 60L * 60L * 1000L
    private const val MAX_JSON_BYTES = 256 * 1024
    private const val MAX_PACKAGE_BYTES = 64L * 1024L * 1024L
    private const val PROGRESS_EMIT_INTERVAL_MS = 120L
    private val whitespacePattern = Regex("\\s+")
    private val sha256HexPattern = Regex("^[0-9a-f]{64}$")
    private val semverPattern = Regex("^([0-9]+)\\.([0-9]+)\\.([0-9]+)$")

    data class UpdateProgress(
        val message: String,
        val indeterminate: Boolean = true,
        val percent: Int? = null,
        val isActiveTransfer: Boolean = false,
    )

    private fun manifestUrl(bustCache: Boolean): String {
        val query = if (bustCache) "t=${System.currentTimeMillis()}" else null
        return URI("https", HOST_RAW, "/$REPO_OWNER/$REPO_NAME/main/updates/stable.json", query, null)
            .toASCIIString()
    }

    private fun rulesUrl(bustCache: Boolean): String {
        val query = if (bustCache) "t=${System.currentTimeMillis()}" else null
        return URI("https", HOST_RAW, "/$REPO_OWNER/$REPO_NAME/main/updates/rules.json", query, null)
            .toASCIIString()
    }

    private fun releaseApiUrl(tag: String): String =
        URI("https", HOST_API, "/repos/$REPO_OWNER/$REPO_NAME/releases/tags/$tag", null).toASCIIString()

    private fun downloadUrlPrefix(tag: String): String =
        URI("https", HOST_GITHUB, "/$REPO_OWNER/$REPO_NAME/releases/download/$tag/", null).toASCIIString()

    sealed class UpdateOutcome {
        data class UpToDate(val currentVersion: String, val rulesUpdatedTo: Int?) : UpdateOutcome()
        data class Disabled(val currentVersion: String, val rulesUpdatedTo: Int?) : UpdateOutcome()
        data class InstalledSilently(val newVersion: String, val rulesUpdatedTo: Int?) : UpdateOutcome()
        data class InstallPrompted(val newVersion: String, val rulesUpdatedTo: Int?) : UpdateOutcome()
        data class NeedsInstallPermission(
            val newVersion: String,
            val stagedFile: File,
            val rulesUpdatedTo: Int?,
        ) : UpdateOutcome()
        data class Failed(val reason: String, val rulesUpdatedTo: Int?) : UpdateOutcome()
    }

    fun currentAppVersion(context: Context): String {
        return try {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(
                    context.packageName,
                    android.content.pm.PackageManager.PackageInfoFlags.of(0)
                )
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(context.packageName, 0)
            }
            info.versionName?.trim().takeIf { !it.isNullOrEmpty() } ?: "0.0.0"
        } catch (_: Exception) {
            "0.0.0"
        }
    }

    fun isDueForAutoCheck(context: Context): Boolean {
        val last = ConfigStore.lastUpdateCheckMs(context)
        return System.currentTimeMillis() - last >= AUTO_CHECK_INTERVAL_MS
    }

    suspend fun checkAndApply(
        context: Context,
        force: Boolean,
        allowRootSilentInstall: Boolean,
        onProgress: (UpdateProgress) -> Unit = {},
    ): UpdateOutcome = withContext(Dispatchers.IO) {
        val appCtx = context.applicationContext
        val currentVersion = currentAppVersion(appCtx)

        if (!force && !isDueForAutoCheck(appCtx)) {
            return@withContext UpdateOutcome.UpToDate(currentVersion, null)
        }

        // Layer 1: Zero-APK live rules update (never requires APK install or restart).
        val rulesUpdatedTo = syncLiveRules(appCtx, bustCache = force)

        // Layer 2: Check stable.json for full app release.
        onProgress(UpdateProgress("Checking GitHub releases…", indeterminate = true))
        val manifestText = httpGetText(manifestUrl(bustCache = force), currentVersion)
            ?: return@withContext UpdateOutcome.Failed(
                "Could not reach GitHub update manifest. Check internet connection.",
                rulesUpdatedTo
            )

        val manifest = try {
            JSONObject(manifestText)
        } catch (_: Exception) {
            return@withContext UpdateOutcome.Failed(
                "GitHub update manifest is unreadable.",
                rulesUpdatedTo
            )
        }

        if (manifest.optInt("schema_version", -1) != 1 ||
            manifest.optString("channel", "") != "stable"
        ) {
            return@withContext UpdateOutcome.Failed(
                "Unsupported update manifest format.",
                rulesUpdatedTo
            )
        }

        if (!manifest.optBoolean("enabled", false)) {
            cleanupStaleUpdateApks(appCtx)
            return@withContext UpdateOutcome.Disabled(currentVersion, rulesUpdatedTo)
        }

        val tag = manifest.optString("tag", "").trim()
        val targetVersion = manifest.optString("apk_version", "")
            .trim()
            .ifEmpty { manifest.optString("version", "").trim() }

        val cmp = compareSemver(targetVersion, currentVersion)
        if (cmp == null || tag.isEmpty()) {
            return@withContext UpdateOutcome.Failed(
                "Invalid release version in GitHub manifest.",
                rulesUpdatedTo
            )
        }
        if (cmp <= 0) {
            ConfigStore.recordUpdateCheckMs(appCtx)
            cleanupStaleUpdateApks(appCtx)
            return@withContext UpdateOutcome.UpToDate(currentVersion, rulesUpdatedTo)
        }

        onProgress(
            UpdateProgress(
                message = "Update v$targetVersion found. Fetching release metadata…",
                indeterminate = true,
                isActiveTransfer = true,
            )
        )
        val releaseText = httpGetText(
            releaseApiUrl(tag),
            currentVersion,
            accept = "application/vnd.github+json"
        ) ?: return@withContext UpdateOutcome.Failed(
            "Could not load GitHub release $tag.",
            rulesUpdatedTo
        )

        val release = try {
            JSONObject(releaseText)
        } catch (_: Exception) {
            return@withContext UpdateOutcome.Failed(
                "GitHub returned invalid release metadata.",
                rulesUpdatedTo
            )
        }

        if (release.optString("tag_name") != tag ||
            release.optBoolean("draft", true) ||
            release.optBoolean("prerelease", true)
        ) {
            return@withContext UpdateOutcome.Failed(
                "Release $tag is not a published stable release.",
                rulesUpdatedTo
            )
        }

        val assets = release.optJSONArray("assets") ?: JSONArray()
        val preferredName = "rejoiner-android-apk-v$targetVersion.apk"
        val fallbackName = "rejoiner-android-apk.apk"
        val expectedPrefix = downloadUrlPrefix(tag)

        var packageAssetName: String? = null
        var packageUrl: String? = null
        var packageExpectedBytes = -1L
        var sumsUrl: String? = null
        var apkSumsUrl: String? = null

        for (i in 0 until assets.length()) {
            val item = assets.optJSONObject(i) ?: continue
            val name = item.optString("name", "")
            val url = item.optString("browser_download_url", "")
            val size = item.optLong("size", -1L)
            if (!url.startsWith(expectedPrefix)) continue
            when (name) {
                preferredName -> {
                    packageAssetName = name
                    packageUrl = url
                    packageExpectedBytes = size
                }
                fallbackName -> if (packageUrl == null) {
                    packageAssetName = name
                    packageUrl = url
                    packageExpectedBytes = size
                }
                "SHA256SUMS.txt" -> sumsUrl = url
                "SHA256SUMS-apk.txt" -> apkSumsUrl = url
            }
        }

        if (packageAssetName == null || packageUrl == null) {
            return@withContext UpdateOutcome.Failed(
                "Release $tag does not contain $preferredName.",
                rulesUpdatedTo
            )
        }

        val checksumUrl = apkSumsUrl ?: sumsUrl
            ?: return@withContext UpdateOutcome.Failed(
                "Release $tag is missing SHA256SUMS.txt.",
                rulesUpdatedTo
            )

        val sumsText = httpGetText(checksumUrl, currentVersion)
            ?: return@withContext UpdateOutcome.Failed(
                "Could not download SHA-256 checksums for $tag.",
                rulesUpdatedTo
            )
        val expectedSha = findChecksumForAsset(sumsText, packageAssetName)
            ?: return@withContext UpdateOutcome.Failed(
                "No SHA-256 entry found for $packageAssetName.",
                rulesUpdatedTo
            )

        val updatesDir = File(appCtx.cacheDir, "updates").apply { mkdirs() }
        updatesDir.listFiles()?.forEach { old -> old.delete() }
        val stagedFile = File(updatesDir, "rejoiner-update-$targetVersion.apk")

        onProgress(
            UpdateProgress(
                message = formatDownloadProgress(targetVersion, 0L, packageExpectedBytes),
                indeterminate = packageExpectedBytes <= 0L,
                percent = if (packageExpectedBytes > 0L) 0 else null,
                isActiveTransfer = true,
            )
        )
        val downloaded = try {
            httpDownloadToFile(
                urlStr = packageUrl,
                dest = stagedFile,
                appVersion = currentVersion,
                knownTotalBytes = packageExpectedBytes,
                onBytesProgress = { written, total ->
                    val pct = if (total > 0L) {
                        ((written * 100L) / total).toInt().coerceIn(0, 100)
                    } else {
                        null
                    }
                    onProgress(
                        UpdateProgress(
                            message = formatDownloadProgress(targetVersion, written, total),
                            indeterminate = pct == null,
                            percent = pct,
                            isActiveTransfer = true,
                        )
                    )
                }
            )
        } catch (e: kotlinx.coroutines.CancellationException) {
            stagedFile.delete()
            throw e
        }
        if (!downloaded) {
            stagedFile.delete()
            return@withContext UpdateOutcome.Failed(
                "Download failed for v$targetVersion.",
                rulesUpdatedTo
            )
        }

        onProgress(
            UpdateProgress(
                message = "Verifying SHA-256 integrity…",
                indeterminate = true,
                isActiveTransfer = true,
            )
        )
        val actualSha = sha256File(stagedFile)
        if (!actualSha.equals(expectedSha, ignoreCase = true)) {
            stagedFile.delete()
            return@withContext UpdateOutcome.Failed(
                "Update v$targetVersion failed SHA-256 verification and was discarded.",
                rulesUpdatedTo
            )
        }
        ConfigStore.recordUpdateCheckMs(appCtx)

        if (allowRootSilentInstall && RootHelper.checkRoot(forceRefresh = false)) {
            onProgress(
                UpdateProgress(
                    message = "Installing v$targetVersion silently (root)…",
                    indeterminate = true,
                    isActiveTransfer = true,
                )
            )
            if (RootHelper.installUpdateSilently(appCtx, stagedFile)) {
                stagedFile.delete()
                return@withContext UpdateOutcome.InstalledSilently(targetVersion, rulesUpdatedTo)
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !appCtx.packageManager.canRequestPackageInstalls()
        ) {
            return@withContext UpdateOutcome.NeedsInstallPermission(
                targetVersion,
                stagedFile,
                rulesUpdatedTo
            )
        }

        onProgress(
            UpdateProgress(
                message = "Preparing system update installer…",
                indeterminate = true,
                isActiveTransfer = true,
            )
        )
        val committed = try {
            commitPackageInstallerSession(appCtx, stagedFile)
        } finally {
            stagedFile.delete()
        }
        if (!committed) {
            return@withContext UpdateOutcome.Failed(
                "Android PackageInstaller could not start the update session.",
                rulesUpdatedTo
            )
        }
        UpdateOutcome.InstallPrompted(targetVersion, rulesUpdatedTo)
    }

    suspend fun installVerifiedStagedFile(context: Context, stagedFile: File): Boolean =
        withContext(Dispatchers.IO) {
            val appCtx = context.applicationContext
            if (!stagedFile.isFile || stagedFile.length() <= 0L) return@withContext false
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                !appCtx.packageManager.canRequestPackageInstalls()
            ) {
                return@withContext false
            }
            try {
                commitPackageInstallerSession(appCtx, stagedFile)
            } finally {
                stagedFile.delete()
            }
        }

    /**
     * Deletes any leftover downloaded update APKs from private cache so updates
     * never accumulate on the user's device storage. Preserves only a single
     * pending APK that is strictly newer than the installed version while the
     * user is still granting "Install unknown apps" permission.
     */
    fun cleanupStaleUpdateApks(context: Context) {
        try {
            val appCtx = context.applicationContext
            val currentVersion = currentAppVersion(appCtx)
            val savedPending = ConfigStore.loadPendingUpdate(appCtx)
            var keepCanonicalPath: String? = null

            if (savedPending != null) {
                val (pendingPath, pendingVer) = savedPending
                val pendingFile = File(pendingPath)
                val isNewer = (compareSemver(pendingVer, currentVersion) ?: -1) > 0
                if (isNewer && pendingFile.isFile && pendingFile.length() > 0L) {
                    keepCanonicalPath = try {
                        pendingFile.canonicalPath
                    } catch (_: Exception) {
                        pendingFile.absolutePath
                    }
                } else {
                    ConfigStore.clearPendingUpdate(appCtx)
                }
            }

            val updatesDir = File(appCtx.cacheDir, "updates")
            if (!updatesDir.isDirectory) return
            updatesDir.listFiles()?.forEach { file ->
                val path = try {
                    file.canonicalPath
                } catch (_: Exception) {
                    file.absolutePath
                }
                if (keepCanonicalPath == null || path != keepCanonicalPath) {
                    if (file.delete()) {
                        Log.i(TAG, "Cleaned up cached update APK: ${file.name}")
                    }
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Cache update cleanup skipped", e)
        }
    }

    private fun formatDownloadProgress(version: String, downloaded: Long, total: Long): String {
        val dlMb = formatMegabytes(downloaded)
        return if (total > 0L) {
            val totMb = formatMegabytes(total)
            val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
            "Downloading v$version… $dlMb / $totMb MB ($pct%)"
        } else {
            "Downloading v$version… $dlMb MB"
        }
    }

    private fun formatMegabytes(bytes: Long): String =
        String.format(Locale.US, "%.1f", bytes.coerceAtLeast(0L) / (1024.0 * 1024.0))

    private suspend fun syncLiveRules(context: Context, bustCache: Boolean): Int? {
        return try {
            val version = currentAppVersion(context)
            val body = httpGetText(rulesUrl(bustCache), version) ?: return null
            val json = JSONObject(body)
            if (json.optInt("schema_version", -1) != 1) return null
            val remoteVersion = json.optInt("rules_version", 0)
            if (remoteVersion < 1) return null
            val local = ConfigStore.loadRules(context)
            if (remoteVersion <= local.rulesVersion) return null

            val badList = readCleanStringList(json.optJSONArray("bad_text"), maxItems = 100)
                .filter { it != "disconnected" }
            if (badList.isEmpty()) return null

            ConfigStore.saveRules(context, DetectionRules(remoteVersion, badList))
            EventLogStore.updateDynamicUnsafeTokens(badList)
            Log.i(TAG, "Updated live detection rules to v$remoteVersion (no APK install needed)")
            remoteVersion
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.d(TAG, "Live rules sync skipped", e)
            null
        }
    }

    private fun readCleanStringList(array: JSONArray?, maxItems: Int): List<String> {
        if (array == null) return emptyList()
        val result = ArrayList<String>()
        val limit = minOf(array.length(), maxItems)
        for (i in 0 until limit) {
            val item = array.optString(i, "").trim().lowercase()
            if (item.isNotEmpty() && item.length <= 120 && !item.contains('\n')) {
                result.add(item)
            }
        }
        return result.distinct()
    }

    private fun commitPackageInstallerSession(context: Context, stagedFile: File): Boolean {
        var session: PackageInstaller.Session? = null
        return try {
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL
            ).apply {
                setAppPackageName(context.packageName)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
            }
            val sessionId = installer.createSession(params)
            session = installer.openSession(sessionId)
            session.openWrite("base.apk", 0, stagedFile.length()).use { out ->
                BufferedInputStream(FileInputStream(stagedFile)).use { input ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val read = input.read(buffer)
                        if (read <= 0) break
                        out.write(buffer, 0, read)
                    }
                }
                session.fsync(out)
            }

            // Explicit intent required for FLAG_MUTABLE PendingIntent on Android 14/15.
            val callbackIntent = Intent(context, UpdateInstallReceiver::class.java).apply {
                action = UpdateInstallReceiver.ACTION_INSTALL_RESULT
                setPackage(context.packageName)
            }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
            val pendingIntent = PendingIntent.getBroadcast(
                context,
                sessionId,
                callbackIntent,
                flags
            )
            session.commit(pendingIntent.intentSender)
            true
        } catch (e: Exception) {
            Log.e(TAG, "PackageInstaller commit failed", e)
            try { session?.abandon() } catch (_: Exception) { }
            false
        } finally {
            try { session?.close() } catch (_: Exception) { }
        }
    }

    private fun findChecksumForAsset(sumsText: String, assetName: String): String? {
        for (rawLine in sumsText.lineSequence()) {
            val parts = rawLine.trim().split(whitespacePattern, limit = 2)
            if (parts.size < 2) continue
            val hash = parts[0].lowercase()
            val name = parts[1].trimStart('*').trim()
            if (name == assetName && sha256HexPattern.matches(hash)) {
                return hash
            }
        }
        return null
    }

    private fun compareSemver(a: String, b: String): Int? {
        val pa = parseSemver(a) ?: return null
        val pb = parseSemver(b) ?: return null
        for (i in 0 until 3) {
            if (pa[i] != pb[i]) return pa[i].compareTo(pb[i])
        }
        return 0
    }

    private fun parseSemver(raw: String): IntArray? {
        val clean = raw.trim().removePrefix("v")
        val match = semverPattern.matchEntire(clean) ?: return null
        return intArrayOf(
            match.groupValues[1].toIntOrNull() ?: return null,
            match.groupValues[2].toIntOrNull() ?: return null,
            match.groupValues[3].toIntOrNull() ?: return null,
        )
    }

    private suspend fun httpGetText(
        urlStr: String,
        appVersion: String,
        accept: String? = null,
    ): String? {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL(urlStr)
            if (url.protocol != "https") return null
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                useCaches = false
                instanceFollowRedirects = true
                connectTimeout = 10_000
                readTimeout = 12_000
                setRequestProperty("User-Agent", "Hoho-Rejoiner-Android/$appVersion")
                setRequestProperty("Cache-Control", "no-cache, no-store, max-age=0")
                setRequestProperty("Pragma", "no-cache")
                if (accept != null) setRequestProperty("Accept", accept)
            }
            if (conn.responseCode !in 200..299) return null
            if (!conn.url.protocol.equals("https", ignoreCase = true)) return null
            conn.inputStream.use { input ->
                val bytes = ByteArray(MAX_JSON_BYTES + 1)
                var total = 0
                while (total < bytes.size) {
                    currentCoroutineContext().ensureActive()
                    val n = input.read(bytes, total, bytes.size - total)
                    if (n <= 0) break
                    total += n
                }
                if (total > MAX_JSON_BYTES) return null
                String(bytes, 0, total, Charsets.UTF_8)
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.d(TAG, "HTTP GET failed for $urlStr", e)
            null
        } finally {
            conn?.disconnect()
        }
    }

    private suspend fun httpDownloadToFile(
        urlStr: String,
        dest: File,
        appVersion: String,
        knownTotalBytes: Long,
        onBytesProgress: (Long, Long) -> Unit,
    ): Boolean {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL(urlStr)
            if (url.protocol != "https") return false
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                useCaches = false
                instanceFollowRedirects = true
                connectTimeout = 15_000
                readTimeout = 30_000
                setRequestProperty("User-Agent", "Hoho-Rejoiner-Android/$appVersion")
                setRequestProperty("Cache-Control", "no-cache")
            }
            if (conn.responseCode !in 200..299) return false
            if (!conn.url.protocol.equals("https", ignoreCase = true)) return false
            val headerLength = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                conn.contentLengthLong
            } else {
                conn.contentLength.toLong()
            }
            val totalBytes = when {
                headerLength > 0L -> headerLength
                knownTotalBytes > 0L -> knownTotalBytes
                else -> -1L
            }

            var written = 0L
            var lastEmitMs = 0L
            var lastPct = -1
            conn.inputStream.use { input ->
                FileOutputStream(dest).use { out ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val read = input.read(buffer)
                        if (read <= 0) break
                        written += read
                        if (written > MAX_PACKAGE_BYTES) return false
                        out.write(buffer, 0, read)

                        val nowMs = SystemClock.elapsedRealtime()
                        val pct = if (totalBytes > 0L) {
                            ((written * 100L) / totalBytes).toInt().coerceIn(0, 100)
                        } else {
                            -1
                        }
                        if (nowMs - lastEmitMs >= PROGRESS_EMIT_INTERVAL_MS ||
                            (pct >= 0 && pct != lastPct && (pct == 100 || pct - lastPct >= 2))
                        ) {
                            lastEmitMs = nowMs
                            lastPct = pct
                            onBytesProgress(written, totalBytes)
                        }
                    }
                    out.fd.sync()
                }
            }
            if (written > 0L) {
                onBytesProgress(written, if (totalBytes > 0L) totalBytes else written)
            }
            written > 0L
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.w(TAG, "Download failed for $urlStr", e)
            false
        } finally {
            conn?.disconnect()
        }
    }

    private fun sha256File(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        BufferedInputStream(FileInputStream(file)).use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read <= 0) break
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }
}
