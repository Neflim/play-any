package com.neflim.playany.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Une cada canción con su video usando las mismas reglas que la versión de PC:
 * primero por ID de YouTube en el nombre del archivo y después por nombre.
 */
class CanvasVideoIndex(videos: List<Pair<String, String>>) {
    private val byYoutubeId = HashMap<String, String>()
    private val byName = HashMap<String, String>()

    init {
        // Si hay varios formatos del mismo video se queda con el mejor para el celu
        videos
            .filter { (name, _) -> rank(name) >= 0 }
            .sortedByDescending { (name, _) -> rank(name) }
            .forEach { (name, uri) ->
                val stem = name.substringBeforeLast('.')
                youtubeId(stem)?.let { byYoutubeId.putIfAbsent(it, uri) }
                nameKey(stem).takeIf { it.isNotEmpty() }?.let { byName.putIfAbsent(it, uri) }
            }
    }

    fun match(fileStem: String, artist: String, title: String): String? {
        youtubeId(fileStem)?.let { id -> byYoutubeId[id]?.let { return it } }
        nameKey(fileStem).takeIf { it.isNotEmpty() }?.let { key -> byName[key]?.let { return it } }
        return byName[nameKey("$artist - $title")]
    }

    companion object {
        private const val MAX_DEPTH = 4
        private const val MAX_FOLDERS = 300
        private val YT_ID = Regex("\\[([A-Za-z0-9_-]{11})]")

        internal fun youtubeId(stem: String): String? = YT_ID.findAll(stem).lastOrNull()?.groupValues?.get(1)

        internal fun nameKey(stem: String): String =
            stem.replace(YT_ID, "").lowercase().replace(".canvas", "").replace(Regex("\\s+"), " ").trim()

        private fun rank(name: String): Int = when (name.substringAfterLast('.', "").lowercase()) {
            "mp4", "m4v" -> 4
            "webm" -> 3
            "mov", "mkv" -> 2
            "gif" -> 1
            else -> -1
        }

        /** Lista los videos de la carpeta elegida, con sus subcarpetas. */
        suspend fun fromFolder(context: Context, treeUri: String): CanvasVideoIndex = withContext(Dispatchers.IO) {
            val found = mutableListOf<Pair<String, String>>()
            runCatching {
                val tree = Uri.parse(treeUri)
                val pending = ArrayDeque(listOf(DocumentsContract.getTreeDocumentId(tree) to 1))
                var visited = 0
                while (pending.isNotEmpty() && visited++ < MAX_FOLDERS) {
                    val (docId, depth) = pending.removeFirst()
                    context.contentResolver.query(
                        DocumentsContract.buildChildDocumentsUriUsingTree(tree, docId),
                        arrayOf(
                            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                            DocumentsContract.Document.COLUMN_MIME_TYPE,
                        ),
                        null,
                        null,
                        null,
                    )?.use { c ->
                        while (c.moveToNext()) {
                            val id = c.getString(0) ?: continue
                            val name = c.getString(1).orEmpty()
                            if (c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
                                if (depth < MAX_DEPTH) pending.addLast(id to depth + 1)
                            } else if (rank(name) >= 0) {
                                found += name to DocumentsContract.buildDocumentUriUsingTree(tree, id).toString()
                            }
                        }
                    }
                }
            }
            CanvasVideoIndex(found)
        }
    }
}
