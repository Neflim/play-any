package com.neflim.playany

import android.app.Application
import android.content.Intent
import android.content.ComponentName
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Bundle
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.palette.graphics.Palette
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import com.neflim.playany.data.CanvasVideoIndex
import com.neflim.playany.data.LibraryScanner
import com.neflim.playany.data.PersistedUserState
import com.neflim.playany.data.UpdateChecker
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.model.AndroidPalette
import com.neflim.playany.model.AndroidUiLayout
import com.neflim.playany.model.CanvasClip
import com.neflim.playany.model.DetectedMusicFolder
import com.neflim.playany.model.EqPreset
import com.neflim.playany.model.PlaybackUiState
import com.neflim.playany.model.Playlist
import com.neflim.playany.model.RepeatModeOption
import com.neflim.playany.model.Track
import com.neflim.playany.model.UpdateCheckInfo
import com.neflim.playany.player.AudioEffectBridge
import com.neflim.playany.player.PlayAnyPlaybackService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.UUID

class PlayAnyViewModel(application: Application) : AndroidViewModel(application) {
    private val store = UserStateStore(application)

    private val _userState = MutableStateFlow(store.load())
    val userState: StateFlow<PersistedUserState> = _userState.asStateFlow()

    private val _tracks = MutableStateFlow<List<Track>>(emptyList())
    val tracks: StateFlow<List<Track>> = _tracks.asStateFlow()

    private val _detectedFolders = MutableStateFlow<List<DetectedMusicFolder>>(emptyList())
    val detectedFolders: StateFlow<List<DetectedMusicFolder>> = _detectedFolders.asStateFlow()

    private val _playback = MutableStateFlow(PlaybackUiState())
    val playback: StateFlow<PlaybackUiState> = _playback.asStateFlow()

    private val _adaptiveColor = MutableStateFlow(0xFF1ED760L)
    val adaptiveColor: StateFlow<Long> = _adaptiveColor.asStateFlow()

    private val _isScanning = MutableStateFlow(false)
    val isScanning: StateFlow<Boolean> = _isScanning.asStateFlow()

    private val _updateInfo = MutableStateFlow<UpdateCheckInfo?>(null)
    val updateInfo: StateFlow<UpdateCheckInfo?> = _updateInfo.asStateFlow()

    private val _checkingUpdates = MutableStateFlow(false)
    val checkingUpdates: StateFlow<Boolean> = _checkingUpdates.asStateFlow()

    private val _updateDownloadProgress = MutableStateFlow<Int?>(null)
    val updateDownloadProgress: StateFlow<Int?> = _updateDownloadProgress.asStateFlow()

    private var canvasVideos: CanvasVideoIndex? = null
    private var cachedApkFile: File? = null
    private var cachedApkVersion: String? = null

    private val _toastMessage = MutableStateFlow<String?>(null)
    val toastMessage: StateFlow<String?> = _toastMessage.asStateFlow()

    private var controllerFuture: ListenableFuture<MediaController>? = null
    private var controller: MediaController? = null
    private var lastExtractedCoverUri: String? = null
    private val coverAccentCache = LinkedHashMap<String, Long>(64, 0.75f, true)

    init {
        AudioEffectBridge.updateEq(_userState.value.eqEnabled, _userState.value.eqPreset)
        connectMediaController()
        startPositionTicker()
        viewModelScope.launch {
            UserStateStore.externalLikes.collect { (trackId, liked) -> applyExternalLike(trackId, liked) }
        }
        viewModelScope.launch {
            delay(3000L)
            checkUpdates(silent = true)
        }
    }

    private fun connectMediaController() {
        val ctx = getApplication<Application>()
        val token = SessionToken(ctx, ComponentName(ctx, PlayAnyPlaybackService::class.java))
        val future = MediaController.Builder(ctx, token).buildAsync()
        controllerFuture = future
        future.addListener({
            val mc = runCatching { future.get() }.getOrNull() ?: return@addListener
            controller = mc
            mc.addListener(object : Player.Listener {
                override fun onIsPlayingChanged(isPlaying: Boolean) = syncFromController(mc)
                override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                    syncFromController(mc)
                    mediaItem?.mediaId?.toLongOrNull()?.let { recordPlay(it) }
                }
                override fun onPlaybackStateChanged(playbackState: Int) = syncFromController(mc)
                override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) = syncFromController(mc)
                override fun onRepeatModeChanged(repeatMode: Int) = syncFromController(mc)
            })
            syncFromController(mc)
        }, MoreExecutors.directExecutor())
    }

    private fun startPositionTicker() {
        viewModelScope.launch {
            while (isActive) {
                val mc = controller
                if (mc != null && mc.isPlaying && mc.mediaItemCount > 0) {
                    val pos = mc.currentPosition.coerceAtLeast(0L)
                    val dur = mc.duration.takeIf { it > 0L }
                        ?: currentTrack()?.durationMs
                        ?: 0L
                    _playback.update {
                        if (it.positionMs != pos || it.durationMs != dur || !it.isPlaying) {
                            it.copy(positionMs = pos, durationMs = dur, isPlaying = true)
                        } else {
                            it
                        }
                    }
                    delay(140L)
                } else {
                    // Low-power idle sleep when paused (6x fewer wakeups!)
                    delay(750L)
                }
            }
        }
    }

    private fun syncFromController(mc: MediaController) {
        val curId = mc.currentMediaItem?.mediaId?.toLongOrNull()
        val queueIds = (0 until mc.mediaItemCount).mapNotNull { idx ->
            mc.getMediaItemAt(idx).mediaId.toLongOrNull()
        }
        val rep = when (mc.repeatMode) {
            Player.REPEAT_MODE_ONE -> RepeatModeOption.ONE
            Player.REPEAT_MODE_ALL -> RepeatModeOption.ALL
            else -> RepeatModeOption.OFF
        }
        val dur = mc.duration.takeIf { it > 0L }
            ?: _tracks.value.firstOrNull { it.id == curId }?.durationMs
            ?: 0L

        _playback.value = PlaybackUiState(
            currentTrackId = curId,
            isPlaying = mc.isPlaying,
            positionMs = mc.currentPosition.coerceAtLeast(0L),
            durationMs = dur,
            shuffleEnabled = mc.shuffleModeEnabled,
            repeatMode = rep,
            queueTrackIds = queueIds,
            queueIndex = mc.currentMediaItemIndex,
        )

        val coverUri = _tracks.value.firstOrNull { it.id == curId }?.effectiveCoverUri
        if (coverUri != lastExtractedCoverUri) {
            lastExtractedCoverUri = coverUri
            extractCoverAccent(coverUri)
        }
    }

    fun scanLibrary(triggerSystemRescan: Boolean = false) {
        val ctx = getApplication<Application>()
        val st = _userState.value
        _isScanning.value = true
        if (triggerSystemRescan) {
            LibraryScanner.triggerMediaRescan(
                context = ctx,
                selectedFolders = st.musicFolders,
                includeSubfolders = st.includeSubfolders,
            ) {
                viewModelScope.launch {
                    loadTracksFromStore()
                    showToast("Biblioteca actualizada")
                }
            }
        } else {
            viewModelScope.launch { loadTracksFromStore() }
        }
    }

    private suspend fun loadTracksFromStore() {
        val scan = LibraryScanner.scanDeviceTracks(getApplication(), _userState.value)
        _tracks.value = scan.tracks.map { withCanvas(it) }
        _detectedFolders.value = scan.detectedFolders
        _isScanning.value = false
        val curId = _playback.value.currentTrackId
        if (curId != null) {
            extractCoverAccent(scan.tracks.firstOrNull { it.id == curId }?.effectiveCoverUri)
        }
        // La música aparece enseguida; los videos se suman cuando termina de leer su carpeta
        refreshCanvasVideos()
    }

    private suspend fun refreshCanvasVideos() {
        val folder = _userState.value.canvasFolderUri
        val index = folder?.let { CanvasVideoIndex.fromFolder(getApplication(), it) }
        if (_userState.value.canvasFolderUri != folder) return
        canvasVideos = index
        _tracks.update { list -> list.map { withCanvas(it) } }
    }

    /** Un video elegido a mano le gana al que se detecta solo, igual que en la PC. */
    private fun withCanvas(track: Track): Track {
        val st = _userState.value
        val manual = st.customTrackCanvases[track.id]
        val auto = if (manual == null && track.id !in st.disabledAutoCanvasIds) {
            canvasVideos?.match(track.fileStem, track.artist, track.title)
        } else {
            null
        }
        return track.copy(
            canvasUri = manual ?: auto,
            canvasIsAuto = auto != null,
            canvasClip = st.canvasClips[track.id],
        )
    }

    fun setCanvasFolder(uri: Uri?) {
        val resolver = getApplication<Application>().contentResolver
        val previous = _userState.value.canvasFolderUri
        if (previous != null && previous != uri?.toString()) {
            runCatching {
                resolver.releasePersistableUriPermission(Uri.parse(previous), Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }
        if (uri != null) {
            runCatching { resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        // Elegir la carpeta de nuevo recupera los videos que se habían quitado
        updateUserState { it.copy(canvasFolderUri = uri?.toString(), disabledAutoCanvasIds = emptySet()) }
        viewModelScope.launch {
            refreshCanvasVideos()
            val count = _tracks.value.count { it.canvasIsAuto }
            showToast(
                when {
                    uri == null -> "Carpeta de videos quitada"
                    count == 1 -> "1 canción quedó con video"
                    count > 1 -> "$count canciones quedaron con video"
                    else -> "Ningún video coincide con tus canciones"
                }
            )
        }
    }

    fun setTrackCanvasClip(trackId: Long, clip: CanvasClip?) {
        updateUserState { st ->
            st.copy(canvasClips = if (clip == null) st.canvasClips - trackId else st.canvasClips + (trackId to clip))
        }
        _tracks.update { list -> list.map { if (it.id == trackId) withCanvas(it) else it } }
        showToast(if (clip == null) "Se repite el video completo" else "Parte del video guardada")
    }

    fun addMusicFolderFromTreeUri(uri: Uri) {
        val rel = LibraryScanner.treeUriToRelativePath(uri)
        if (rel == null) {
            showToast("Elegí una carpeta específica (por ejemplo Music o Download/Musica)")
            return
        }
        addMusicFolder(rel)
    }

    fun addMusicFolder(relativePath: String) {
        val norm = UserStateStore.normalizeFolderPath(relativePath)
        if (norm.isEmpty()) return
        val existing = _userState.value.musicFolders
        if (existing.any { it.equals(norm, ignoreCase = true) }) {
            showToast("La carpeta ${norm.trimEnd('/')} ya está agregada")
            return
        }
        updateUserState { it.copy(musicFolders = it.musicFolders + norm) }
        showToast("Carpeta agregada: ${norm.trimEnd('/')}")
        scanLibrary(triggerSystemRescan = true)
    }

    fun removeMusicFolder(relativePath: String) {
        val norm = UserStateStore.normalizeFolderPath(relativePath)
        updateUserState { st ->
            st.copy(musicFolders = st.musicFolders.filterNot { it.equals(norm, ignoreCase = true) })
        }
        showToast("Carpeta quitada: ${norm.trimEnd('/')}")
        scanLibrary(triggerSystemRescan = false)
    }

    fun setIncludeSubfolders(enabled: Boolean) {
        updateUserState { it.copy(includeSubfolders = enabled) }
        scanLibrary(triggerSystemRescan = false)
    }

    fun setExcludeVoiceAndSystemAudio(enabled: Boolean) {
        updateUserState { it.copy(excludeVoiceAndSystemAudio = enabled) }
        scanLibrary(triggerSystemRescan = false)
    }

    fun currentTrack(): Track? {
        val id = _playback.value.currentTrackId ?: return null
        return _tracks.value.firstOrNull { it.id == id }
    }

    fun playTrack(trackId: Long, queueTracks: List<Track>? = null) {
        val mc = controller ?: return
        val sourceList = queueTracks?.takeIf { it.isNotEmpty() } ?: _tracks.value
        val startIdx = sourceList.indexOfFirst { it.id == trackId }.coerceAtLeast(0)
        if (sourceList.isEmpty()) return

        val mediaItems = sourceList.map { it.toMediaItem() }
        mc.setMediaItems(mediaItems, startIdx, 0L)
        mc.prepare()
        mc.play()
        recordPlay(trackId)
        syncFromController(mc)
    }

    fun togglePlayPause() {
        val mc = controller ?: return
        if (mc.mediaItemCount == 0 && _tracks.value.isNotEmpty()) {
            playTrack(_tracks.value.first().id, _tracks.value)
            return
        }
        if (mc.isPlaying) mc.pause() else mc.prepareIfIdleAndPlay()
        syncFromController(mc)
    }

    fun nextTrack() {
        val mc = controller ?: return
        if (mc.hasNextMediaItem()) {
            mc.seekToNextMediaItem()
            mc.prepareIfIdleAndPlay()
            syncFromController(mc)
        }
    }

    fun prevTrack() {
        val mc = controller ?: return
        if (mc.currentPosition > 3500L) {
            mc.seekTo(0L)
        } else if (mc.hasPreviousMediaItem()) {
            mc.seekToPreviousMediaItem()
        }
        mc.prepareIfIdleAndPlay()
        syncFromController(mc)
    }

    fun seekTo(positionMs: Long) {
        val mc = controller ?: return
        val dur = _playback.value.durationMs.coerceAtLeast(0L)
        val clamped = if (dur > 0L) positionMs.coerceIn(0L, dur) else positionMs.coerceAtLeast(0L)
        mc.seekTo(clamped)
        _playback.update { it.copy(positionMs = clamped) }
    }

    fun toggleShuffle() {
        val mc = controller ?: return
        mc.shuffleModeEnabled = !mc.shuffleModeEnabled
        syncFromController(mc)
    }

    fun cycleRepeat() {
        val mc = controller ?: return
        mc.repeatMode = when (mc.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
        syncFromController(mc)
    }

    fun jumpToQueueIndex(index: Int) {
        val mc = controller ?: return
        if (index in 0 until mc.mediaItemCount) {
            mc.seekTo(index, 0L)
            mc.prepareIfIdleAndPlay()
            syncFromController(mc)
        }
    }

    fun setUiLayout(layout: AndroidUiLayout) {
        updateUserState { it.copy(uiLayout = layout) }
        showToast("Diseño: ${layout.displayName}")
    }

    fun setUiPalette(palette: AndroidPalette) {
        updateUserState { it.copy(uiPalette = palette) }
        showToast("Paleta: ${palette.displayName}")
    }

    fun updateEq(enabled: Boolean, preset: EqPreset) {
        AudioEffectBridge.updateEq(enabled, preset)
        updateUserState { it.copy(eqEnabled = enabled, eqPreset = preset) }
    }

    /** La última cola se recupera sin preparar, así que el primer Play tiene que prepararla. */
    private fun MediaController.prepareIfIdleAndPlay() {
        if (playbackState == Player.STATE_IDLE) prepare()
        play()
    }

    private fun applyExternalLike(trackId: Long, liked: Boolean) {
        _userState.update { st ->
            st.copy(likedTrackIds = if (liked) st.likedTrackIds + trackId else st.likedTrackIds - trackId)
        }
        _tracks.update { list ->
            list.map { if (it.id == trackId) it.copy(liked = liked) else it }
        }
    }

    fun toggleLike(trackId: Long) {
        val wasLiked = trackId in _userState.value.likedTrackIds
        updateUserState { st ->
            val next = st.likedTrackIds.toMutableSet()
            if (wasLiked) next.remove(trackId) else next.add(trackId)
            st.copy(likedTrackIds = next)
        }
        _tracks.update { list ->
            list.map { if (it.id == trackId) it.copy(liked = !wasLiked) else it }
        }
        PlayAnyPlaybackService.running?.refreshWidget()
        showToast(if (wasLiked) "Quitada de Tus Me Gusta" else "Agregada a Tus Me Gusta")
    }

    fun createPlaylist(name: String, initialTrackIds: List<Long> = emptyList()) {
        val clean = name.trim()
        if (clean.isEmpty()) return
        val pl = Playlist(
            id = UUID.randomUUID().toString(),
            name = clean,
            trackIds = initialTrackIds.distinct(),
        )
        updateUserState { it.copy(playlists = listOf(pl) + it.playlists) }
        showToast("Playlist \"$clean\" creada")
    }

    fun deletePlaylist(playlistId: String) {
        updateUserState { st -> st.copy(playlists = st.playlists.filterNot { it.id == playlistId }) }
        showToast("Playlist eliminada")
    }

    fun addTracksToPlaylist(playlistId: String, trackIds: List<Long>) {
        if (trackIds.isEmpty()) return
        var plName = "playlist"
        updateUserState { st ->
            st.copy(
                playlists = st.playlists.map { pl ->
                    if (pl.id == playlistId) {
                        plName = pl.name
                        pl.copy(trackIds = (pl.trackIds + trackIds).distinct())
                    } else {
                        pl
                    }
                }
            )
        }
        showToast(
            if (trackIds.size == 1) "Añadida a \"$plName\""
            else "${trackIds.size} temas añadidos a \"$plName\""
        )
    }

    fun removeTrackFromPlaylist(playlistId: String, trackId: Long) {
        updateUserState { st ->
            st.copy(
                playlists = st.playlists.map { pl ->
                    if (pl.id == playlistId) pl.copy(trackIds = pl.trackIds.filterNot { it == trackId })
                    else pl
                }
            )
        }
    }

    fun setPlaylistCover(playlistId: String, uri: Uri?) {
        val uriStr = uri?.toString()
        updateUserState { st ->
            st.copy(
                playlists = st.playlists.map { pl ->
                    if (pl.id == playlistId) pl.copy(customCoverUri = uriStr) else pl
                }
            )
        }
        showToast("Portada de playlist actualizada")
    }

    fun setTrackCover(trackId: Long, uri: Uri?) {
        updateUserState { st ->
            val next = st.customTrackCovers.toMutableMap()
            if (uri == null) next.remove(trackId) else next[trackId] = uri.toString()
            st.copy(customTrackCovers = next)
        }
        _tracks.update { list ->
            list.map { if (it.id == trackId) it.copy(customCoverUri = uri?.toString()) else it }
        }
        showToast(if (uri == null) "Portada original restaurada" else "Portada personalizada guardada")
    }

    fun setTrackCanvas(trackId: Long, uri: Uri?) {
        updateUserState { st ->
            val next = st.customTrackCanvases.toMutableMap()
            if (uri == null) next.remove(trackId) else next[trackId] = uri.toString()
            st.copy(
                customTrackCanvases = next,
                canvasClips = st.canvasClips - trackId,
                disabledAutoCanvasIds = if (uri == null) st.disabledAutoCanvasIds + trackId
                else st.disabledAutoCanvasIds - trackId,
            )
        }
        _tracks.update { list ->
            list.map { if (it.id == trackId) withCanvas(it) else it }
        }
        showToast(if (uri == null) "Video quitado de la canción" else "Video agregado a la canción")
    }

    fun checkUpdates(silent: Boolean = false) {
        if (_checkingUpdates.value) return
        _checkingUpdates.value = true
        viewModelScope.launch {
            val res = UpdateChecker.checkLatestRelease()
            _checkingUpdates.value = false
            res.onSuccess { info ->
                _updateInfo.value = info
                if (info.updateAvailable) {
                    showToast("¡Nueva versión disponible: Play Any v${info.latestVersion}!")
                } else if (!silent) {
                    showToast("Play Any ya está actualizada (v${info.currentVersion})")
                }
            }.onFailure { err ->
                if (!silent) {
                    showToast("No se pudo comprobar: ${err.message ?: "sin conexión"}")
                }
            }
        }
    }

    fun downloadAndInstallUpdate() {
        val info = _updateInfo.value ?: return
        val apkUrl = info.apkDownloadUrl ?: return
        if (_updateDownloadProgress.value != null) return

        val ctx = getApplication<Application>()
        val existing = cachedApkFile
        if (existing != null && existing.isFile && cachedApkVersion == info.latestVersion) {
            val launched = UpdateChecker.launchApkInstaller(ctx, existing)
            if (!launched) {
                showToast("Activá 'Permitir desde esta fuente' y tocá Actualizar de nuevo")
            }
            return
        }

        _updateDownloadProgress.value = 1
        viewModelScope.launch {
            val res = UpdateChecker.downloadApkToCache(ctx, apkUrl) { pct ->
                _updateDownloadProgress.value = pct
            }
            _updateDownloadProgress.value = null
            res.onSuccess { file ->
                cachedApkFile = file
                cachedApkVersion = info.latestVersion
                val launched = UpdateChecker.launchApkInstaller(ctx, file)
                if (!launched) {
                    showToast("Activá 'Permitir desde esta fuente' y tocá Actualizar de nuevo")
                }
            }.onFailure { err ->
                showToast("Error descargando actualización: ${err.message ?: "fallo de red"}")
            }
        }
    }

    fun clearToast() {
        _toastMessage.value = null
    }

    private fun showToast(msg: String) {
        _toastMessage.value = msg
    }

    private fun recordPlay(trackId: Long) {
        val now = System.currentTimeMillis()
        updateUserState { st ->
            val counts = st.playCounts.toMutableMap()
            counts[trackId] = (counts[trackId] ?: 0) + 1
            val last = st.lastPlayedMs.toMutableMap()
            last[trackId] = now
            st.copy(playCounts = counts, lastPlayedMs = last)
        }
        _tracks.update { list ->
            list.map {
                if (it.id == trackId) it.copy(playCount = it.playCount + 1, lastPlayedMs = now)
                else it
            }
        }
    }

    private fun updateUserState(transform: (PersistedUserState) -> PersistedUserState) {
        val next = transform(_userState.value)
        _userState.value = next
        store.save(next)
    }

    private fun extractCoverAccent(coverUri: String?) {
        if (coverUri.isNullOrBlank()) {
            _adaptiveColor.value = 0xFF1ED760L
            return
        }
        synchronized(coverAccentCache) {
            coverAccentCache[coverUri]
        }?.let { cached ->
            _adaptiveColor.value = cached
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            val bmp = loadScaledBitmap(coverUri) ?: return@launch
            val palette = Palette.from(bmp).generate()
            bmp.recycle()
            val picked = palette.getVibrantColor(
                palette.getLightVibrantColor(
                    palette.getDominantColor(0xFF1ED760.toInt())
                )
            )
            // Keep monochrome covers (e.g. B&W albums) sleek pearl silver rather than muddy gray
            val hsv = FloatArray(3)
            android.graphics.Color.colorToHSV(picked, hsv)
            val finalInt = if (hsv[1] < 0.10f) {
                0xFFD4D4D8.toInt()
            } else {
                hsv[1] = hsv[1].coerceIn(0.56f, 0.90f)
                hsv[2] = hsv[2].coerceIn(0.68f, 0.92f)
                android.graphics.Color.HSVToColor(hsv)
            }
            val argb = finalInt.toLong() and 0xFFFFFFFFL
            synchronized(coverAccentCache) {
                if (coverAccentCache.size >= 64) {
                    val oldest = coverAccentCache.entries.firstOrNull()?.key
                    if (oldest != null) coverAccentCache.remove(oldest)
                }
                coverAccentCache[coverUri] = argb
            }
            withContext(Dispatchers.Main) {
                _adaptiveColor.value = argb
            }
        }
    }

    private fun loadScaledBitmap(uriString: String): Bitmap? = runCatching {
        val resolver = getApplication<Application>().contentResolver
        val opts = BitmapFactory.Options().apply { inSampleSize = 4 }
        resolver.openInputStream(Uri.parse(uriString))?.use { stream ->
            BitmapFactory.decodeStream(stream, null, opts)
        }
    }.getOrNull()

    private fun Track.toMediaItem(): MediaItem {
        val extras = Bundle().apply {
            putString(PlayAnyPlaybackService.EXTRA_CODEC, codec)
            putLong(PlayAnyPlaybackService.EXTRA_DURATION_MS, durationMs)
            effectiveCoverUri?.let { putString(PlayAnyPlaybackService.EXTRA_COVER_URI, it) }
        }
        val meta = MediaMetadata.Builder()
            .setTitle(title)
            .setArtist(artist)
            .setAlbumTitle(album)
            .setArtworkUri(effectiveCoverUri?.let { Uri.parse(it) })
            .setExtras(extras)
            .build()
        return MediaItem.Builder()
            .setMediaId(id.toString())
            .setUri(Uri.parse(contentUri))
            .setMediaMetadata(meta)
            .build()
    }

    override fun onCleared() {
        controllerFuture?.let { MediaController.releaseFuture(it) }
        super.onCleared()
    }
}
