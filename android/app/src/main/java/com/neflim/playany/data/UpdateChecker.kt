package com.neflim.playany.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import com.neflim.playany.BuildConfig
import com.neflim.playany.model.UpdateCheckInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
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

    /** Downloads the signed release APK into `cacheDir/updates/` following GitHub CDN redirects. */
    suspend fun downloadApkToCache(
        context: Context,
        downloadUrl: String,
        onProgress: (Int) -> Unit,
    ): Result<File> = withContext(Dispatchers.IO) {
        runCatching {
            val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
            val outFile = File(updatesDir, "play-any-update.apk")
            if (outFile.exists()) outFile.delete()

            var currentUrl = downloadUrl
            var conn: HttpURLConnection? = null
            var redirects = 0
            while (redirects < 6) {
                val c = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                    requestMethod = "GET"
                    instanceFollowRedirects = false
                    connectTimeout = 12_000
                    readTimeout = 25_000
                    setRequestProperty("User-Agent", "Play-Any-Android/${BuildConfig.VERSION_NAME}")
                }
                val code = c.responseCode
                if (code in 300..399) {
                    val loc = c.getHeaderField("Location") ?: error("Redirección sin destino")
                    c.disconnect()
                    currentUrl = loc
                    redirects++
                } else if (code in 200..299) {
                    conn = c
                    break
                } else {
                    c.disconnect()
                    error("Error descargando APK (HTTP $code)")
                }
            }

            val activeConn = conn ?: error("Demasiadas redirecciones al descargar APK")
            val totalBytes = activeConn.contentLengthLong
            var downloaded = 0L
            var lastPct = -1

            activeConn.inputStream.use { input ->
                FileOutputStream(outFile).use { output ->
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val read = input.read(buf)
                        if (read <= 0) break
                        output.write(buf, 0, read)
                        downloaded += read
                        val pct = if (totalBytes > 0L) {
                            ((downloaded * 100L) / totalBytes).toInt().coerceIn(1, 99)
                        } else {
                            50
                        }
                        if (pct != lastPct) {
                            lastPct = pct
                            onProgress(pct)
                        }
                    }
                }
            }
            activeConn.disconnect()

            if (!outFile.isFile || outFile.length() < 100_000L) {
                error("El APK descargado parece incompleto")
            }
            onProgress(100)
            outFile
        }
    }

    /**
     * Opens Android's native PackageInstaller for the downloaded APK.
     * Returns `true` if the installer launched, or `false` if the user was sent to enable
     * "Install unknown apps" permission for Play Any first.
     */
    fun launchApkInstaller(context: Context, apkFile: File): Boolean {
        if (!context.packageManager.canRequestPackageInstalls()) {
            val settingsIntent = Intent(
                Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:${context.packageName}"),
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(settingsIntent)
            return false
        }

        val uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            apkFile,
        )
        val installIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(installIntent)
        return true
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
