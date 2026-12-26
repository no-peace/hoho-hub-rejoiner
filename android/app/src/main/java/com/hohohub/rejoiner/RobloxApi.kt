package com.hohohub.rejoiner

import android.util.Log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.net.URLEncoder
import java.util.Locale
import java.util.UUID

/**
 * Unauthenticated Roblox public API client for:
 *  1. Verifying a numeric Place ID (apis.roblox.com universes + games.roblox.com details).
 *  2. Searching Roblox experiences by name (apis.roblox.com omni-search with offline fallback).
 *
 * Never sends cookies or user credentials, enforces HTTPS and strict timeouts/caps.
 */
object RobloxApi {
    private const val TAG = "HohoRobloxApi"
    private const val HOST_APIS = "apis.roblox.com"
    private const val HOST_GAMES = "games.roblox.com"
    private const val MAX_RESPONSE_BYTES = 512 * 1024
    private val placeIdPattern = Regex("^(?!0+$)[0-9]{1,20}$")

    data class GameSuggestion(
        val name: String,
        val placeId: String,
        val universeId: Long = 0L,
        val playing: Long? = null,
        val creator: String = "",
    )

    sealed class PlaceVerifyResult {
        data class Valid(val game: GameSuggestion) : PlaceVerifyResult()
        data object NotFound : PlaceVerifyResult()
        data class Unavailable(val reason: String) : PlaceVerifyResult()
    }

    data class SearchResult(
        val items: List<GameSuggestion>,
        val fromFallback: Boolean,
    )

    private val FALLBACK_CATALOG = listOf(
        GameSuggestion("Blox Fruits", "2753915549", 994732206L, null, "Gamer Robot Inc"),
        GameSuggestion("Grow a Garden", "126884695634066", 0L, null, "Splitting Point Studios"),
        GameSuggestion("Brookhaven RP", "4924922222", 0L, null, "Wolfpaq"),
        GameSuggestion("Adopt Me!", "920587237", 0L, null, "Uplift Games"),
        GameSuggestion("Murder Mystery 2", "142823291", 0L, null, "Nikilis"),
        GameSuggestion("Pet Simulator 99!", "8737899170", 0L, null, "BIG Games Pets"),
        GameSuggestion("Pet Simulator X", "6284583030", 0L, null, "BIG Games Pets"),
        GameSuggestion("Dress To Impress", "15101393044", 0L, null, "Dress To Impress Group"),
        GameSuggestion("Jailbreak", "606849621", 0L, null, "Badimo"),
        GameSuggestion("Tower of Hell", "1962086868", 0L, null, "YXCeptional Studios"),
        GameSuggestion("DOORS", "6516141723", 0L, null, "LSPLASH"),
        GameSuggestion("Blade Ball", "13772394625", 0L, null, "Wiggity."),
        GameSuggestion("King Legacy", "4520749081", 1451439645L, null, "Venture Lagoons"),
        GameSuggestion("Grand Piece Online", "1730877806", 648454481L, null, "Grand Quest Games"),
        GameSuggestion("Fisch", "16732694052", 0L, null, "Fisching"),
        GameSuggestion("Anime Vanguards", "16146832113", 0L, null, "Kitawari"),
    )

    suspend fun verifyPlaceId(rawPlaceId: String): PlaceVerifyResult = withContext(Dispatchers.IO) {
        val placeId = rawPlaceId.trim()
        if (placeId.isEmpty() || !placeIdPattern.matches(placeId)) {
            return@withContext PlaceVerifyResult.NotFound
        }

        val uniUrl = URI("https", HOST_APIS, "/universes/v1/places/$placeId/universe", null).toASCIIString()
        val uniResp = httpGetJson(uniUrl)
        if (uniResp.code == 400 || uniResp.code == 404) {
            return@withContext PlaceVerifyResult.NotFound
        }
        if (uniResp.code == 429) {
            return@withContext PlaceVerifyResult.Unavailable("Roblox API rate-limited; try again shortly.")
        }
        val uniBody = uniResp.body
            ?: return@withContext PlaceVerifyResult.Unavailable(
                uniResp.error ?: "Could not reach Roblox API."
            )

        val universeId = try {
            val json = JSONObject(uniBody)
            if (json.isNull("universeId")) 0L else json.optLong("universeId", 0L)
        } catch (_: Exception) {
            0L
        }
        if (universeId <= 0L) {
            return@withContext PlaceVerifyResult.NotFound
        }

        val detailUrl = URI("https", HOST_GAMES, "/v1/games", "universeIds=$universeId", null).toASCIIString()
        val detailResp = httpGetJson(detailUrl)
        val detailBody = detailResp.body
        if (detailBody != null) {
            try {
                val data = JSONObject(detailBody).optJSONArray("data")
                if (data != null && data.length() > 0) {
                    val item = data.optJSONObject(0)
                    val name = item?.optString("name", "")?.trim().orEmpty()
                    if (name.isNotEmpty()) {
                        val playing = if (item != null && !item.isNull("playing")) {
                            item.optLong("playing", -1L).takeIf { it >= 0L }
                        } else {
                            null
                        }
                        val creator = item?.optJSONObject("creator")?.optString("name", "")?.trim().orEmpty()
                        return@withContext PlaceVerifyResult.Valid(
                            GameSuggestion(
                                name = name,
                                placeId = placeId,
                                universeId = universeId,
                                playing = playing,
                                creator = creator,
                            )
                        )
                    }
                }
            } catch (e: Exception) {
                Log.d(TAG, "Could not parse game details", e)
            }
        }

        PlaceVerifyResult.Valid(
            GameSuggestion(
                name = "Experience $placeId",
                placeId = placeId,
                universeId = universeId,
            )
        )
    }

    suspend fun searchGames(query: String, limit: Int = 12): SearchResult = withContext(Dispatchers.IO) {
        val trimmed = query.trim()
        val cappedLimit = limit.coerceIn(1, 25)
        if (trimmed.isEmpty()) {
            return@withContext SearchResult(FALLBACK_CATALOG.take(cappedLimit), fromFallback = true)
        }

        try {
            val encoded = URLEncoder.encode(trimmed, "UTF-8")
            val session = UUID.randomUUID().toString()
            val url = "https://$HOST_APIS/search-api/omni-search?searchQuery=$encoded&pageType=all&sessionId=$session"
            val resp = httpGetJson(url)
            val body = resp.body
            if (body != null) {
                val parsed = parseOmniSearch(body, cappedLimit)
                if (parsed.isNotEmpty()) {
                    return@withContext SearchResult(parsed, fromFallback = false)
                }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Live Roblox search failed; using offline catalog", e)
        }

        val lower = trimmed.lowercase(Locale.US)
        val fallback = FALLBACK_CATALOG.filter {
            it.name.lowercase(Locale.US).contains(lower) ||
                it.placeId.contains(lower) ||
                it.creator.lowercase(Locale.US).contains(lower)
        }.take(cappedLimit)
        SearchResult(fallback, fromFallback = true)
    }

    fun formatPlayerCount(playing: Long?): String {
        if (playing == null || playing < 0L) return ""
        return when {
            playing >= 1_000_000L -> String.format(Locale.US, "%.1fM playing", playing / 1_000_000.0)
            playing >= 1_000L -> String.format(Locale.US, "%.1fK playing", playing / 1_000.0)
            else -> "$playing playing"
        }
    }

    private fun parseOmniSearch(body: String, limit: Int): List<GameSuggestion> {
        val results = ArrayList<GameSuggestion>()
        val seen = HashSet<String>()
        val root = JSONObject(body)
        val groups = root.optJSONArray("searchResults") ?: return emptyList()
        for (i in 0 until groups.length()) {
            val group = groups.optJSONObject(i) ?: continue
            if (!group.optString("contentGroupType", "").equals("Game", ignoreCase = true)) {
                continue
            }
            val contents = group.optJSONArray("contents") ?: continue
            for (j in 0 until contents.length()) {
                val item = contents.optJSONObject(j) ?: continue
                val rootPlace = item.optLong("rootPlaceId", 0L)
                val name = item.optString("name", "").trim()
                if (rootPlace <= 0L || name.isEmpty()) continue
                val placeStr = rootPlace.toString()
                if (!seen.add(placeStr)) continue
                val playing = if (!item.isNull("playerCount")) {
                    item.optLong("playerCount", -1L).takeIf { it >= 0L }
                } else {
                    null
                }
                results.add(
                    GameSuggestion(
                        name = name,
                        placeId = placeStr,
                        universeId = item.optLong("universeId", 0L),
                        playing = playing,
                        creator = item.optString("creatorName", "").trim(),
                    )
                )
                if (results.size >= limit) return results
            }
        }
        return results
    }

    private data class HttpTextResult(
        val code: Int,
        val body: String?,
        val error: String? = null,
    )

    private suspend fun httpGetJson(urlStr: String): HttpTextResult {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL(urlStr)
            if (!url.protocol.equals("https", ignoreCase = true)) {
                return HttpTextResult(-1, null, "Blocked non-HTTPS URL")
            }
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                useCaches = false
                instanceFollowRedirects = true
                connectTimeout = 6_000
                readTimeout = 8_000
                setRequestProperty("User-Agent", "Hoho-Rejoiner-Android")
                setRequestProperty("Accept", "application/json")
            }
            val code = conn.responseCode
            if (!conn.url.protocol.equals("https", ignoreCase = true)) {
                return HttpTextResult(-1, null, "Blocked non-HTTPS redirect")
            }
            if (code !in 200..299) {
                return HttpTextResult(code, null, "Roblox API HTTP $code")
            }
            conn.inputStream.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(16 * 1024)
                var total = 0
                while (true) {
                    currentCoroutineContext().ensureActive()
                    val n = input.read(buf)
                    if (n <= 0) break
                    total += n
                    if (total > MAX_RESPONSE_BYTES) {
                        return HttpTextResult(code, null, "Response exceeded size limit")
                    }
                    out.write(buf, 0, n)
                }
                HttpTextResult(code, out.toString("UTF-8"))
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.d(TAG, "Roblox API request failed: ${e.message}")
            HttpTextResult(-1, null, "Offline or Roblox API unreachable")
        } finally {
            conn?.disconnect()
        }
    }
}
