package com.example.vibeemua

import android.content.SharedPreferences
import androidx.compose.runtime.*
import androidx.core.content.edit
import kotlinx.coroutines.*
import org.json.JSONArray
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

private const val API = "https://api.github.com/repos/vulcandth/vibeEmu/releases?per_page=100"
private const val MAX_BYTES = 4 * 1024 * 1024
private const val DAY = 24 * 60 * 60 * 1000L

/** Only the tags produced by the app packaging workflow can form a link. */
@ConsistentCopyVisibility
internal data class AppVersion private constructor(
    val name: String,
    private val major: Int,
    private val minor: Int,
    private val patch: Int,
    val preview: Int?,
) : Comparable<AppVersion> {
    val url get() = "https://github.com/vulcandth/vibeEmu/releases/tag/app-v$name"
    override fun compareTo(other: AppVersion) = compareValuesBy(this, other,
        { it.major }, { it.minor }, { it.patch }, { it.preview == null }, { it.preview })

    companion object {
        private val pattern = Regex("""(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-preview\.([1-9][0-9]*))?""")

        fun parse(name: String?): AppVersion? {
            val numbers = pattern.matchEntire(name ?: return null)?.groupValues ?: return null
            return AppVersion(name, numbers[1].toIntOrNull() ?: return null, numbers[2].toIntOrNull() ?: return null,
                numbers[3].toIntOrNull() ?: return null, numbers[4].takeIf(String::isNotEmpty)?.let {
                    it.toIntOrNull() ?: return null
                })
        }
    }
}

/** Public previews also see stable builds. Never compare a local test build
 * to a public version as if they shared an installation. */
internal fun androidRelease(json: String, previews: Boolean): AppVersion? {
    val releases = JSONArray(json)
    var best: AppVersion? = null
    for (i in 0 until releases.length()) {
        val release = releases.optJSONObject(i) ?: continue
        val tag = release.optString("tag_name")
        if (release.optBoolean("draft", true) || !tag.startsWith("app-v")) continue
        val version = AppVersion.parse(tag.removePrefix("app-v")) ?: continue
        if (best != null && version <= best) continue
        val preview = version.preview != null || release.optBoolean("prerelease", true)
        if (preview && !previews) continue
        val file = if (preview) "vibeEmu-android-preview.apk" else "vibeEmu-android.apk"
        val files = release.optJSONArray("assets") ?: continue
        for (j in 0 until files.length()) {
            val asset = files.optJSONObject(j) ?: continue
            if (asset.optString("state") == "uploaded" && asset.optLong("size") > 0 && asset.optString("name") == file) {
                best = version
                break
            }
        }
    }
    return best
}

private class RateLimit : IOException()

private suspend fun fetchAndroidReleases(): String = withContext(Dispatchers.IO) {
    val request = URL(API).openConnection() as HttpURLConnection
    try {
        request.instanceFollowRedirects = false
        request.connectTimeout = 6_000
        request.readTimeout = 8_000
        request.setRequestProperty("Accept", "application/vnd.github+json")
        request.setRequestProperty("User-Agent", "vibeEmu")
        request.setRequestProperty("X-GitHub-Api-Version", "2026-03-10")
        when (request.responseCode) {
            403, 429 -> throw RateLimit()
            200 -> Unit
            else -> throw IOException()
        }
        request.inputStream.use { input ->
            val response = ByteArrayOutputStream()
            val buffer = ByteArray(16 * 1024)
            while (true) {
                ensureActive()
                val count = input.read(buffer)
                if (count < 0) break
                if (response.size() + count > MAX_BYTES) throw IOException()
                response.write(buffer, 0, count)
            }
            response.toString("UTF-8")
        }
    } finally {
        request.disconnect()
    }
}

/** Owned by the player. Use a separate preference file so a version check
 * cannot affect the startup profile or the library's first-install detection. */
internal class AndroidUpdates(
    private val store: SharedPreferences,
    private val installed: AppVersion? = AppVersion.parse(BuildConfig.VERSION_NAME),
    private val now: () -> Long = System::currentTimeMillis,
    private val fetch: suspend () -> String = ::fetchAndroidReleases,
) {
    private val previews = installed?.preview != null || installed == null
    private val cacheKey = if (previews) "latest_preview" else "latest_stable"
    // Older builds wrote this key only when the player changed the switch.
    // A cached result or a previous automatic check is not consent.
    var daily by mutableStateOf(store.getBoolean("daily", false))
        private set
    var checking by mutableStateOf(false)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var latest by mutableStateOf(AppVersion.parse(store.getString(cacheKey, null)))
        private set
    private var dismissed by mutableStateOf(store.getString("dismissed", null))
    val localBuild get() = installed == null
    val newer get() = latest?.takeIf { installed != null && it > installed }
    val notice get() = newer?.takeIf { daily && it.name != dismissed }

    fun enable(value: Boolean) {
        daily = value
        store.edit { putBoolean("daily", value) }
    }

    fun dismiss(version: AppVersion) {
        dismissed = version.name
        store.edit { putString("dismissed", version.name) }
    }

    suspend fun check(manual: Boolean = false) {
        if (checking || (!manual && !daily)) return
        val last = store.getLong("last_attempt", -1)
        val start = now()
        if (!manual && last >= 0 && start - last in 0 until DAY) return
        checking = true
        failure = null
        // Count failures too. An offline phone should not make a new request
        // each time a player closes a game. A manual retry is always available.
        store.edit { putLong("last_attempt", start) }
        try {
            val data = withTimeoutOrNull(15_000) { fetch() } ?: throw IOException()
            val found = withContext(Dispatchers.Default) { androidRelease(data, previews) }
            // A successful check can withdraw a cached offer if the APK was pulled.
            // Keep the previous result only when we could not reach the catalog.
            latest = found
            store.edit { putString(cacheKey, found?.name) }
            if (found == null) failure = "No Android release found. Try again later."
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (_: RateLimit) {
            failure = "GitHub is limiting requests. Try again later."
        } catch (_: Exception) {
            failure = "Couldn’t check for updates. Try again later."
        } finally {
            checking = false
        }
    }
}
