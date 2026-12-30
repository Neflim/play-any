package com.neflim.playany.data

import android.content.Context
import com.neflim.playany.model.AndroidPalette
import com.neflim.playany.model.AndroidUiLayout
import com.neflim.playany.model.CanvasClip
import com.neflim.playany.model.EqPreset
import com.neflim.playany.model.Playlist
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import org.json.JSONArray
import org.json.JSONObject

data class PersistedUserState(
    val uiLayout: AndroidUiLayout = AndroidUiLayout.VINYL_RETRO,
    val uiPalette: AndroidPalette = AndroidPalette.EMERALD,
    val eqEnabled: Boolean = false,
    val eqPreset: EqPreset = EqPreset.FLAT,
    /** Normalized relative folders like "Music/", "Download/Musica/". Defaults to Music/ only! */
    val musicFolders: List<String> = listOf("Music/"),
    val includeSubfolders: Boolean = true,
    val excludeVoiceAndSystemAudio: Boolean = true,
    val likedTrackIds: Set<Long> = emptySet(),
    val playlists: List<Playlist> = emptyList(),
    val customTrackCovers: Map<Long, String> = emptyMap(),
    val customTrackCanvases: Map<Long, String> = emptyMap(),
    /** Carpeta de videos para unir solos con las canciones. */
    val canvasFolderUri: String? = null,
    /** Canciones a las que se les quitó un video detectado automáticamente. */
    val disabledAutoCanvasIds: Set<Long> = emptySet(),
    val canvasClips: Map<Long, CanvasClip> = emptyMap(),
    val playCounts: Map<Long, Int> = emptyMap(),
    val lastPlayedMs: Map<Long, Long> = emptyMap(),
)

class UserStateStore(context: Context) {
    private val prefs = context.getSharedPreferences("play_any_state_v1", Context.MODE_PRIVATE)

    fun load(): PersistedUserState {
        val raw = prefs.getString("state_json", null) ?: return PersistedUserState()
        return try {
            val root = JSONObject(raw)
            val liked = mutableSetOf<Long>()
            root.optJSONArray("liked")?.let { arr ->
                for (i in 0 until arr.length()) liked.add(arr.getLong(i))
            }

            val playlists = mutableListOf<Playlist>()
            root.optJSONArray("playlists")?.let { arr ->
                for (i in 0 until arr.length()) {
                    val obj = arr.getJSONObject(i)
                    val ids = mutableListOf<Long>()
                    obj.optJSONArray("trackIds")?.let { tArr ->
                        for (j in 0 until tArr.length()) ids.add(tArr.getLong(j))
                    }
                    playlists.add(
                        Playlist(
                            id = obj.getString("id"),
                            name = obj.getString("name"),
                            description = obj.optString("description", ""),
                            trackIds = ids,
                            customCoverUri = obj.optString("customCoverUri", "").ifBlank { null },
                        )
                    )
                }
            }

            val covers = mutableMapOf<Long, String>()
            root.optJSONObject("customCovers")?.let { obj ->
                obj.keys().forEach { k -> k.toLongOrNull()?.let { id -> covers[id] = obj.getString(k) } }
            }

            val canvases = mutableMapOf<Long, String>()
            root.optJSONObject("customCanvases")?.let { obj ->
                obj.keys().forEach { k -> k.toLongOrNull()?.let { id -> canvases[id] = obj.getString(k) } }
            }

            val disabledAuto = mutableSetOf<Long>()
            root.optJSONArray("disabledAutoCanvases")?.let { arr ->
                for (i in 0 until arr.length()) disabledAuto.add(arr.getLong(i))
            }

            val clips = mutableMapOf<Long, CanvasClip>()
            root.optJSONObject("canvasClips")?.let { obj ->
                obj.keys().forEach { k ->
                    val clip = obj.optJSONObject(k) ?: return@forEach
                    k.toLongOrNull()?.let { id -> clips[id] = CanvasClip(clip.optLong("start"), clip.optLong("length")) }
                }
            }

            val counts = mutableMapOf<Long, Int>()
            root.optJSONObject("playCounts")?.let { obj ->
                obj.keys().forEach { k -> k.toLongOrNull()?.let { id -> counts[id] = obj.optInt(k, 0) } }
            }

            val lastPlayed = mutableMapOf<Long, Long>()
            root.optJSONObject("lastPlayed")?.let { obj ->
                obj.keys().forEach { k -> k.toLongOrNull()?.let { id -> lastPlayed[id] = obj.optLong(k, 0L) } }
            }

            val folders = mutableListOf<String>()
            val hasFoldersKey = root.has("musicFolders")
            root.optJSONArray("musicFolders")?.let { arr ->
                for (i in 0 until arr.length()) {
                    val f = normalizeFolderPath(arr.optString(i, ""))
                    if (f.isNotEmpty() && f !in folders) folders.add(f)
                }
            }

            PersistedUserState(
                uiLayout = AndroidUiLayout.fromId(root.optString("uiLayout", "").ifBlank { null }),
                uiPalette = AndroidPalette.fromId(root.optString("uiPalette", "").ifBlank { null }),
                eqEnabled = root.optBoolean("eqEnabled", false),
                eqPreset = EqPreset.fromId(root.optString("eqPreset", "").ifBlank { null }),
                musicFolders = if (hasFoldersKey) folders else listOf("Music/"),
                includeSubfolders = root.optBoolean("includeSubfolders", true),
                excludeVoiceAndSystemAudio = root.optBoolean("excludeVoiceAndSystemAudio", true),
                likedTrackIds = liked,
                playlists = playlists,
                customTrackCovers = covers,
                customTrackCanvases = canvases,
                canvasFolderUri = root.optString("canvasFolderUri", "").ifBlank { null },
                disabledAutoCanvasIds = disabledAuto,
                canvasClips = clips.filterValues { it.lengthMs > 0L },
                playCounts = counts,
                lastPlayedMs = lastPlayed,
            )
        } catch (_: Exception) {
            PersistedUserState()
        }
    }

    fun save(state: PersistedUserState) {
        val root = JSONObject()
        root.put("uiLayout", state.uiLayout.id)
        root.put("uiPalette", state.uiPalette.id)
        root.put("eqEnabled", state.eqEnabled)
        root.put("eqPreset", state.eqPreset.id)
        root.put("includeSubfolders", state.includeSubfolders)
        root.put("excludeVoiceAndSystemAudio", state.excludeVoiceAndSystemAudio)

        val folderArr = JSONArray()
        state.musicFolders.forEach { folderArr.put(normalizeFolderPath(it)) }
        root.put("musicFolders", folderArr)

        val likedArr = JSONArray()
        state.likedTrackIds.forEach { likedArr.put(it) }
        root.put("liked", likedArr)

        val plArr = JSONArray()
        state.playlists.forEach { pl ->
            val obj = JSONObject()
            obj.put("id", pl.id)
            obj.put("name", pl.name)
            obj.put("description", pl.description)
            obj.put("customCoverUri", pl.customCoverUri ?: "")
            val tArr = JSONArray()
            pl.trackIds.forEach { tArr.put(it) }
            obj.put("trackIds", tArr)
            plArr.put(obj)
        }
        root.put("playlists", plArr)

        val covObj = JSONObject()
        state.customTrackCovers.forEach { (k, v) -> covObj.put(k.toString(), v) }
        root.put("customCovers", covObj)

        val canObj = JSONObject()
        state.customTrackCanvases.forEach { (k, v) -> canObj.put(k.toString(), v) }
        root.put("customCanvases", canObj)

        root.put("canvasFolderUri", state.canvasFolderUri ?: "")
        root.put("disabledAutoCanvases", JSONArray().apply { state.disabledAutoCanvasIds.forEach { put(it) } })
        val clipObj = JSONObject()
        state.canvasClips.forEach { (k, v) ->
            clipObj.put(k.toString(), JSONObject().put("start", v.startMs).put("length", v.lengthMs))
        }
        root.put("canvasClips", clipObj)

        val cntObj = JSONObject()
        state.playCounts.forEach { (k, v) -> cntObj.put(k.toString(), v) }
        root.put("playCounts", cntObj)

        val lpObj = JSONObject()
        state.lastPlayedMs.forEach { (k, v) -> lpObj.put(k.toString(), v) }
        root.put("lastPlayed", lpObj)

        prefs.edit().putString("state_json", root.toString()).apply()
    }

    /** Cambia el me gusta desde fuera de la app (widget) y le avisa a la pantalla abierta. */
    fun toggleLikeExternally(trackId: Long): Boolean {
        val current = load()
        val liked = trackId !in current.likedTrackIds
        val next = if (liked) current.likedTrackIds + trackId else current.likedTrackIds - trackId
        save(current.copy(likedTrackIds = next))
        _externalLikes.tryEmit(trackId to liked)
        return liked
    }

    companion object {
        private val _externalLikes = MutableSharedFlow<Pair<Long, Boolean>>(extraBufferCapacity = 16)
        val externalLikes: SharedFlow<Pair<Long, Boolean>> = _externalLikes.asSharedFlow()

        fun normalizeFolderPath(raw: String): String {
            val cleaned = raw
                .replace('\\', '/')
                .trim()
                .trimStart('/')
                .trimEnd('/')
            return if (cleaned.isEmpty()) "" else "$cleaned/"
        }
    }
}
