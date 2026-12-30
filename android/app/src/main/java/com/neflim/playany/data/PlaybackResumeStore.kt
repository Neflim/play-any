package com.neflim.playany.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

data class ResumeItem(
    val id: String,
    val uri: String,
    val title: String,
    val artist: String,
    val album: String,
    val codec: String,
    val coverUri: String?,
    val durationMs: Long,
)

data class ResumeState(
    val items: List<ResumeItem>,
    val index: Int,
    val positionMs: Long,
    val shuffle: Boolean,
    val repeatMode: Int,
)

/**
 * Guarda la última cola y el punto exacto donde quedó, para que el widget pueda
 * volver a reproducir aunque Android haya cerrado la app.
 */
class PlaybackResumeStore(context: Context) {
    private val prefs = context.getSharedPreferences("play_any_resume_v1", Context.MODE_PRIVATE)
    private val queueFile = File(context.filesDir, "ultima_cola.json")

    fun saveQueue(items: List<ResumeItem>) {
        io.execute { runCatching { writeQueue(items) } }
    }

    internal fun writeQueue(items: List<ResumeItem>) {
        val arr = JSONArray()
        items.forEach { item ->
            arr.put(
                JSONObject()
                    .put("id", item.id)
                    .put("uri", item.uri)
                    .put("title", item.title)
                    .put("artist", item.artist)
                    .put("album", item.album)
                    .put("codec", item.codec)
                    .put("cover", item.coverUri ?: "")
                    .put("duration", item.durationMs)
            )
        }
        val tmp = File(queueFile.parentFile, "${queueFile.name}.tmp")
        tmp.writeText(arr.toString())
        if (!tmp.renameTo(queueFile)) {
            queueFile.delete()
            tmp.renameTo(queueFile)
        }
    }

    fun saveProgress(index: Int, itemId: String, positionMs: Long, shuffle: Boolean, repeatMode: Int) {
        prefs.edit()
            .putInt("index", index)
            .putString("itemId", itemId)
            .putLong("position", positionMs.coerceAtLeast(0L))
            .putBoolean("shuffle", shuffle)
            .putInt("repeat", repeatMode)
            .apply()
    }

    fun load(): ResumeState? = runCatching {
        if (!queueFile.isFile) return null
        val arr = JSONArray(queueFile.readText())
        val items = (0 until arr.length()).map { i ->
            val obj = arr.getJSONObject(i)
            ResumeItem(
                id = obj.getString("id"),
                uri = obj.getString("uri"),
                title = obj.optString("title"),
                artist = obj.optString("artist"),
                album = obj.optString("album"),
                codec = obj.optString("codec"),
                coverUri = obj.optString("cover").ifBlank { null },
                durationMs = obj.optLong("duration", 0L),
            )
        }
        if (items.isEmpty()) return null

        // La cola y el índice se guardan por separado: si no coinciden, manda la canción.
        val savedIndex = prefs.getInt("index", 0)
        val savedId = prefs.getString("itemId", null)
        val matches = items.getOrNull(savedIndex)?.id == savedId
        val index = if (matches) savedIndex else items.indexOfFirst { it.id == savedId }
        ResumeState(
            items = items,
            index = index.coerceAtLeast(0),
            positionMs = if (index >= 0) prefs.getLong("position", 0L) else 0L,
            shuffle = prefs.getBoolean("shuffle", false),
            repeatMode = prefs.getInt("repeat", 0),
        )
    }.getOrNull()

    companion object {
        /** Tope de canciones guardadas, para que abrir la app siga siendo inmediato. */
        const val MAX_ITEMS = 1000

        private val io = Executors.newSingleThreadExecutor()

        /** Tramo de la cola a guardar: todo si entra, o una ventana alrededor de la canción actual. */
        internal fun windowFor(total: Int, current: Int): IntRange {
            if (total <= MAX_ITEMS) return 0 until total
            val start = (current - MAX_ITEMS / 2).coerceIn(0, total - MAX_ITEMS)
            return start until start + MAX_ITEMS
        }
    }
}
