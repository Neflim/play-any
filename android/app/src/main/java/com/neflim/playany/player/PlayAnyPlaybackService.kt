package com.neflim.playany.player

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.audiofx.Equalizer
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.annotation.OptIn
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder.DefaultShuffleOrder
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.neflim.playany.MainActivity
import com.neflim.playany.R
import com.neflim.playany.data.PlaybackResumeStore
import com.neflim.playany.data.ResumeItem
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.model.EqPreset
import com.neflim.playany.widget.PlayAnyWidgetProvider
import com.neflim.playany.widget.WidgetTrackSnapshot
import kotlin.random.Random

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
    private lateinit var resumeStore: PlaybackResumeStore
    private val mainHandler = Handler(Looper.getMainLooper())

    /** La cola se recuperó de la última vez y todavía no se tocó Play. */
    private var restoredAndUntouched = false
    private var savedWindow: IntRange = IntRange.EMPTY
    private var currentLiked = false

    private val widgetProgressTicker = object : Runnable {
        override fun run() {
            val exo = player ?: return
            if (!exo.isPlaying || !PlayAnyWidgetProvider.hasActiveWidgets(applicationContext)) return
            // Con la pantalla apagada nadie ve el widget: no se redibuja
            val screenOn = getSystemService(PowerManager::class.java)?.isInteractive ?: true
            if (screenOn) pushWidgetUpdate(exo, progressOnly = true)
            mainHandler.postDelayed(this, WIDGET_TICK_MS)
        }
    }

    private val widgetFullUpdate = Runnable { player?.let { pushWidgetUpdate(it) } }

    companion object {
        const val ACTION_TOGGLE_PLAY_PAUSE = "com.neflim.playany.SERVICE_PLAY_PAUSE"
        const val ACTION_NEXT = "com.neflim.playany.SERVICE_NEXT"
        const val ACTION_PREV = "com.neflim.playany.SERVICE_PREV"
        const val EXTRA_CODEC = "codec"
        const val EXTRA_COVER_URI = "cover_uri"
        const val EXTRA_DURATION_MS = "duration_ms"
        private const val WIDGET_TICK_MS = 4000L

        /** Servicio vivo en este proceso, o null si Android lo cerró. Solo se usa en el hilo principal. */
        var running: PlayAnyPlaybackService? = null
            private set
    }

    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()
        store = UserStateStore(applicationContext)
        resumeStore = PlaybackResumeStore(applicationContext)

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        val exoPlayer = ExoPlayer.Builder(this)
            .setAudioAttributes(audioAttributes, true)
            .setHandleAudioBecomingNoisy(true)
            .build()

        restoreLastQueue(exoPlayer)

        exoPlayer.addListener(object : Player.Listener {
            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                AudioEffectBridge.attachToSession(audioSessionId)
            }

            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                if (playWhenReady) restoredAndUntouched = false
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                refreshWidget()
                if (!isPlaying) saveProgress(exoPlayer)
            }

            override fun onTimelineChanged(timeline: Timeline, reason: Int) {
                if (reason == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) {
                    saveQueue(exoPlayer)
                    saveProgress(exoPlayer)
                }
            }

            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED) exoPlayer.startShuffleHere()
                refreshWidget()
                saveProgress(exoPlayer)
            }

            override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
                refreshWidget()
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int,
            ) {
                refreshWidget()
                saveProgress(exoPlayer)
            }

            override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) {
                exoPlayer.startShuffleHere()
                saveProgress(exoPlayer)
            }

            override fun onRepeatModeChanged(repeatMode: Int) = saveProgress(exoPlayer)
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
        val session = MediaSession.Builder(this, exoPlayer)
            .setSessionActivity(sessionActivity)
            .build()
        mediaSession = session
        // Cuando arranca desde el widget no hay ninguna pantalla conectada: hay que registrar
        // la sesión a mano para que aparezcan la notificación y los controles de bloqueo.
        addSession(session)

        running = this
        refreshWidget()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        if (action == ACTION_TOGGLE_PLAY_PAUSE || action == ACTION_NEXT || action == ACTION_PREV) {
            // Android exige pasar a primer plano enseguida al arrancar desde el widget
            showStartingNotification()
            handleTransportAction(action)
            if (player?.playWhenReady != true) {
                ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
                stopSelf()
            }
        }
        return super.onStartCommand(intent, flags, startId)
    }

    /** Botones del widget. */
    fun handleTransportAction(action: String) {
        val exo = player ?: return
        if (exo.mediaItemCount == 0) return
        when (action) {
            ACTION_TOGGLE_PLAY_PAUSE -> if (exo.isPlaying) exo.pause() else exo.prepareIfIdleAndPlay()
            ACTION_NEXT -> if (exo.hasNextMediaItem()) {
                exo.seekToNextMediaItem()
                exo.prepareIfIdleAndPlay()
            }
            ACTION_PREV -> {
                if (exo.currentPosition > 3500L) {
                    exo.seekTo(0L)
                } else if (exo.hasPreviousMediaItem()) {
                    exo.seekToPreviousMediaItem()
                }
                exo.prepareIfIdleAndPlay()
            }
        }
        refreshWidget()
    }

    /**
     * ExoPlayer ubica la canción actual en cualquier punto de la mezcla, y las que quedan antes no
     * suenan nunca. Se rearma con la actual al principio, así pasa por todas.
     */
    @OptIn(UnstableApi::class)
    private fun ExoPlayer.startShuffleHere() {
        if (!shuffleModeEnabled || mediaItemCount < 2) return
        val current = currentMediaItemIndex
        val rest = (0 until mediaItemCount).filter { it != current }.shuffled()
        setShuffleOrder(DefaultShuffleOrder(intArrayOf(current, *rest.toIntArray()), Random.nextLong()))
    }

    /** Redibuja el widget y retoma la barra de progreso (junta varios avisos seguidos en uno). */
    fun refreshWidget() {
        mainHandler.removeCallbacks(widgetFullUpdate)
        mainHandler.postDelayed(widgetFullUpdate, 40L)
        mainHandler.removeCallbacks(widgetProgressTicker)
        mainHandler.postDelayed(widgetProgressTicker, WIDGET_TICK_MS)
    }

    @OptIn(UnstableApi::class)
    override fun onUpdateNotification(session: MediaSession, startInForegroundRequired: Boolean) {
        // Abrir la app con la última canción en pausa no tiene que dejar una notificación
        if (restoredAndUntouched) return
        super.onUpdateNotification(session, startInForegroundRequired)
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
        running = null
        mainHandler.removeCallbacks(widgetProgressTicker)
        mainHandler.removeCallbacks(widgetFullUpdate)
        player?.let { exo ->
            saveProgress(exo)
            pushWidgetUpdate(exo, stopped = true)
        }
        AudioEffectBridge.release()
        mediaSession?.run {
            player.release()
            release()
        }
        mediaSession = null
        player = null
        super.onDestroy()
    }

    // ---------------------------------------------------------------- Última cola

    private fun restoreLastQueue(exo: ExoPlayer) {
        val saved = resumeStore.load() ?: return
        exo.setMediaItems(saved.items.map { it.toMediaItem() }, saved.index, saved.positionMs)
        exo.shuffleModeEnabled = saved.shuffle
        exo.repeatMode = when (saved.repeatMode) {
            Player.REPEAT_MODE_ONE -> Player.REPEAT_MODE_ONE
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ALL
            else -> Player.REPEAT_MODE_OFF
        }
        savedWindow = saved.items.indices
        restoredAndUntouched = true
    }

    private fun saveQueue(exo: ExoPlayer) {
        if (exo.mediaItemCount == 0) return
        savedWindow = PlaybackResumeStore.windowFor(exo.mediaItemCount, exo.currentMediaItemIndex)
        resumeStore.saveQueue(savedWindow.mapNotNull { exo.getMediaItemAt(it).toResumeItem() })
    }

    private fun saveProgress(exo: ExoPlayer) {
        val item = exo.currentMediaItem ?: return
        if (exo.currentMediaItemIndex !in savedWindow) saveQueue(exo)
        resumeStore.saveProgress(
            index = exo.currentMediaItemIndex - savedWindow.first,
            itemId = item.mediaId,
            positionMs = exo.currentPosition,
            shuffle = exo.shuffleModeEnabled,
            repeatMode = exo.repeatMode,
        )
    }

    private fun MediaItem.toResumeItem(): ResumeItem? {
        val uri = localConfiguration?.uri?.toString() ?: return null
        val extras = mediaMetadata.extras
        return ResumeItem(
            id = mediaId,
            uri = uri,
            title = mediaMetadata.title?.toString().orEmpty(),
            artist = mediaMetadata.artist?.toString().orEmpty(),
            album = mediaMetadata.albumTitle?.toString().orEmpty(),
            codec = extras?.getString(EXTRA_CODEC).orEmpty(),
            coverUri = extras?.getString(EXTRA_COVER_URI),
            durationMs = extras?.getLong(EXTRA_DURATION_MS) ?: 0L,
        )
    }

    private fun ResumeItem.toMediaItem(): MediaItem =
        buildMediaItem(id, uri, title, artist, album, codec, durationMs, coverUri)

    // ---------------------------------------------------------------- Widget y notificación

    /** Notificación mínima; Media3 la reemplaza por la del reproductor apenas arranca el audio. */
    @OptIn(UnstableApi::class)
    private fun showStartingNotification() {
        val channelId = DefaultMediaNotificationProvider.DEFAULT_CHANNEL_ID
        getSystemService(NotificationManager::class.java)?.let { nm ->
            if (nm.getNotificationChannel(channelId) == null) {
                nm.createNotificationChannel(
                    NotificationChannel(
                        channelId,
                        getString(R.string.playback_channel_name),
                        NotificationManager.IMPORTANCE_LOW,
                    )
                )
            }
        }
        val notification = NotificationCompat.Builder(this, channelId)
            .setSmallIcon(R.drawable.ic_widget_play)
            .setContentTitle(getString(R.string.app_name))
            .setSilent(true)
            .build()
        runCatching {
            ServiceCompat.startForeground(
                this,
                DefaultMediaNotificationProvider.DEFAULT_NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
            )
        }
    }

    private fun pushWidgetUpdate(
        exo: ExoPlayer,
        progressOnly: Boolean = false,
        stopped: Boolean = false,
    ) {
        val item = exo.currentMediaItem
        val meta = item?.mediaMetadata
        val extras: Bundle? = meta?.extras
        val tid = item?.mediaId?.toLongOrNull()
        // Leer los me gusta implica abrir todo el estado guardado: solo cuando algo cambió
        if (!progressOnly) currentLiked = tid != null && tid in store.load().likedTrackIds
        val snap = if (item == null) {
            WidgetTrackSnapshot()
        } else {
            WidgetTrackSnapshot(
                trackId = tid,
                title = meta?.title?.toString().orEmpty().ifBlank { "Sin título" },
                artist = meta?.artist?.toString().orEmpty().ifBlank { "Artista desconocido" },
                codec = extras?.getString(EXTRA_CODEC).orEmpty(),
                coverUri = extras?.getString(EXTRA_COVER_URI) ?: meta?.artworkUri?.toString(),
                isPlaying = exo.isPlaying && !stopped,
                liked = currentLiked,
                positionMs = exo.currentPosition.coerceAtLeast(0L),
                durationMs = exo.duration.takeIf { it > 0L } ?: extras?.getLong(EXTRA_DURATION_MS) ?: 0L,
                hasTrack = true,
            )
        }
        PlayAnyWidgetProvider.updateAllWidgets(applicationContext, snap, persist = !progressOnly)
    }
}
