package com.neflim.playany.player

import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player

/** La última cola se recupera sin preparar, así que el primer Play tiene que prepararla. */
fun Player.prepareIfIdleAndPlay() {
    if (playbackState == Player.STATE_IDLE) prepare()
    play()
}

/** Canción lista para el reproductor, con los datos que muestran el widget y la notificación. */
fun buildMediaItem(
    id: String,
    uri: String,
    title: String,
    artist: String,
    album: String,
    codec: String,
    durationMs: Long,
    coverUri: String?,
): MediaItem {
    val extras = Bundle().apply {
        putString(PlayAnyPlaybackService.EXTRA_CODEC, codec)
        putLong(PlayAnyPlaybackService.EXTRA_DURATION_MS, durationMs)
        coverUri?.let { putString(PlayAnyPlaybackService.EXTRA_COVER_URI, it) }
    }
    return MediaItem.Builder()
        .setMediaId(id)
        .setUri(Uri.parse(uri))
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(title)
                .setArtist(artist)
                .setAlbumTitle(album)
                .setArtworkUri(coverUri?.let(Uri::parse))
                .setExtras(extras)
                .build()
        )
        .build()
}
