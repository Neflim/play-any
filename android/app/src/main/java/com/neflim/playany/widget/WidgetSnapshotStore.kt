package com.neflim.playany.widget

import android.content.Context

/** Recuerda qué mostraba el widget aunque Android cierre la app. */
internal object WidgetSnapshotStore {
    private const val PREFS = "play_any_widget_v1"

    fun save(context: Context, snap: WidgetTrackSnapshot) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putBoolean("hasTrack", snap.hasTrack)
            .putLong("trackId", snap.trackId ?: -1L)
            .putString("title", snap.title)
            .putString("artist", snap.artist)
            .putString("codec", snap.codec)
            .putString("cover", snap.coverUri)
            .putBoolean("liked", snap.liked)
            .putLong("position", snap.positionMs)
            .putLong("duration", snap.durationMs)
            .apply()
    }

    /** Siempre vuelve en pausa: si hubo que leerlo de disco, el reproductor no está sonando. */
    fun load(context: Context): WidgetTrackSnapshot {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (!prefs.getBoolean("hasTrack", false)) return WidgetTrackSnapshot()
        return WidgetTrackSnapshot(
            trackId = prefs.getLong("trackId", -1L).takeIf { it >= 0L },
            title = prefs.getString("title", null).orEmpty(),
            artist = prefs.getString("artist", null).orEmpty(),
            codec = prefs.getString("codec", null).orEmpty(),
            coverUri = prefs.getString("cover", null),
            isPlaying = false,
            liked = prefs.getBoolean("liked", false),
            positionMs = prefs.getLong("position", 0L),
            durationMs = prefs.getLong("duration", 0L),
            hasTrack = true,
        )
    }
}
