package com.neflim.playany.player

import android.app.PendingIntent
import android.content.Intent
import android.media.audiofx.Equalizer
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.neflim.playany.MainActivity
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.model.EqPreset
import com.neflim.playany.widget.PlayAnyWidgetProvider
import com.neflim.playany.widget.WidgetTrackSnapshot

object AudioEffectBridge {
    @Volatile
    private var equalizer: Equalizer? = null

    @Volatile
    private var eqEnabled: Boolean = false

    @Volatile
    private var eqPreset: EqPreset = EqPreset.FLAT

    fun attachToSession(audioSessionId: Int) {
        if (audioSessionId == C.AUDIO_SESSION_ID_UNSET || audioSessionId == 0) return
        release()
        runCatching {
            equalizer = Equalizer(0, audioSessionId).apply {
                enabled = eqEnabled
                applyPresetBands(this, eqPreset)
            }
        }
    }

    fun updateEq(enabled: Boolean, preset: EqPreset) {
        eqEnabled = enabled
        eqPreset = preset
        runCatching {
            equalizer?.let { eq ->
                eq.enabled = enabled
                applyPresetBands(eq, preset)
            }
        }
    }

    private fun applyPresetBands(eq: Equalizer, preset: EqPreset) {
        val numBands = eq.numberOfBands.toInt().coerceAtLeast(1)
        val range = eq.bandLevelRange
        val minMb = range[0].toInt()
        val maxMb = range[1].toInt()
        val targets = preset.bandsDb
        for (band in 0 until numBands) {
            val mappedIdx = ((band.toFloat() / numBands) * targets.size)
                .toInt()
                .coerceIn(0, targets.lastIndex)
            val targetMb = (targets[mappedIdx] * 100f).toInt().coerceIn(minMb, maxMb)
            eq.setBandLevel(band.toShort(), targetMb.toShort())
        }
    }

    fun release() {
        runCatching { equalizer?.release() }
        equalizer = null
    }
}

class PlayAnyPlaybackService : MediaSessionService() {
    private var mediaSession: MediaSession? = null
    private var player: ExoPlayer? = null
    private lateinit var store: UserStateStore
    private val mainHandler = Handler(Looper.getMainLooper())

    private val widgetProgressTicker = object : Runnable {
        override fun run() {
            val exo = player ?: return
            if (exo.isPlaying && PlayAnyWidgetProvider.hasActiveWidgets(applicationContext)) {
                pushWidgetUpdate(exo)
                mainHandler.postDelayed(this, 4000L)
            }
        }
    }

    companion object {
        const val ACTION_TOGGLE_PLAY_PAUSE = "com.neflim.playany.SERVICE_PLAY_PAUSE"
        const val ACTION_NEXT = "com.neflim.playany.SERVICE_NEXT"
        const val ACTION_PREV = "com.neflim.playany.SERVICE_PREV"
        const val ACTION_TOGGLE_LIKE = "com.neflim.playany.SERVICE_TOGGLE_LIKE"
        const val EXTRA_CODEC = "codec"
        const val EXTRA_COVER_URI = "cover_uri"
    }

    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()
        store = UserStateStore(applicationContext)

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        val exoPlayer = ExoPlayer.Builder(this)
            .setAudioAttributes(audioAttributes, true)
            .setHandleAudioBecomingNoisy(true)
            .build()

        exoPlayer.addListener(object : Player.Listener {
            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                AudioEffectBridge.attachToSession(audioSessionId)
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                pushWidgetUpdate(exoPlayer)
                mainHandler.removeCallbacks(widgetProgressTicker)
                if (isPlaying) {
                    mainHandler.postDelayed(widgetProgressTicker, 4000L)
                }
            }

            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                pushWidgetUpdate(exoPlayer)
            }

            override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
                pushWidgetUpdate(exoPlayer)
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int,
            ) {
                pushWidgetUpdate(exoPlayer)
            }
        })

        AudioEffectBridge.attachToSession(exoPlayer.audioSessionId)

        val openAppIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            putExtra(MainActivity.EXTRA_OPEN_PLAYER, true)
        }
        val sessionActivity = PendingIntent.getActivity(
            this,
            100,
            openAppIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        player = exoPlayer
        mediaSession = MediaSession.Builder(this, exoPlayer)
            .setSessionActivity(sessionActivity)
            .build()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val exo = player
        when (intent?.action) {
            ACTION_TOGGLE_PLAY_PAUSE -> {
                if (exo != null && exo.mediaItemCount > 0) {
                    if (exo.isPlaying) exo.pause() else exo.play()
                    pushWidgetUpdate(exo)
                }
            }
            ACTION_NEXT -> {
                if (exo != null && exo.hasNextMediaItem()) {
                    exo.seekToNextMediaItem()
                    exo.play()
                    pushWidgetUpdate(exo)
                }
            }
            ACTION_PREV -> {
                if (exo != null) {
                    if (exo.currentPosition > 3500L) {
                        exo.seekTo(0L)
                    } else if (exo.hasPreviousMediaItem()) {
                        exo.seekToPreviousMediaItem()
                    }
                    exo.play()
                    pushWidgetUpdate(exo)
                }
            }
            ACTION_TOGGLE_LIKE -> {
                val tid = exo?.currentMediaItem?.mediaId?.toLongOrNull()
                if (exo != null && tid != null) {
                    val current = store.load()
                    val nextLiked = current.likedTrackIds.toMutableSet()
                    if (!nextLiked.add(tid)) nextLiked.remove(tid)
                    store.save(current.copy(likedTrackIds = nextLiked))
                    pushWidgetUpdate(exo)
                }
            }
        }
        return super.onStartCommand(intent, flags, startId)
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? =
        mediaSession

    override fun onTaskRemoved(rootIntent: Intent?) {
        val exo = player
        if (exo == null || !exo.playWhenReady || exo.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(widgetProgressTicker)
        AudioEffectBridge.release()
        mediaSession?.run {
            player.release()
            release()
        }
        mediaSession = null
        player = null
        super.onDestroy()
    }

    private fun pushWidgetUpdate(exo: ExoPlayer) {
        val item = exo.currentMediaItem
        val meta = item?.mediaMetadata
        val extras: Bundle? = meta?.extras
        val tid = item?.mediaId?.toLongOrNull()
        val isLiked = tid != null && tid in store.load().likedTrackIds
        val snap = WidgetTrackSnapshot(
            trackId = tid,
            title = meta?.title?.toString()?.ifBlank { "Play Any" } ?: "Sin reproducción",
            artist = meta?.artist?.toString()?.ifBlank { "Tocá para elegir una canción" }
                ?: "Tocá para elegir una canción",
            codec = extras?.getString(EXTRA_CODEC) ?: "OPUS · FLAC",
            coverUri = extras?.getString(EXTRA_COVER_URI) ?: meta?.artworkUri?.toString(),
            isPlaying = exo.isPlaying,
            liked = isLiked,
            positionMs = exo.currentPosition.coerceAtLeast(0L),
            durationMs = exo.duration.coerceAtLeast(0L),
            hasTrack = item != null,
        )
        PlayAnyWidgetProvider.updateAllWidgets(applicationContext, snap)
    }
}
