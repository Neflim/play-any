package com.neflim.playany.data

import com.neflim.playany.BuildConfig
import com.neflim.playany.model.UpdateCheckInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

object UpdateChecker {
    private const val RELEASES_API = "https://api.github.com/repos/Neflim/play-any/releases/latest"

    suspend fun checkLatestRelease(): Result<UpdateCheckInfo> = withContext(Dispatchers.IO) {
        runCatching {
            val conn = (URL(RELEASES_API).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 8000
                readTimeout = 8000
                setRequestProperty("Accept", "application/vnd.github+json")
                setRequestProperty("User-Agent", "Play-Any-Android/${BuildConfig.VERSION_NAME}")
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                error("GitHub respondió HTTP $code")
            }
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            conn.disconnect()

            val json = JSONObject(body)
            val tag = json.optString("tag_name", BuildConfig.VERSION_NAME).removePrefix("v")
            val htmlUrl = json.optString("html_url", "https://github.com/Neflim/play-any/releases")
            val notes = json.optString("body", "")

            var apkUrl: String? = null
            val assets = json.optJSONArray("assets")
            if (assets != null) {
                for (i in 0 until assets.length()) {
                    val asset = assets.getJSONObject(i)
                    val name = asset.optString("name", "").lowercase()
                    if (name.endsWith(".apk")) {
                        apkUrl = asset.optString("browser_download_url", "").ifBlank { null }
                        break
                    }
                }
            }

            val current = BuildConfig.VERSION_NAME.substringBefore('-')
            UpdateCheckInfo(
                currentVersion = current,
                latestVersion = tag,
                updateAvailable = isNewerVersion(current, tag),
                apkDownloadUrl = apkUrl,
                releaseUrl = htmlUrl,
                releaseNotes = notes,
            )
        }
    }

    internal fun parseSemver(v: String): Triple<Int, Int, Int>? {
        val parts = v.trim().removePrefix("v").substringBefore('-').split('.')
        if (parts.size < 2) return null
        val major = parts[0].toIntOrNull() ?: return null
        val minor = parts[1].toIntOrNull() ?: return null
        val patch = parts.getOrNull(2)?.toIntOrNull() ?: 0
        return Triple(major, minor, patch)
    }

    internal fun isNewerVersion(current: String, candidate: String): Boolean {
        val c = parseSemver(current) ?: return false
        val n = parseSemver(candidate) ?: return false
        if (n.first != c.first) return n.first > c.first
        if (n.second != c.second) return n.second > c.second
        return n.third > c.third
    }
}
