package com.neflim.playany.data

import android.content.ContentUris
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import com.neflim.playany.model.DetectedMusicFolder
import com.neflim.playany.model.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

data class LibraryScanResult(
    val tracks: List<Track>,
    val detectedFolders: List<DetectedMusicFolder>,
)

object LibraryScanner {
    private val YT_ID_REGEX = Regex("\\s*\\[[A-Za-z0-9_-]{11}]\\s*$")
    private val TOPIC_SUFFIX_REGEX = Regex("\\s*-\\s*Topic$", RegexOption.IGNORE_CASE)
    private val TOPIC_MID_REGEX = Regex("\\s*-\\s*Topic\\s*-\\s*", RegexOption.IGNORE_CASE)
    private val WHATSAPP_VOICE_NAME = Regex("^(ptt|aud)-\\d{8}-wa\\d+.*", RegexOption.IGNORE_CASE)

    // Strict music audio formats ONLY (no .webm videos, no .amr/.3gp voice notes!)
    internal val AUDIO_EXTS = setOf("opus", "flac", "m4a", "mp3", "ogg", "wav", "aac")

    // Folders automatically ignored for random audios/voice notes/system sounds
    private val EXCLUDED_PATH_SEGMENTS = listOf(
        "whatsapp",
        "telegram",
        "audiorecorder",
        "recordings",
        "voice recorder",
        "callrec",
        "call recordings",
        "ringtones",
        "notifications",
        "alarms",
        "android/media",
        "android/data",
        "android/obb",
        ".thumbnails",
        "dcim/",
        "movies/",
        "pictures/",
        "tiktok",
        "instagram",
        "snapchat",
        "messenger",
    )

    suspend fun scanDeviceTracks(
        context: Context,
        userState: PersistedUserState,
    ): LibraryScanResult = withContext(Dispatchers.IO) {
        val result = mutableListOf<Track>()
        val folderCounts = linkedMapOf<String, Int>()

        val collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
        } else {
            MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        }

        val projection = buildList {
            add(MediaStore.Audio.Media._ID)
            add(MediaStore.Audio.Media.TITLE)
            add(MediaStore.Audio.Media.ARTIST)
            add(MediaStore.Audio.Media.ALBUM)
            add(MediaStore.Audio.Media.ALBUM_ID)
            add(MediaStore.Audio.Media.DURATION)
            add(MediaStore.Audio.Media.SIZE)
            add(MediaStore.Audio.Media.DISPLAY_NAME)
            add(MediaStore.Audio.Media.MIME_TYPE)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                add(MediaStore.Audio.Media.RELATIVE_PATH)
            } else {
                @Suppress("DEPRECATION")
                add(MediaStore.Audio.Media.DATA)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                add(MediaStore.Audio.Media.BITRATE)
            }
        }.toTypedArray()

        // Include Opus & FLAC files even if Android MediaStore marked IS_MUSIC = 0,
        // while skipping short sound effects (< 10s) and strictly checking extension & folder below!
        val selection =
            "(${MediaStore.Audio.Media.IS_MUSIC} != 0 " +
                "OR LOWER(${MediaStore.Audio.Media.DISPLAY_NAME}) LIKE '%.opus' " +
                "OR LOWER(${MediaStore.Audio.Media.DISPLAY_NAME}) LIKE '%.flac') " +
                "AND ${MediaStore.Audio.Media.DURATION} >= 10000"

        val sortOrder = "${MediaStore.Audio.Media.DATE_ADDED} DESC"
        val albumArtBase = Uri.parse("content://media/external/audio/albumart")
        val normalizedSelected = userState.musicFolders
            .map { UserStateStore.normalizeFolderPath(it) }
            .filter { it.isNotEmpty() }

        context.contentResolver.query(collection, projection, selection, null, sortOrder)?.use { cursor ->
            val idCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
            val titleCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
            val artistCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
            val albumCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
            val albumIdCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM_ID)
            val durCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)
            val sizeCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.SIZE)
            val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DISPLAY_NAME)
            val mimeCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.MIME_TYPE)
            val relPathCol = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                cursor.getColumnIndex(MediaStore.Audio.Media.RELATIVE_PATH)
            } else {
                -1
            }
            @Suppress("DEPRECATION")
            val dataCol = if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                cursor.getColumnIndex(MediaStore.Audio.Media.DATA)
            } else {
                -1
            }
            val bitrateCol = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                cursor.getColumnIndex(MediaStore.Audio.Media.BITRATE)
            } else {
                -1
            }

            while (cursor.moveToNext()) {
                val displayName = cursor.getString(nameCol).orEmpty()
                val mime = cursor.getString(mimeCol).orEmpty()
                if (!isAllowedAudioFormat(displayName, mime)) continue

                val relFolder = if (relPathCol >= 0) {
                    UserStateStore.normalizeFolderPath(cursor.getString(relPathCol).orEmpty())
                } else if (dataCol >= 0) {
                    extractRelativeFolderFromAbsolutePath(cursor.getString(dataCol).orEmpty())
                } else {
                    ""
                }

                // Always skip WhatsApp / voice notes / system sounds if enabled
                // (unless the user explicitly selected that exact folder!)
                val explicitlyPicked = normalizedSelected.any { it.equals(relFolder, ignoreCase = true) }
                val isJunk = isJunkAudioOrFolder(relFolder, displayName)
                if (userState.excludeVoiceAndSystemAudio && isJunk && !explicitlyPicked) {
                    continue
                }

                if (relFolder.isNotEmpty() && !isJunk) {
                    folderCounts[relFolder] = (folderCounts[relFolder] ?: 0) + 1
                }

                // Strict folder membership check (same as PC Play Any!)
                if (!matchesSelectedFolders(relFolder, normalizedSelected, userState.includeSubfolders)) {
                    continue
                }

                val id = cursor.getLong(idCol)
                val ext = displayName.substringAfterLast('.', "").lowercase()
                val codec = detectCodec(ext, mime)
                val rawTitle = cursor.getString(titleCol).orEmpty().trim()
                val rawArtist = cursor.getString(artistCol).orEmpty().trim()
                val rawAlbum = cursor.getString(albumCol).orEmpty().trim()
                val albumId = cursor.getLong(albumIdCol)
                val durationMs = cursor.getLong(durCol).coerceAtLeast(0L)
                val sizeBytes = cursor.getLong(sizeCol).coerceAtLeast(0L)
                val rawBitrate = if (bitrateCol >= 0) cursor.getInt(bitrateCol) else 0
                val bitrateKbps = when {
                    rawBitrate > 1000 -> rawBitrate / 1000
                    durationMs > 0 && sizeBytes > 0 -> ((sizeBytes * 8L) / durationMs).toInt().coerceIn(0, 9999)
                    else -> 0
                }

                val (cleanTitle, cleanArtist) = normalizeTitleAndArtist(rawTitle, rawArtist, displayName)
                val cleanAlbum = when {
                    rawAlbum.isBlank() || rawAlbum.equals("<unknown>", ignoreCase = true) -> "Sencillos"
                    else -> rawAlbum
                }

                val contentUri = ContentUris.withAppendedId(collection, id).toString()
                val albumArtUri = if (albumId > 0L) {
                    ContentUris.withAppendedId(albumArtBase, albumId).toString()
                } else {
                    null
                }

                result.add(
                    Track(
                        id = id,
                        contentUri = contentUri,
                        title = cleanTitle,
                        artist = cleanArtist,
                        album = cleanAlbum,
                        durationMs = durationMs,
                        codec = codec,
                        bitrateKbps = bitrateKbps,
                        fileSizeBytes = sizeBytes,
                        albumArtUri = albumArtUri,
                        customCoverUri = userState.customTrackCovers[id],
                        canvasUri = userState.customTrackCanvases[id],
                        canvasClip = userState.canvasClips[id],
                        fileStem = displayName.substringBeforeLast('.'),
                        liked = id in userState.likedTrackIds,
                        playCount = userState.playCounts[id] ?: 0,
                        lastPlayedMs = userState.lastPlayedMs[id] ?: 0L,
                    )
                )
            }
        }

        val detected = folderCounts.entries
            .sortedByDescending { it.value }
            .map { (path, count) ->
                DetectedMusicFolder(
                    relativePath = path,
                    displayName = path.trimEnd('/'),
                    trackCount = count,
                )
            }

        LibraryScanResult(tracks = result, detectedFolders = detected)
    }

    /** Converts Android's OpenDocumentTree URI (e.g. primary:Download/Musica) to a clean relative folder path. */
    fun treeUriToRelativePath(uri: Uri): String? = runCatching {
        val docId = DocumentsContract.getTreeDocumentId(uri)
        val colonIdx = docId.indexOf(':')
        val rawRel = if (colonIdx >= 0) docId.substring(colonIdx + 1) else docId
        val normalized = UserStateStore.normalizeFolderPath(rawRel)
        normalized.ifEmpty { null }
    }.getOrNull()

    /** Scans only the user's selected folders via MediaScannerConnection so newly copied Opus/FLAC files appear immediately. */
    fun triggerMediaRescan(
        context: Context,
        selectedFolders: List<String>,
        includeSubfolders: Boolean,
        onComplete: () -> Unit,
    ) {
        val rootStorage = Environment.getExternalStorageDirectory()
        val targetDirs = selectedFolders
            .map { UserStateStore.normalizeFolderPath(it).trimEnd('/') }
            .filter { it.isNotEmpty() }
            .map { File(rootStorage, it) }
            .filter { it.isDirectory }
            .ifEmpty {
                listOfNotNull(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC))
                    .filter { it.isDirectory }
            }

        val paths = mutableListOf<String>()
        val maxDepth = if (includeSubfolders) 5 else 1
        for (dir in targetDirs) {
            dir.walkTopDown().maxDepth(maxDepth).forEach { f: File ->
                if (f.isFile && f.extension.lowercase() in AUDIO_EXTS) {
                    paths.add(f.absolutePath)
                }
            }
        }
        if (paths.isEmpty()) {
            onComplete()
            return
        }
        var remaining = paths.size
        MediaScannerConnection.scanFile(context, paths.toTypedArray(), null) { _, _ ->
            remaining -= 1
            if (remaining <= 0) onComplete()
        }
    }

    internal fun isAllowedAudioFormat(displayName: String, mime: String): Boolean {
        val lowerMime = mime.lowercase()
        if (lowerMime.startsWith("video/") || lowerMime.startsWith("image/")) {
            return false
        }
        val ext = displayName.substringAfterLast('.', "").lowercase()
        return ext in AUDIO_EXTS
    }

    internal fun isJunkAudioOrFolder(relativeFolder: String, displayName: String): Boolean {
        val normFolder = relativeFolder.lowercase()
        if (EXCLUDED_PATH_SEGMENTS.any { normFolder.contains(it) }) {
            return true
        }
        if (WHATSAPP_VOICE_NAME.matches(displayName.trim())) {
            return true
        }
        return false
    }

    internal fun matchesSelectedFolders(
        fileFolder: String,
        selectedFolders: List<String>,
        includeSubfolders: Boolean,
    ): Boolean {
        if (selectedFolders.isEmpty()) return false
        val normFile = UserStateStore.normalizeFolderPath(fileFolder).lowercase()
        if (normFile.isEmpty()) return false
        return selectedFolders.any { sel ->
            val normSel = UserStateStore.normalizeFolderPath(sel).lowercase()
            if (normSel.isEmpty()) {
                false
            } else if (includeSubfolders) {
                normFile == normSel || normFile.startsWith(normSel)
            } else {
                normFile == normSel
            }
        }
    }

    internal fun extractRelativeFolderFromAbsolutePath(absPath: String): String {
        val clean = absPath.replace('\\', '/')
        val parent = clean.substringBeforeLast('/', "")
        val marker = "/storage/emulated/0/"
        val idx = parent.indexOf(marker, ignoreCase = true)
        val rel = if (idx >= 0) {
            parent.substring(idx + marker.length)
        } else {
            // Handle SD card paths like /storage/XXXX-XXXX/Music/Rock
            val parts = parent.trimStart('/').split('/')
            if (parts.size >= 3 && parts[0].equals("storage", ignoreCase = true)) {
                parts.drop(2).joinToString("/")
            } else {
                parent
            }
        }
        return UserStateStore.normalizeFolderPath(rel)
    }

    internal fun detectCodec(ext: String, mime: String): String {
        val m = mime.lowercase()
        return when {
            ext == "opus" || m.contains("opus") -> "OPUS"
            ext == "flac" || m.contains("flac") -> "FLAC"
            ext == "m4a" || ext == "aac" || m.contains("mp4") || m.contains("aac") -> "M4A"
            ext == "wav" || m.contains("wav") -> "WAV"
            ext == "ogg" || m.contains("ogg") -> "OGG"
            else -> "MP3"
        }
    }

    internal fun normalizeTitleAndArtist(
        rawTitle: String,
        rawArtist: String,
        displayName: String,
    ): Pair<String, String> {
        val stem = displayName
            .substringBeforeLast('.')
            .replace(YT_ID_REGEX, "")
            .replace(TOPIC_MID_REGEX, " - ")
            .trim()
        val artistMissing = rawArtist.isBlank() || rawArtist.equals("<unknown>", ignoreCase = true)
        val titleClean = rawTitle.replace(YT_ID_REGEX, "").trim()

        if (artistMissing && stem.contains(" - ")) {
            val parts = stem.split(" - ", limit = 2)
            val parsedArtist = parts[0].replace(TOPIC_SUFFIX_REGEX, "").trim()
            val parsedTitle = parts[1].trim()
            return Pair(
                parsedTitle.ifBlank { titleClean.ifBlank { stem } },
                parsedArtist.ifBlank { "Artista desconocido" }
            )
        }

        val finalArtist = if (artistMissing) {
            "Artista desconocido"
        } else {
            rawArtist.replace(TOPIC_SUFFIX_REGEX, "").trim().ifBlank { "Artista desconocido" }
        }
        val finalTitle = titleClean.ifBlank { stem.ifBlank { "Sin título" } }
        return Pair(finalTitle, finalArtist)
    }
}
