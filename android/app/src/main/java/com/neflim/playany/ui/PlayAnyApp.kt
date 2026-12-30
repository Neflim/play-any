package com.neflim.playany.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.ContentCut
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.VideoLibrary
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.neflim.playany.PlayAnyViewModel
import com.neflim.playany.model.AndroidUiLayout
import com.neflim.playany.model.Track
import com.neflim.playany.ui.components.CanvasClipSheet
import com.neflim.playany.ui.components.CodecBadge
import com.neflim.playany.ui.components.TrackArtwork
import com.neflim.playany.ui.screens.ArtistsScreen
import com.neflim.playany.ui.screens.FullscreenNowPlayingScreen
import com.neflim.playany.ui.screens.HomeScreen
import com.neflim.playany.ui.screens.PermissionEmptyState
import com.neflim.playany.ui.screens.PlaylistsScreen
import com.neflim.playany.ui.screens.SettingsScreen
import com.neflim.playany.ui.screens.SongsScreen
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import com.neflim.playany.ui.theme.PlayAnyTheme

private enum class NavTab(val label: String, val icon: ImageVector) {
    HOME("Inicio", Icons.Rounded.Home),
    SONGS("Canciones", Icons.Rounded.MusicNote),
    ARTISTS("Artistas", Icons.Rounded.Person),
    PLAYLISTS("Playlists", Icons.Rounded.LibraryMusic),
    SETTINGS("Config", Icons.Rounded.Settings),
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlayAnyApp(
    viewModel: PlayAnyViewModel,
    openPlayerTrigger: Int = 0,
) {
    val context = LocalContext.current
    val userState by viewModel.userState.collectAsState()
    val tracks by viewModel.tracks.collectAsState()
    val detectedFolders by viewModel.detectedFolders.collectAsState()
    val playback by viewModel.playback.collectAsState()
    val adaptiveColor by viewModel.adaptiveColor.collectAsState()
    val isScanning by viewModel.isScanning.collectAsState()
    val updateInfo by viewModel.updateInfo.collectAsState()
    val checkingUpdates by viewModel.checkingUpdates.collectAsState()
    val updateDownloadProgress by viewModel.updateDownloadProgress.collectAsState()
    val toastMsg by viewModel.toastMessage.collectAsState()

    val audioPermission = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        Manifest.permission.READ_MEDIA_AUDIO
    } else {
        Manifest.permission.READ_EXTERNAL_STORAGE
    }

    var hasAudioPermission by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, audioPermission) == PackageManager.PERMISSION_GRANTED
        )
    }

    val permLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { grants ->
        hasAudioPermission = grants[audioPermission] == true
        if (hasAudioPermission) {
            viewModel.scanLibrary(triggerSystemRescan = true)
        }
    }

    LaunchedEffect(hasAudioPermission) {
        if (hasAudioPermission) {
            viewModel.scanLibrary(triggerSystemRescan = false)
        }
    }

    var activeTab by remember { mutableStateOf(NavTab.HOME) }
    var selectedArtist by remember { mutableStateOf<String?>(null) }
    var selectedPlaylistId by remember { mutableStateOf<String?>(null) }
    var nowPlayingOpen by remember { mutableStateOf(openPlayerTrigger > 0) }
    LaunchedEffect(openPlayerTrigger) {
        if (openPlayerTrigger > 0) nowPlayingOpen = true
    }
    var menuTrack by remember { mutableStateOf<Track?>(null) }
    var playlistPickerTrackIds by remember { mutableStateOf<List<Long>?>(null) }
    var showCreatePlaylistDialog by remember { mutableStateOf(false) }
    var showQueueSheet by remember { mutableStateOf(false) }

    // Media Pickers (Custom covers & Looping Canvas Videos!)
    var pendingCoverPlaylistId by remember { mutableStateOf<String?>(null) }
    var pendingCoverTrackId by remember { mutableStateOf<Long?>(null) }
    var clipEditorTrackId by remember { mutableStateOf<Long?>(null) }
    var pendingCanvasTrackId by remember { mutableStateOf<Long?>(null) }

    val imagePicker = rememberLauncherForActivityResult(
        ActivityResultContracts.PickVisualMedia()
    ) { uri: Uri? ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
            pendingCoverPlaylistId?.let { viewModel.setPlaylistCover(it, uri) }
            pendingCoverTrackId?.let { viewModel.setTrackCover(it, uri) }
        }
        pendingCoverPlaylistId = null
        pendingCoverTrackId = null
    }

    val folderPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri != null) {
            viewModel.addMusicFolderFromTreeUri(uri)
        }
    }

    val canvasFolderPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri != null) viewModel.setCanvasFolder(uri)
    }

    val videoPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
            pendingCanvasTrackId?.let {
                viewModel.setTrackCanvas(it, uri)
                clipEditorTrackId = it
            }
        }
        pendingCanvasTrackId = null
    }

    val snackbarHostState = remember { SnackbarHostState() }
    LaunchedEffect(toastMsg) {
        if (!toastMsg.isNullOrBlank()) {
            snackbarHostState.showSnackbar(toastMsg!!)
            viewModel.clearToast()
        }
    }

    val currentTrack = remember(tracks, playback.currentTrackId) {
        tracks.firstOrNull { it.id == playback.currentTrackId }
    }

    BackHandler(enabled = nowPlayingOpen || selectedArtist != null || selectedPlaylistId != null) {
        when {
            nowPlayingOpen -> nowPlayingOpen = false
            selectedArtist != null -> selectedArtist = null
            selectedPlaylistId != null -> selectedPlaylistId = null
        }
    }

    PlayAnyTheme(
        palette = userState.uiPalette,
        adaptiveColorArgb = adaptiveColor,
    ) {
        val colors = LocalPlayAnyColors.current
        val layout = userState.uiLayout

        val onPlayTrackAndMaybeOpen: (Track, List<Track>) -> Unit = { track, list ->
            viewModel.playTrack(track.id, list)
            // In Vinilo Retro mode, picking a song opens the big spinning Vinyl player automatically!
            if (layout == AndroidUiLayout.VINYL_RETRO) {
                nowPlayingOpen = true
            }
        }

        val rootBgModifier = if (layout == AndroidUiLayout.FLOATING_ISLAND) {
            Modifier.background(
                Brush.verticalGradient(
                    listOf(
                        colors.ambient.copy(alpha = 0.24f),
                        colors.bgRoot,
                        colors.bgRoot,
                    )
                )
            )
        } else {
            Modifier.background(colors.bgRoot)
        }

        val isDockedBottomLayout =
            layout != AndroidUiLayout.FLOATING_ISLAND && layout != AndroidUiLayout.APPLE_MINIMAL
        val navBarBottomDp = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
        var floatingDockHeightPx by remember(layout) { mutableIntStateOf(0) }
        val measuredFloatingDockDp = with(LocalDensity.current) { floatingDockHeightPx.toDp() }
        val floatingBottomReserve = if (isDockedBottomLayout) {
            12.dp
        } else {
            val fallbackDock = when (layout) {
                AndroidUiLayout.APPLE_MINIMAL -> if (currentTrack != null) 88.dp else 0.dp
                else -> if (currentTrack != null) 156.dp else 76.dp
            } + navBarBottomDp
            maxOf(measuredFloatingDockDp, fallbackDock) + 12.dp
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .then(rootBgModifier),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .imePadding(),
            ) {
                // Layout 4: APPLE_MINIMAL puts clean pill navigation at the TOP (no bottom nav!)
                if (layout == AndroidUiLayout.APPLE_MINIMAL) {
                    TopPillNavigationBar(
                        activeTab = activeTab,
                        onSelectTab = {
                            activeTab = it
                            selectedArtist = null
                            selectedPlaylistId = null
                        },
                    )
                }

                val contentPad = PaddingValues(bottom = floatingBottomReserve)

                Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    if (!hasAudioPermission || (tracks.isEmpty() && activeTab != NavTab.SETTINGS)) {
                        PermissionEmptyState(
                            hasPermission = hasAudioPermission,
                            isScanning = isScanning,
                            selectedFolders = userState.musicFolders,
                            detectedFolders = detectedFolders,
                            onRequestPermission = {
                                val perms = buildList {
                                    add(audioPermission)
                                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                        add(Manifest.permission.POST_NOTIFICATIONS)
                                    }
                                }.toTypedArray()
                                permLauncher.launch(perms)
                            },
                            onPickFolder = { folderPicker.launch(null) },
                            onAddDetectedFolder = { viewModel.addMusicFolder(it) },
                            onRescan = { viewModel.scanLibrary(triggerSystemRescan = true) },
                            bottomPadding = contentPad,
                        )
                    } else {
                        when (activeTab) {
                            NavTab.HOME -> HomeScreen(
                                tracks = tracks,
                                playlists = userState.playlists,
                                currentTrackId = playback.currentTrackId,
                                isPlaying = playback.isPlaying,
                                onPlayTrack = onPlayTrackAndMaybeOpen,
                                onOpenArtist = { artist ->
                                    selectedArtist = artist
                                    activeTab = NavTab.ARTISTS
                                },
                                onOpenPlaylist = { plId ->
                                    selectedPlaylistId = plId
                                    activeTab = NavTab.PLAYLISTS
                                },
                                onOpenAppearance = { activeTab = NavTab.SETTINGS },
                                onPickFolder = { folderPicker.launch(null) },
                                onRescan = { viewModel.scanLibrary(triggerSystemRescan = true) },
                                onOpenTrackMenu = { menuTrack = it },
                                bottomPadding = contentPad,
                            )
                            NavTab.SONGS -> SongsScreen(
                                tracks = tracks,
                                currentTrackId = playback.currentTrackId,
                                isPlaying = playback.isPlaying,
                                onPlayTrack = onPlayTrackAndMaybeOpen,
                                onOpenTrackMenu = { menuTrack = it },
                                onBatchAddToPlaylist = { ids -> playlistPickerTrackIds = ids },
                                bottomPadding = contentPad,
                            )
                            NavTab.ARTISTS -> ArtistsScreen(
                                tracks = tracks,
                                selectedArtist = selectedArtist,
                                currentTrackId = playback.currentTrackId,
                                isPlaying = playback.isPlaying,
                                onSelectArtist = { selectedArtist = it },
                                onPlayTrack = onPlayTrackAndMaybeOpen,
                                onOpenTrackMenu = { menuTrack = it },
                                bottomPadding = contentPad,
                            )
                            NavTab.PLAYLISTS -> PlaylistsScreen(
                                tracks = tracks,
                                playlists = userState.playlists,
                                selectedPlaylistId = selectedPlaylistId,
                                currentTrackId = playback.currentTrackId,
                                isPlaying = playback.isPlaying,
                                onSelectPlaylist = { selectedPlaylistId = it },
                                onCreatePlaylist = { showCreatePlaylistDialog = true },
                                onDeletePlaylist = { viewModel.deletePlaylist(it) },
                                onPickPlaylistCover = { plId ->
                                    pendingCoverPlaylistId = plId
                                    imagePicker.launch(
                                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
                                    )
                                },
                                onAddTrackToPlaylist = { plId, tid -> viewModel.addTracksToPlaylist(plId, listOf(tid)) },
                                onRemoveTrackFromPlaylist = { plId, tid -> viewModel.removeTrackFromPlaylist(plId, tid) },
                                onPlayTrack = onPlayTrackAndMaybeOpen,
                                onOpenTrackMenu = { menuTrack = it },
                                bottomPadding = contentPad,
                            )
                            NavTab.SETTINGS -> SettingsScreen(
                                userState = userState,
                                detectedFolders = detectedFolders,
                                trackCount = tracks.size,
                                updateInfo = updateInfo,
                                checkingUpdates = checkingUpdates,
                                updateDownloadProgress = updateDownloadProgress,
                                onSelectLayout = { viewModel.setUiLayout(it) },
                                onSelectPalette = { viewModel.setUiPalette(it) },
                                onUpdateEq = { en, pr -> viewModel.updateEq(en, pr) },
                                onPickFolder = { folderPicker.launch(null) },
                                onAddFolder = { viewModel.addMusicFolder(it) },
                                onRemoveFolder = { viewModel.removeMusicFolder(it) },
                                onToggleSubfolders = { viewModel.setIncludeSubfolders(it) },
                                onToggleExcludeJunk = { viewModel.setExcludeVoiceAndSystemAudio(it) },
                                onRescan = { viewModel.scanLibrary(triggerSystemRescan = true) },
                                onCheckUpdates = { viewModel.checkUpdates(silent = false) },
                                onInstallUpdate = { viewModel.downloadAndInstallUpdate() },
                                tracksWithVideo = tracks.count { it.canvasUri != null },
                                onPickCanvasFolder = { canvasFolderPicker.launch(null) },
                                onRemoveCanvasFolder = { viewModel.setCanvasFolder(null) },
                                bottomPadding = contentPad,
                            )
                        }
                    }
                }

                // Docked layouts (Vinilo Retro & Estudio Clásico): Mini-Player + NavBar live inside the Column
                // so scrollable content physically stops ABOVE Play Any's bar AND Android's 3-button nav bar.
                if (isDockedBottomLayout) {
                    if (currentTrack != null) {
                        MiniNowPlayingBar(
                            track = currentTrack,
                            isPlaying = playback.isPlaying,
                            progress = if (playback.durationMs > 0L) {
                                (playback.positionMs.toFloat() / playback.durationMs.toFloat()).coerceIn(0f, 1f)
                            } else 0f,
                            floating = false,
                            isVinylMode = layout == AndroidUiLayout.VINYL_RETRO,
                            onOpenPlayer = { nowPlayingOpen = true },
                            onTogglePlayPause = { viewModel.togglePlayPause() },
                            onNext = { viewModel.nextTrack() },
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(colors.bgPanel)
                            .navigationBarsPadding(),
                    ) {
                        ClassicBottomNavBar(
                            activeTab = activeTab,
                            onSelectTab = {
                                activeTab = it
                                selectedArtist = null
                                selectedPlaylistId = null
                            },
                        )
                    }
                }
            }

            // Floating layouts (Isla Flotante & Barra Superior): measured dynamically including Android's nav bar
            if (!isDockedBottomLayout) {
                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .onSizeChanged { floatingDockHeightPx = it.height }
                        .background(
                            Brush.verticalGradient(
                                listOf(
                                    Color.Transparent,
                                    colors.bgRoot.copy(alpha = 0.88f),
                                    colors.bgRoot,
                                )
                            )
                        )
                        .navigationBarsPadding(),
                ) {
                    if (currentTrack != null) {
                        MiniNowPlayingBar(
                            track = currentTrack,
                            isPlaying = playback.isPlaying,
                            progress = if (playback.durationMs > 0L) {
                                (playback.positionMs.toFloat() / playback.durationMs.toFloat()).coerceIn(0f, 1f)
                            } else 0f,
                            floating = true,
                            isVinylMode = false,
                            onOpenPlayer = { nowPlayingOpen = true },
                            onTogglePlayPause = { viewModel.togglePlayPause() },
                            onNext = { viewModel.nextTrack() },
                        )
                    }

                    if (layout == AndroidUiLayout.FLOATING_ISLAND) {
                        FloatingCapsuleNavBar(
                            activeTab = activeTab,
                            onSelectTab = {
                                activeTab = it
                                selectedArtist = null
                                selectedPlaylistId = null
                            },
                        )
                    } else {
                        Spacer(Modifier.height(6.dp))
                    }
                }
            }

            // Snackbar toasts (always cleanly above bottom dock + system navigation buttons)
            val snackbarBottom = if (isDockedBottomLayout) {
                (if (currentTrack != null) 154.dp else 86.dp) + navBarBottomDp
            } else {
                floatingBottomReserve
            }
            SnackbarHost(
                hostState = snackbarHostState,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = snackbarBottom),
            )

            // Fullscreen Now Playing / Spinning Vinyl Retro Screen
            AnimatedVisibility(
                visible = nowPlayingOpen && currentTrack != null,
                enter = slideInVertically(initialOffsetY = { it / 2 }) + fadeIn(),
                exit = slideOutVertically(targetOffsetY = { it / 2 }) + fadeOut(),
            ) {
                if (currentTrack != null) {
                    FullscreenNowPlayingScreen(
                        track = currentTrack,
                        playback = playback,
                        startInVinylMode = layout == AndroidUiLayout.VINYL_RETRO,
                        onClose = { nowPlayingOpen = false },
                        onTogglePlayPause = { viewModel.togglePlayPause() },
                        onNext = { viewModel.nextTrack() },
                        onPrev = { viewModel.prevTrack() },
                        onSeek = { viewModel.seekTo(it) },
                        onToggleShuffle = { viewModel.toggleShuffle() },
                        onCycleRepeat = { viewModel.cycleRepeat() },
                        onToggleLike = { viewModel.toggleLike(currentTrack.id) },
                        onAddToPlaylist = { playlistPickerTrackIds = listOf(currentTrack.id) },
                        onOpenQueue = { showQueueSheet = true },
                        onOpenEq = {
                            nowPlayingOpen = false
                            activeTab = NavTab.SETTINGS
                        },
                        onOpenTrackMenu = { menuTrack = currentTrack },
                    )
                }
            }
        }

        // Bottom Sheet: Track Options (Like, Playlist, Custom Cover, Looping Canvas Video)
        menuTrack?.let { t ->
            ModalBottomSheet(
                onDismissRequest = { menuTrack = null },
                containerColor = colors.bgElevated,
                contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .navigationBarsPadding()
                        .padding(horizontal = 20.dp)
                        .padding(bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        TrackArtwork(t.effectiveCoverUri, t.title, Modifier.size(48.dp), RoundedCornerShape(8.dp))
                        Column(Modifier.weight(1f)) {
                            Text(t.title, color = colors.textPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                            Text("${t.artist} · ${t.qualityBadge}", color = colors.textSecondary, fontSize = 12.sp, maxLines = 1)
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    SheetActionRow(
                        icon = if (t.liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                        label = if (t.liked) "Quitar de Tus Me Gusta" else "Agregar a Tus Me Gusta",
                        tint = if (t.liked) colors.accent else colors.textPrimary,
                    ) {
                        viewModel.toggleLike(t.id)
                        menuTrack = null
                    }
                    SheetActionRow(Icons.AutoMirrored.Rounded.PlaylistAdd, "Añadir a una playlist") {
                        playlistPickerTrackIds = listOf(t.id)
                        menuTrack = null
                    }
                    SheetActionRow(Icons.Rounded.Image, "Cambiar portada de la canción") {
                        pendingCoverTrackId = t.id
                        menuTrack = null
                        imagePicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    }
                    SheetActionRow(
                        Icons.Rounded.VideoLibrary,
                        if (t.canvasUri != null) "Cambiar el video de la canción" else "Agregar un video a la canción",
                    ) {
                        pendingCanvasTrackId = t.id
                        menuTrack = null
                        videoPicker.launch(arrayOf("video/*", "image/gif"))
                    }
                    if (t.canvasUri != null) {
                        SheetActionRow(Icons.Rounded.ContentCut, "Elegir qué parte del video se repite") {
                            clipEditorTrackId = t.id
                            menuTrack = null
                        }
                        SheetActionRow(Icons.Rounded.Delete, "Quitar el video", tint = colors.danger) {
                            viewModel.setTrackCanvas(t.id, null)
                            menuTrack = null
                        }
                    }
                }
            }
        }

        clipEditorTrackId?.let { id ->
            tracks.firstOrNull { it.id == id && it.canvasUri != null }?.let { t ->
                CanvasClipSheet(
                    track = t,
                    onSave = {
                        viewModel.setTrackCanvasClip(t.id, it)
                        clipEditorTrackId = null
                    },
                    onDismiss = { clipEditorTrackId = null },
                )
            }
        }

        // Bottom Sheet: Add Single or Multiple Tracks to Playlist
        playlistPickerTrackIds?.let { ids ->
            ModalBottomSheet(
                onDismissRequest = { playlistPickerTrackIds = null },
                containerColor = colors.bgElevated,
                contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .navigationBarsPadding()
                        .padding(horizontal = 20.dp)
                        .padding(bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = if (ids.size == 1) "Añadir canción a playlist" else "Añadir ${ids.size} canciones a playlist",
                        color = colors.textPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.ExtraBold,
                    )
                    SheetActionRow(Icons.Rounded.Add, "Crear nueva playlist con esta selección", tint = colors.accent) {
                        showCreatePlaylistDialog = true
                    }
                    userState.playlists.forEach { pl ->
                        SheetActionRow(Icons.Rounded.LibraryMusic, "${pl.name} (${pl.trackIds.size} temas)") {
                            viewModel.addTracksToPlaylist(pl.id, ids)
                            playlistPickerTrackIds = null
                        }
                    }
                }
            }
        }

        // Bottom Sheet: Live Playback Queue
        if (showQueueSheet) {
            val queueList = remember(playback.queueTrackIds, tracks) {
                playback.queueTrackIds.mapNotNull { id -> tracks.firstOrNull { it.id == id } }
            }
            ModalBottomSheet(
                onDismissRequest = { showQueueSheet = false },
                containerColor = colors.bgElevated,
                contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(horizontal = 16.dp)
                        .padding(bottom = 20.dp),
                ) {
                    Text(
                        "Cola de reproducción (${queueList.size})",
                        color = colors.textPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.ExtraBold,
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
                    )
                    LazyColumn(modifier = Modifier.height(340.dp)) {
                        itemsIndexed(queueList, key = { idx, t -> "${idx}_${t.id}" }) { idx, t ->
                            val isNow = idx == playback.queueIndex
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(if (isNow) colors.accentDim else Color.Transparent)
                                    .clickable {
                                        viewModel.jumpToQueueIndex(idx)
                                        showQueueSheet = false
                                    }
                                    .padding(horizontal = 8.dp, vertical = 7.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                TrackArtwork(t.effectiveCoverUri, t.title, Modifier.size(40.dp), RoundedCornerShape(6.dp))
                                Spacer(Modifier.width(10.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(
                                        t.title,
                                        color = if (isNow) colors.accent else colors.textPrimary,
                                        fontSize = 13.5.sp,
                                        fontWeight = if (isNow) FontWeight.Bold else FontWeight.Medium,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(t.artist, color = colors.textSecondary, fontSize = 11.5.sp, maxLines = 1)
                                }
                                CodecBadge(t.codec)
                            }
                        }
                    }
                }
            }
        }

        // Dialog: Create New Playlist
        if (showCreatePlaylistDialog) {
            var plName by remember { mutableStateOf("") }
            AlertDialog(
                onDismissRequest = { showCreatePlaylistDialog = false },
                containerColor = colors.bgElevated,
                title = { Text("Nueva playlist", fontWeight = FontWeight.Bold) },
                text = {
                    OutlinedTextField(
                        value = plName,
                        onValueChange = { plName = it },
                        placeholder = { Text("Ej: Noche en FLAC, Viaje...") },
                        singleLine = true,
                    )
                },
                confirmButton = {
                    Button(
                        onClick = {
                            if (plName.isNotBlank()) {
                                viewModel.createPlaylist(plName, playlistPickerTrackIds.orEmpty())
                                playlistPickerTrackIds = null
                                showCreatePlaylistDialog = false
                            }
                        },
                        colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                    ) {
                        Text("Crear", fontWeight = FontWeight.Bold)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showCreatePlaylistDialog = false }) {
                        Text("Cancelar")
                    }
                },
            )
        }
    }
}

@Composable
private fun MiniNowPlayingBar(
    track: Track,
    isPlaying: Boolean,
    progress: Float,
    floating: Boolean,
    isVinylMode: Boolean,
    onOpenPlayer: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    val shape = RoundedCornerShape(if (floating) 22.dp else 14.dp)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = if (floating) 12.dp else 8.dp, vertical = 6.dp)
            .clip(shape)
            .background(colors.bgElevated.copy(alpha = if (floating) 0.94f else 0.98f))
            .border(1.dp, colors.borderSubtle, shape)
            .clickable(onClick = onOpenPlayer),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TrackArtwork(
                coverUri = track.effectiveCoverUri,
                contentDescription = track.title,
                modifier = Modifier.size(44.dp),
                shape = if (isVinylMode) CircleShape else RoundedCornerShape(9.dp),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = track.title,
                    color = colors.textPrimary,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (isVinylMode) {
                        Icon(Icons.Rounded.Album, null, tint = colors.accent, modifier = Modifier.size(13.dp))
                    }
                    Text(
                        text = track.artist,
                        color = colors.textSecondary,
                        fontSize = 11.5.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            IconButton(onClick = onTogglePlayPause) {
                Icon(
                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    contentDescription = "Play/Pausa",
                    tint = colors.textPrimary,
                    modifier = Modifier.size(28.dp),
                )
            }
            IconButton(onClick = onNext) {
                Icon(
                    imageVector = Icons.Rounded.SkipNext,
                    contentDescription = "Siguiente",
                    tint = colors.textPrimary,
                    modifier = Modifier.size(26.dp),
                )
            }
        }
        LinearProgressIndicator(
            progress = { progress },
            color = colors.accent,
            trackColor = Color.White.copy(alpha = 0.1f),
            modifier = Modifier.fillMaxWidth().height(2.5.dp),
        )
    }
}

@Composable
private fun ClassicBottomNavBar(
    activeTab: NavTab,
    onSelectTab: (NavTab) -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    NavigationBar(
        containerColor = colors.bgPanel,
        tonalElevation = 0.dp,
        windowInsets = WindowInsets(0, 0, 0, 0),
    ) {
        NavTab.entries.forEach { tab ->
            NavigationBarItem(
                selected = activeTab == tab,
                onClick = { onSelectTab(tab) },
                icon = { Icon(tab.icon, contentDescription = tab.label) },
                label = { Text(tab.label, fontSize = 10.5.sp, maxLines = 1) },
                colors = NavigationBarItemDefaults.colors(
                    selectedIconColor = colors.accent,
                    selectedTextColor = colors.accent,
                    unselectedIconColor = colors.textMuted,
                    unselectedTextColor = colors.textMuted,
                    indicatorColor = colors.accentDim,
                ),
            )
        }
    }
}

@Composable
private fun FloatingCapsuleNavBar(
    activeTab: NavTab,
    onSelectTab: (NavTab) -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 6.dp)
            .clip(CircleShape)
            .background(colors.bgElevated.copy(alpha = 0.92f))
            .border(1.dp, colors.borderSubtle, CircleShape)
            .padding(horizontal = 8.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NavTab.entries.forEach { tab ->
            val sel = activeTab == tab
            Row(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(if (sel) colors.accentDim else Color.Transparent)
                    .clickable { onSelectTab(tab) }
                    .padding(horizontal = if (sel) 14.dp else 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(
                    imageVector = tab.icon,
                    contentDescription = tab.label,
                    tint = if (sel) colors.accent else colors.textSecondary,
                    modifier = Modifier.size(20.dp),
                )
                if (sel) {
                    Text(tab.label, color = colors.accent, fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
private fun TopPillNavigationBar(
    activeTab: NavTab,
    onSelectTab: (NavTab) -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .clip(CircleShape)
            .background(colors.bgPanel)
            .border(1.dp, colors.borderSubtle, CircleShape)
            .padding(4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NavTab.entries.forEach { tab ->
            val sel = activeTab == tab
            Box(
                modifier = Modifier
                    .weight(1f)
                    .clip(CircleShape)
                    .background(if (sel) colors.accent else Color.Transparent)
                    .clickable { onSelectTab(tab) }
                    .padding(vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = tab.icon,
                    contentDescription = tab.label,
                    tint = if (sel) colors.onAccent else colors.textSecondary,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
    }
}

@Composable
private fun SheetActionRow(
    icon: ImageVector,
    label: String,
    tint: Color = LocalPlayAnyColors.current.textPrimary,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Icon(icon, null, tint = tint, modifier = Modifier.size(22.dp))
        Text(label, color = tint, fontSize = 14.5.sp, fontWeight = FontWeight.Medium)
    }
}
