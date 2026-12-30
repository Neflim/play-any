package com.neflim.playany.model

import androidx.compose.runtime.Immutable

/** Parte del video que se repite como Canvas. */
@Immutable
data class CanvasClip(val startMs: Long, val lengthMs: Long)

@Immutable
data class Track(
    val id: Long,
    val contentUri: String,
    val title: String,
    val artist: String,
    val album: String,
    val durationMs: Long,
    val codec: String,
    val bitrateKbps: Int,
    val fileSizeBytes: Long,
    val albumArtUri: String?,
    val customCoverUri: String? = null,
    val canvasUri: String? = null,
    /** true si el video salió solo de la carpeta de videos, false si se eligió a mano. */
    val canvasIsAuto: Boolean = false,
    val canvasClip: CanvasClip? = null,
    val fileStem: String = "",
    val liked: Boolean = false,
    val playCount: Int = 0,
    val lastPlayedMs: Long = 0L,
) {
    val effectiveCoverUri: String?
        get() = customCoverUri ?: albumArtUri

    val isLossless: Boolean
        get() = codec == "FLAC" || codec == "WAV"

    val qualityBadge: String
        get() = when {
            codec == "FLAC" -> "FLAC Lossless"
            codec == "OPUS" && bitrateKbps > 0 -> "OPUS · ${bitrateKbps}k"
            codec == "OPUS" -> "OPUS Hi-Q"
            bitrateKbps > 0 -> "$codec · ${bitrateKbps}k"
            else -> codec
        }
}

@Immutable
data class Playlist(
    val id: String,
    val name: String,
    val description: String = "",
    val trackIds: List<Long> = emptyList(),
    val customCoverUri: String? = null,
)

@Immutable
data class DetectedMusicFolder(
    val relativePath: String,
    val displayName: String,
    val trackCount: Int,
)

enum class AndroidUiLayout(
    val id: String,
    val displayName: String,
    val tag: String,
    val description: String,
) {
    VINYL_RETRO(
        id = "vinyl-retro",
        displayName = "Vinilo Retro",
        tag = "Tocadiscos",
        description = "Al elegir una canción abre el disco vinilo giratorio a pantalla completa con barra circular táctil."
    ),
    SPOTIFY_DARK(
        id = "spotify",
        displayName = "Estudio Clásico",
        tag = "Estilo Spotify",
        description = "Barra inferior clásica, reproductor moderno con portada grande o Canvas de video en loop."
    ),
    FLOATING_ISLAND(
        id = "dock-floating",
        displayName = "Isla Flotante",
        tag = "Aura Glass",
        description = "Fondo atmosférico reactivo a la portada y navegación + mini-reproductor flotantes tipo cápsula."
    ),
    APPLE_MINIMAL(
        id = "apple-top",
        displayName = "Barra Superior",
        tag = "Minimal",
        description = "Navegación limpia en píldoras arriba (sin barra inferior), tarjetas grandes y dock flotante."
    );

    companion object {
        fun fromId(id: String?): AndroidUiLayout =
            entries.firstOrNull { it.id == id } ?: VINYL_RETRO
    }
}

enum class AndroidPalette(
    val id: String,
    val displayName: String,
    val description: String,
    val previewColors: List<Long>,
    val isAdaptive: Boolean = false,
) {
    EMERALD(
        id = "emerald",
        displayName = "Spotify Verde",
        description = "Grafito oscuro y verde vibrante",
        previewColors = listOf(0xFF000000, 0xFF141417, 0xFF1ED760),
    ),
    AMBER_VINYL(
        id = "amber-vinyl",
        displayName = "Ámbar Analógico",
        description = "Espresso cálido y dorado vinilo",
        previewColors = listOf(0xFF0A0806, 0xFF1D1610, 0xFFF59E0B),
    ),
    CRIMSON(
        id = "crimson",
        displayName = "Apple Coral",
        description = "Cristal oscuro y acento rojo coral",
        previewColors = listOf(0xFF0A0B10, 0xFF1E2130, 0xFFFA2D48),
    ),
    OLED_CYAN(
        id = "oled-cyan",
        displayName = "Tidal OLED Cian",
        description = "Negro puro OLED y cian audiófilo",
        previewColors = listOf(0xFF000000, 0xFF0A0C12, 0xFF00E5FF),
    ),
    VIOLET_NEON(
        id = "violet-neon",
        displayName = "Amatista Synth",
        description = "Índigo medianoche y violeta neón",
        previewColors = listOf(0xFF07050C, 0xFF181228, 0xFFA855F7),
    ),
    ROSE_GOLD(
        id = "rose-gold",
        displayName = "Rosa Sakura",
        description = "Obsidiana suave y rosa luminoso",
        previewColors = listOf(0xFF0B070A, 0xFF1E141B, 0xFFF472B6),
    ),
    OCEAN_BLUE(
        id = "ocean-blue",
        displayName = "Azul Zafiro",
        description = "Pizarra profunda y azul cobalto",
        previewColors = listOf(0xFF060B12, 0xFF121E2E, 0xFF38BDF8),
    ),
    ADAPTIVE(
        id = "adaptive",
        displayName = "Camaleón (Portada)",
        description = "Toma los colores de la canción actual",
        previewColors = listOf(0xFF1ED760, 0xFF38BDF8, 0xFFA855F7),
        isAdaptive = true,
    );

    companion object {
        fun fromId(id: String?): AndroidPalette =
            entries.firstOrNull { it.id == id } ?: EMERALD
    }
}

enum class EqPreset(val id: String, val label: String, val bandsDb: List<Float>) {
    FLAT("flat", "Plano", listOf(0f, 0f, 0f, 0f, 0f)),
    BASS_BOOST("bass", "Bass Boost", listOf(6f, 4f, 0f, 1f, 2f)),
    VOCAL("vocal", "Vocal", listOf(-2f, 1f, 4f, 3f, 0f)),
    ELECTRONIC("electronic", "Electrónica", listOf(5f, 2f, -1f, 3f, 5f)),
    ROCK("rock", "Rock", listOf(4f, 2f, -1f, 2f, 4f)),
    NIGHT("night", "Noche suave", listOf(-3f, -1f, 1f, 0f, -2f));

    companion object {
        fun fromId(id: String?): EqPreset =
            entries.firstOrNull { it.id == id } ?: FLAT
    }
}

enum class RepeatModeOption { OFF, ALL, ONE }

@Immutable
data class PlaybackUiState(
    val currentTrackId: Long? = null,
    val isPlaying: Boolean = false,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val shuffleEnabled: Boolean = false,
    val repeatMode: RepeatModeOption = RepeatModeOption.OFF,
    val queueTrackIds: List<Long> = emptyList(),
    val queueIndex: Int = -1,
)

@Immutable
data class UpdateCheckInfo(
    val currentVersion: String,
    val latestVersion: String,
    val updateAvailable: Boolean,
    val apkDownloadUrl: String?,
    val releaseUrl: String,
    val releaseNotes: String,
)

fun formatDuration(ms: Long): String {
    val totalSecs = (ms.coerceAtLeast(0L) / 1000L)
    val mins = totalSecs / 60L
    val secs = totalSecs % 60L
    return "%d:%02d".format(mins, secs)
}
