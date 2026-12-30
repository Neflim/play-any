package com.neflim.playany.ui.screens

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import com.neflim.playany.widget.PlayAnyWidgetProvider
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.VideoLibrary
import androidx.compose.material.icons.rounded.Widgets
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.neflim.playany.BuildConfig
import com.neflim.playany.data.LibraryScanner
import com.neflim.playany.data.PersistedUserState
import com.neflim.playany.model.AndroidPalette
import com.neflim.playany.model.AndroidUiLayout
import com.neflim.playany.model.DetectedMusicFolder
import com.neflim.playany.model.EqPreset
import com.neflim.playany.model.Playlist
import com.neflim.playany.model.Track
import com.neflim.playany.model.UpdateCheckInfo
import com.neflim.playany.model.formatDuration
import com.neflim.playany.ui.components.CodecBadge
import com.neflim.playany.ui.components.PlaylistArtwork
import com.neflim.playany.ui.components.TrackArtwork
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import java.util.Calendar

@Composable
fun PermissionEmptyState(
    hasPermission: Boolean,
    isScanning: Boolean,
    selectedFolders: List<String>,
    detectedFolders: List<DetectedMusicFolder>,
    onRequestPermission: () -> Unit,
    onPickFolder: () -> Unit,
    onAddDetectedFolder: (String) -> Unit,
    onRescan: () -> Unit,
    bottomPadding: PaddingValues = PaddingValues(0.dp),
) {
    val colors = LocalPlayAnyColors.current
    val activeLabel = selectedFolders.joinToString(", ") { it.trimEnd('/') }.ifBlank { "Ninguna" }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(
                start = 24.dp,
                end = 24.dp,
                top = 24.dp,
                bottom = bottomPadding.calculateBottomPadding() + 24.dp,
            ),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            modifier = Modifier
                .size(72.dp)
                .clip(RoundedCornerShape(22.dp))
                .background(colors.accentDim),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.Rounded.MusicNote,
                contentDescription = null,
                tint = colors.accent,
                modifier = Modifier.size(36.dp),
            )
        }
        Spacer(Modifier.height(16.dp))
        Text(
            text = if (!hasPermission) "Permiso para leer tu música" else "Elegí tus carpetas de música",
            color = colors.textPrimary,
            fontSize = 20.sp,
            fontWeight = FontWeight.ExtraBold,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = if (!hasPermission) {
                "Play Any necesita acceso a tus archivos de audio locales para reproducir tus canciones en Opus, FLAC, M4A y MP3."
            } else {
                "Para evitar audios sueltos de Descargas o WhatsApp, Play Any solo lee tus carpetas elegidas (actual: $activeLabel). Elegí dónde guardás tu música:"
            },
            color = colors.textSecondary,
            fontSize = 13.5.sp,
            lineHeight = 19.sp,
        )
        Spacer(Modifier.height(18.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Button(
                onClick = if (!hasPermission) onRequestPermission else onPickFolder,
                colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                shape = CircleShape,
                enabled = !isScanning,
            ) {
                Icon(
                    imageVector = Icons.Rounded.FolderOpen,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = if (!hasPermission) "Dar permiso de música" else "+ Elegir carpeta",
                    fontWeight = FontWeight.Bold,
                )
            }
            if (hasPermission) {
                OutlinedButton(
                    onClick = onRescan,
                    shape = CircleShape,
                    enabled = !isScanning,
                ) {
                    Icon(Icons.Rounded.Refresh, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text(if (isScanning) "Escaneando..." else "Re-escanear")
                }
            }
        }

        if (hasPermission && detectedFolders.isNotEmpty()) {
            Spacer(Modifier.height(22.dp))
            Text(
                text = "Carpetas con música detectadas (tocá para agregar):",
                color = colors.textMuted,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(8.dp))
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                detectedFolders.take(5).forEach { folder ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(colors.bgElevated)
                            .border(1.dp, colors.borderSubtle, RoundedCornerShape(12.dp))
                            .clickable { onAddDetectedFolder(folder.relativePath) }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Rounded.FolderOpen, null, tint = colors.accent, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(10.dp))
                        Text(
                            text = folder.displayName,
                            color = colors.textPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = "+ ${folder.trackCount} temas",
                            color = colors.accent,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun HomeScreen(
    tracks: List<Track>,
    playlists: List<Playlist>,
    currentTrackId: Long?,
    isPlaying: Boolean,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onOpenArtist: (String) -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onOpenAppearance: () -> Unit,
    onPickFolder: () -> Unit,
    onRescan: () -> Unit,
    onOpenTrackMenu: (Track) -> Unit,
    bottomPadding: PaddingValues,
) {
    val colors = LocalPlayAnyColors.current
    val greeting = remember {
        when (Calendar.getInstance().get(Calendar.HOUR_OF_DAY)) {
            in 5..11 -> "Buenos días"
            in 12..19 -> "Buenas tardes"
            else -> "Buenas noches"
        }
    }
    val opusCount = remember(tracks) { tracks.count { it.codec == "OPUS" } }
    val flacCount = remember(tracks) { tracks.count { it.codec == "FLAC" } }
    val recentTracks = remember(tracks) {
        val played = tracks.filter { it.lastPlayedMs > 0L }.sortedByDescending { it.lastPlayedMs }
        if (played.isNotEmpty()) played.take(8) else tracks.take(8)
    }
    val artists = remember(tracks) {
        tracks.groupBy { it.artist }.entries
            .sortedByDescending { it.value.size }
            .take(10)
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            top = 12.dp,
            bottom = bottomPadding.calculateBottomPadding() + 16.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        text = greeting,
                        color = colors.textPrimary,
                        fontSize = 26.sp,
                        fontWeight = FontWeight.Black,
                        letterSpacing = (-0.6).sp,
                    )
                    Text(
                        text = "${tracks.size} temas · $opusCount OPUS · $flacCount FLAC",
                        color = colors.textSecondary,
                        fontSize = 12.5.sp,
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    IconButton(
                        onClick = onPickFolder,
                        modifier = Modifier
                            .size(40.dp)
                            .clip(CircleShape)
                            .background(colors.bgElevated),
                    ) {
                        Icon(Icons.Rounded.FolderOpen, contentDescription = "Agregar carpeta", tint = colors.textPrimary)
                    }
                    IconButton(
                        onClick = onOpenAppearance,
                        modifier = Modifier
                            .size(40.dp)
                            .clip(CircleShape)
                            .background(colors.bgElevated),
                    ) {
                        Icon(Icons.Rounded.Palette, contentDescription = "Apariencia", tint = colors.accent)
                    }
                    IconButton(
                        onClick = onRescan,
                        modifier = Modifier
                            .size(40.dp)
                            .clip(CircleShape)
                            .background(colors.bgElevated),
                    ) {
                        Icon(Icons.Rounded.Refresh, contentDescription = "Re-escanear", tint = colors.textPrimary)
                    }
                }
            }
        }

        // Quick 2-column grid (recent tracks / liked)
        if (recentTracks.isNotEmpty()) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    recentTracks.take(6).chunked(2).forEach { pair ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            pair.forEach { t ->
                                val isAct = t.id == currentTrackId
                                Row(
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(58.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(if (isAct) colors.accentDim else colors.bgElevated)
                                        .border(
                                            1.dp,
                                            if (isAct) colors.accent.copy(alpha = 0.5f) else colors.borderSubtle,
                                            RoundedCornerShape(10.dp),
                                        )
                                        .clickable { onPlayTrack(t, recentTracks) },
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    TrackArtwork(
                                        coverUri = t.effectiveCoverUri,
                                        contentDescription = t.title,
                                        modifier = Modifier.size(58.dp),
                                        shape = RoundedCornerShape(topStart = 10.dp, bottomStart = 10.dp),
                                    )
                                    Column(
                                        modifier = Modifier
                                            .weight(1f)
                                            .padding(horizontal = 9.dp),
                                    ) {
                                        Text(
                                            text = t.title,
                                            color = if (isAct) colors.accent else colors.textPrimary,
                                            fontSize = 12.5.sp,
                                            fontWeight = FontWeight.Bold,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(
                                            text = t.artist,
                                            color = colors.textSecondary,
                                            fontSize = 11.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                            if (pair.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }

        // Artists horizontal carousel
        if (artists.isNotEmpty()) {
            item {
                SectionHeader("Tus artistas")
                Spacer(Modifier.height(10.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(artists, key = { it.key }) { (artistName, artistTracks) ->
                        val cover = artistTracks.firstNotNullOfOrNull { it.effectiveCoverUri }
                        Column(
                            modifier = Modifier
                                .width(114.dp)
                                .clickable { onOpenArtist(artistName) },
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Box(modifier = Modifier.size(106.dp)) {
                                TrackArtwork(
                                    coverUri = cover,
                                    contentDescription = artistName,
                                    modifier = Modifier.fillMaxSize(),
                                    shape = CircleShape,
                                    iconSize = 34.dp,
                                )
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.BottomEnd)
                                        .size(34.dp)
                                        .clip(CircleShape)
                                        .background(colors.accent)
                                        .clickable { onPlayTrack(artistTracks.first(), artistTracks) },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Icon(
                                        Icons.Rounded.PlayArrow,
                                        contentDescription = "Reproducir",
                                        tint = colors.onAccent,
                                        modifier = Modifier.size(20.dp),
                                    )
                                }
                            }
                            Spacer(Modifier.height(6.dp))
                            Text(
                                text = artistName,
                                color = colors.textPrimary,
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "${artistTracks.size} temas",
                                color = colors.textMuted,
                                fontSize = 11.sp,
                            )
                        }
                    }
                }
            }
        }

        // Playlists strip
        if (playlists.isNotEmpty()) {
            item {
                SectionHeader("Tus playlists")
                Spacer(Modifier.height(10.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(playlists, key = { it.id }) { pl ->
                        val collage = remember(pl, tracks) {
                            pl.trackIds.mapNotNull { id -> tracks.firstOrNull { it.id == id }?.effectiveCoverUri }
                                .distinct()
                                .take(4)
                        }
                        Column(
                            modifier = Modifier
                                .width(126.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(colors.bgElevated)
                                .clickable { onOpenPlaylist(pl.id) }
                                .padding(10.dp),
                        ) {
                            PlaylistArtwork(
                                customCoverUri = pl.customCoverUri,
                                collageUris = collage,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .aspectRatio(1f),
                                shape = RoundedCornerShape(10.dp),
                            )
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = pl.name,
                                color = colors.textPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "${pl.trackIds.size} temas",
                                color = colors.textSecondary,
                                fontSize = 11.sp,
                            )
                        }
                    }
                }
            }
        }

        // Recent additions / all songs preview
        item {
            SectionHeader("Agregadas recientemente")
        }
        items(tracks.take(15), key = { it.id }) { track ->
            TrackRowItem(
                track = track,
                isCurrent = track.id == currentTrackId,
                isPlaying = isPlaying,
                onClick = { onPlayTrack(track, tracks) },
                onMoreClick = { onOpenTrackMenu(track) },
            )
        }
    }
}

@Composable
fun SongsScreen(
    tracks: List<Track>,
    currentTrackId: Long?,
    isPlaying: Boolean,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onOpenTrackMenu: (Track) -> Unit,
    onBatchAddToPlaylist: (List<Long>) -> Unit,
    bottomPadding: PaddingValues,
) {
    val colors = LocalPlayAnyColors.current
    var query by remember { mutableStateOf("") }
    var filter by remember { mutableStateOf("ALL") }
    var selectMode by remember { mutableStateOf(false) }
    var selectedIds by remember { mutableStateOf(setOf<Long>()) }

    val filtered = remember(tracks, query, filter) {
        tracks.filter { t ->
            val okFilter = when (filter) {
                "OPUS" -> t.codec == "OPUS"
                "FLAC" -> t.codec == "FLAC"
                "LIKED" -> t.liked
                else -> true
            }
            val q = query.trim().lowercase()
            val okQuery = q.isEmpty() ||
                t.title.lowercase().contains(q) ||
                t.artist.lowercase().contains(q) ||
                t.album.lowercase().contains(q) ||
                t.codec.lowercase().contains(q)
            okFilter && okQuery
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = { Text("Buscar canción, artista, álbum o OPUS/FLAC...", fontSize = 13.sp) },
                leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null) },
                trailingIcon = {
                    if (query.isNotEmpty()) {
                        IconButton(onClick = { query = "" }) {
                            Icon(Icons.Rounded.Close, contentDescription = "Limpiar")
                        }
                    }
                },
                singleLine = true,
                shape = CircleShape,
                colors = OutlinedTextFieldDefaults.colors(
                    focusedContainerColor = colors.bgElevated,
                    unfocusedContainerColor = colors.bgElevated,
                    focusedBorderColor = colors.accent,
                    unfocusedBorderColor = colors.borderSubtle,
                ),
                modifier = Modifier.fillMaxWidth(),
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                listOf("ALL" to "Todos", "OPUS" to "OPUS", "FLAC" to "FLAC", "LIKED" to "Me gusta").forEach { (id, lbl) ->
                    FilterChip(
                        selected = filter == id,
                        onClick = { filter = id },
                        label = { Text(lbl, fontSize = 12.sp, fontWeight = FontWeight.SemiBold) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.accent,
                            selectedLabelColor = colors.onAccent,
                        ),
                    )
                }
                Spacer(Modifier.weight(1f))
                IconButton(
                    onClick = {
                        selectMode = !selectMode
                        if (!selectMode) selectedIds = emptySet()
                    },
                ) {
                    Icon(
                        imageVector = Icons.Rounded.CheckCircle,
                        contentDescription = "Seleccionar varias",
                        tint = if (selectMode) colors.accent else colors.textSecondary,
                    )
                }
            }

            if (selectMode) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(colors.accentDim)
                        .border(1.dp, colors.accent.copy(alpha = 0.5f), RoundedCornerShape(12.dp))
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "${selectedIds.size} seleccionadas",
                        color = colors.textPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Button(
                        onClick = {
                            if (selectedIds.isNotEmpty()) {
                                onBatchAddToPlaylist(selectedIds.toList())
                                selectMode = false
                                selectedIds = emptySet()
                            }
                        },
                        enabled = selectedIds.isNotEmpty(),
                        colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                    ) {
                        Icon(Icons.Rounded.Add, null, Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("A playlist", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }

        LazyColumn(
            modifier = Modifier.weight(1f),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                bottom = bottomPadding.calculateBottomPadding() + 16.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            items(filtered, key = { it.id }) { track ->
                val checked = track.id in selectedIds
                TrackRowItem(
                    track = track,
                    isCurrent = track.id == currentTrackId,
                    isPlaying = isPlaying,
                    selectMode = selectMode,
                    selected = checked,
                    onClick = {
                        if (selectMode) {
                            selectedIds = if (checked) selectedIds - track.id else selectedIds + track.id
                        } else {
                            onPlayTrack(track, filtered)
                        }
                    },
                    onMoreClick = { onOpenTrackMenu(track) },
                )
            }
        }
    }
}

@Composable
fun ArtistsScreen(
    tracks: List<Track>,
    selectedArtist: String?,
    currentTrackId: Long?,
    isPlaying: Boolean,
    onSelectArtist: (String?) -> Unit,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onOpenTrackMenu: (Track) -> Unit,
    bottomPadding: PaddingValues,
) {
    val colors = LocalPlayAnyColors.current
    if (selectedArtist != null) {
        val artistTracks = remember(tracks, selectedArtist) {
            tracks.filter { it.artist == selectedArtist }
        }
        val cover = artistTracks.firstNotNullOfOrNull { it.effectiveCoverUri }
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 8.dp,
                bottom = bottomPadding.calculateBottomPadding() + 16.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { onSelectArtist(null) }) {
                        Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Volver", tint = colors.textPrimary)
                    }
                    Text("Artistas", color = colors.textSecondary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                }
                Column(
                    modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    TrackArtwork(cover, selectedArtist, Modifier.size(148.dp), CircleShape, 48.dp)
                    Spacer(Modifier.height(12.dp))
                    Text(selectedArtist, color = colors.textPrimary, fontSize = 22.sp, fontWeight = FontWeight.Black)
                    Text("${artistTracks.size} canciones", color = colors.textSecondary, fontSize = 13.sp)
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(
                            onClick = { if (artistTracks.isNotEmpty()) onPlayTrack(artistTracks.first(), artistTracks) },
                            colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                            shape = CircleShape,
                        ) {
                            Icon(Icons.Rounded.PlayArrow, null)
                            Spacer(Modifier.width(6.dp))
                            Text("Reproducir", fontWeight = FontWeight.Bold)
                        }
                        OutlinedButton(
                            onClick = {
                                if (artistTracks.isNotEmpty()) {
                                    val shuf = artistTracks.shuffled()
                                    onPlayTrack(shuf.first(), shuf)
                                }
                            },
                            shape = CircleShape,
                        ) {
                            Icon(Icons.Rounded.Shuffle, null, Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Aleatorio")
                        }
                    }
                }
            }
            items(artistTracks, key = { it.id }) { t ->
                TrackRowItem(
                    track = t,
                    isCurrent = t.id == currentTrackId,
                    isPlaying = isPlaying,
                    onClick = { onPlayTrack(t, artistTracks) },
                    onMoreClick = { onOpenTrackMenu(t) },
                )
            }
        }
        return
    }

    val grouped = remember(tracks) {
        tracks.groupBy { it.artist }.entries.sortedByDescending { it.value.size }
    }

    LazyVerticalGrid(
        columns = GridCells.Fixed(2),
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            top = 12.dp,
            bottom = bottomPadding.calculateBottomPadding() + 16.dp,
        ),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        items(grouped, key = { it.key }) { (name, list) ->
            val cover = list.firstNotNullOfOrNull { it.effectiveCoverUri }
            Column(
                modifier = Modifier
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.bgElevated)
                    .border(1.dp, colors.borderSubtle, RoundedCornerShape(16.dp))
                    .clickable { onSelectArtist(name) }
                    .padding(14.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .aspectRatio(1f),
                ) {
                    TrackArtwork(cover, name, Modifier.fillMaxSize(), CircleShape, 40.dp)
                    Box(
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(2.dp)
                            .size(38.dp)
                            .clip(CircleShape)
                            .background(colors.accent)
                            .clickable { onPlayTrack(list.first(), list) },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Rounded.PlayArrow, null, tint = colors.onAccent)
                    }
                }
                Spacer(Modifier.height(10.dp))
                Text(
                    text = name,
                    color = colors.textPrimary,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text("${list.size} temas", color = colors.textSecondary, fontSize = 12.sp)
            }
        }
    }
}

@Composable
fun PlaylistsScreen(
    tracks: List<Track>,
    playlists: List<Playlist>,
    selectedPlaylistId: String?,
    currentTrackId: Long?,
    isPlaying: Boolean,
    onSelectPlaylist: (String?) -> Unit,
    onCreatePlaylist: () -> Unit,
    onDeletePlaylist: (String) -> Unit,
    onPickPlaylistCover: (String) -> Unit,
    onAddTrackToPlaylist: (String, Long) -> Unit,
    onRemoveTrackFromPlaylist: (String, Long) -> Unit,
    onPlayTrack: (Track, List<Track>) -> Unit,
    onOpenTrackMenu: (Track) -> Unit,
    bottomPadding: PaddingValues,
) {
    val colors = LocalPlayAnyColors.current

    if (selectedPlaylistId != null) {
        val pl = playlists.firstOrNull { it.id == selectedPlaylistId }
        if (pl == null) {
            onSelectPlaylist(null)
            return
        }
        val plTracks = remember(pl, tracks) {
            pl.trackIds.mapNotNull { id -> tracks.firstOrNull { it.id == id } }
        }
        val collage = remember(plTracks) {
            plTracks.mapNotNull { it.effectiveCoverUri }.distinct().take(4)
        }
        // Recent 5+ suggestions not yet in this playlist (matching PC Play Any!)
        val recentSuggestions = remember(pl, tracks) {
            val inSet = pl.trackIds.toSet()
            tracks.filter { it.id !in inSet }
                .sortedWith(compareByDescending<Track> { it.lastPlayedMs }.thenByDescending { it.playCount })
                .take(6)
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 8.dp,
                bottom = bottomPadding.calculateBottomPadding() + 16.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = { onSelectPlaylist(null) }) {
                            Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Volver", tint = colors.textPrimary)
                        }
                        Text("Playlists", color = colors.textSecondary, fontSize = 13.sp)
                    }
                    Row {
                        IconButton(onClick = { onPickPlaylistCover(pl.id) }) {
                            Icon(Icons.Rounded.Image, "Cambiar portada", tint = colors.textPrimary)
                        }
                        IconButton(onClick = {
                            onDeletePlaylist(pl.id)
                            onSelectPlaylist(null)
                        }) {
                            Icon(Icons.Rounded.Delete, "Eliminar", tint = colors.danger)
                        }
                    }
                }

                Column(
                    modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    PlaylistArtwork(
                        customCoverUri = pl.customCoverUri,
                        collageUris = collage,
                        modifier = Modifier
                            .size(164.dp)
                            .clickable { onPickPlaylistCover(pl.id) },
                        shape = RoundedCornerShape(16.dp),
                    )
                    Spacer(Modifier.height(12.dp))
                    Text(pl.name, color = colors.textPrimary, fontSize = 22.sp, fontWeight = FontWeight.Black)
                    Text("${plTracks.size} canciones · Tocá la foto para cambiarla", color = colors.textSecondary, fontSize = 12.sp)
                    Spacer(Modifier.height(12.dp))
                    Button(
                        onClick = { if (plTracks.isNotEmpty()) onPlayTrack(plTracks.first(), plTracks) },
                        enabled = plTracks.isNotEmpty(),
                        colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                        shape = CircleShape,
                    ) {
                        Icon(Icons.Rounded.PlayArrow, null)
                        Spacer(Modifier.width(6.dp))
                        Text("Reproducir playlist", fontWeight = FontWeight.Bold)
                    }
                }
            }

            items(plTracks, key = { it.id }) { t ->
                TrackRowItem(
                    track = t,
                    isCurrent = t.id == currentTrackId,
                    isPlaying = isPlaying,
                    onClick = { onPlayTrack(t, plTracks) },
                    onMoreClick = { onOpenTrackMenu(t) },
                    trailingExtra = {
                        IconButton(onClick = { onRemoveTrackFromPlaylist(pl.id, t.id) }) {
                            Icon(Icons.Rounded.Close, "Quitar", tint = colors.textMuted, modifier = Modifier.size(18.dp))
                        }
                    },
                )
            }

            if (recentSuggestions.isNotEmpty()) {
                item {
                    Spacer(Modifier.height(12.dp))
                    SectionHeader("Escuchadas recientemente · Agregá rápido")
                }
                items(recentSuggestions, key = { "sug_${it.id}" }) { sug ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(colors.bgElevated.copy(alpha = 0.7f))
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TrackArtwork(sug.effectiveCoverUri, sug.title, Modifier.size(42.dp), RoundedCornerShape(7.dp))
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text(sug.title, color = colors.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(sug.artist, color = colors.textSecondary, fontSize = 11.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        OutlinedButton(
                            onClick = { onAddTrackToPlaylist(pl.id, sug.id) },
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                        ) {
                            Icon(Icons.Rounded.Add, null, Modifier.size(15.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Agregar", fontSize = 11.5.sp)
                        }
                    }
                }
            }
        }
        return
    }

    val likedTracks = remember(tracks) { tracks.filter { it.liked } }
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            top = 12.dp,
            bottom = bottomPadding.calculateBottomPadding() + 16.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Tu Biblioteca", color = colors.textPrimary, fontSize = 24.sp, fontWeight = FontWeight.Black)
                Button(
                    onClick = onCreatePlaylist,
                    colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                    shape = CircleShape,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                ) {
                    Icon(Icons.Rounded.Add, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Nueva", fontWeight = FontWeight.Bold)
                }
            }
        }

        // Liked songs card
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(
                        Brush.linearGradient(listOf(Color(0xFF3730A3), Color(0xFF7C3AED), Color(0xFF0D9488)))
                    )
                    .clickable {
                        if (likedTracks.isNotEmpty()) onPlayTrack(likedTracks.first(), likedTracks)
                    }
                    .padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Favorite, null, tint = Color.White, modifier = Modifier.size(34.dp))
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text("Tus Me Gusta", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.ExtraBold)
                    Text("${likedTracks.size} canciones favoritas", color = Color.White.copy(alpha = 0.85f), fontSize = 12.5.sp)
                }
                if (likedTracks.isNotEmpty()) {
                    Icon(Icons.Rounded.PlayArrow, null, tint = Color.White, modifier = Modifier.size(30.dp))
                }
            }
        }

        if (playlists.isEmpty()) {
            item {
                Text(
                    text = "Creá tu primera playlist con el botón \"Nueva\" o desde el menú de cualquier canción.",
                    color = colors.textSecondary,
                    fontSize = 13.sp,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        } else {
            items(playlists, key = { it.id }) { pl ->
                val collage = remember(pl, tracks) {
                    pl.trackIds.mapNotNull { id -> tracks.firstOrNull { it.id == id }?.effectiveCoverUri }
                        .distinct()
                        .take(4)
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(colors.bgElevated)
                        .border(1.dp, colors.borderSubtle, RoundedCornerShape(14.dp))
                        .clickable { onSelectPlaylist(pl.id) }
                        .padding(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    PlaylistArtwork(pl.customCoverUri, collage, Modifier.size(56.dp), RoundedCornerShape(10.dp))
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(pl.name, color = colors.textPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                        Text("Playlist · ${pl.trackIds.size} canciones", color = colors.textSecondary, fontSize = 12.sp)
                    }
                    Icon(Icons.AutoMirrored.Rounded.QueueMusic, null, tint = colors.textMuted)
                }
            }
        }
    }
}

@Composable
fun SettingsScreen(
    userState: PersistedUserState,
    detectedFolders: List<DetectedMusicFolder>,
    trackCount: Int,
    updateInfo: UpdateCheckInfo?,
    checkingUpdates: Boolean,
    updateDownloadProgress: Int?,
    onSelectLayout: (AndroidUiLayout) -> Unit,
    onSelectPalette: (AndroidPalette) -> Unit,
    onUpdateEq: (Boolean, EqPreset) -> Unit,
    onPickFolder: () -> Unit,
    onAddFolder: (String) -> Unit,
    onRemoveFolder: (String) -> Unit,
    onToggleSubfolders: (Boolean) -> Unit,
    onToggleExcludeJunk: (Boolean) -> Unit,
    onRescan: () -> Unit,
    onCheckUpdates: () -> Unit,
    onInstallUpdate: () -> Unit,
    tracksWithVideo: Int,
    onPickCanvasFolder: () -> Unit,
    onRemoveCanvasFolder: () -> Unit,
    bottomPadding: PaddingValues,
) {
    val colors = LocalPlayAnyColors.current
    val context = LocalContext.current

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            top = 12.dp,
            bottom = bottomPadding.calculateBottomPadding() + 24.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            Text("Configuración y Apariencia", color = colors.textPrimary, fontSize = 24.sp, fontWeight = FontWeight.Black)
            Text("Play Any Android v${BuildConfig.VERSION_NAME} · $trackCount temas locales", color = colors.textSecondary, fontSize = 12.5.sp)
        }

        // 0. Music Folders & Strict Audio Filter (just like PC Play Any!)
        item {
            SettingsCard(title = "Carpetas de música y formatos", icon = Icons.Rounded.FolderOpen) {
                Text(
                    "Elegí exactamente de qué carpetas saca la música Play Any (solo audio: OPUS, FLAC, M4A, MP3, WAV, AAC, OGG).",
                    color = colors.textSecondary,
                    fontSize = 12.5.sp,
                    lineHeight = 17.sp,
                )
                Spacer(Modifier.height(10.dp))

                if (userState.musicFolders.isEmpty()) {
                    Text(
                        "No hay carpetas seleccionadas. Tocá \"+ Elegir carpeta\" para agregar tu carpeta de música.",
                        color = colors.gold,
                        fontSize = 12.5.sp,
                    )
                } else {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        userState.musicFolders.forEach { folder ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(colors.bgPanel)
                                    .border(1.dp, colors.borderSubtle, RoundedCornerShape(10.dp))
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(Icons.Rounded.FolderOpen, null, tint = colors.accent, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(10.dp))
                                Text(
                                    text = folder.trimEnd('/'),
                                    color = colors.textPrimary,
                                    fontSize = 13.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.weight(1f),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                IconButton(
                                    onClick = { onRemoveFolder(folder) },
                                    modifier = Modifier.size(30.dp),
                                ) {
                                    Icon(Icons.Rounded.Delete, "Quitar carpeta", tint = colors.danger, modifier = Modifier.size(18.dp))
                                }
                            }
                        }
                    }
                }

                Spacer(Modifier.height(10.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = onPickFolder,
                        colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                        shape = CircleShape,
                    ) {
                        Icon(Icons.Rounded.Add, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Elegir carpeta", fontWeight = FontWeight.Bold)
                    }
                    OutlinedButton(onClick = onRescan, shape = CircleShape) {
                        Icon(Icons.Rounded.Refresh, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Re-escanear")
                    }
                }

                val unselectedDetected = remember(detectedFolders, userState.musicFolders) {
                    detectedFolders.filter { df ->
                        userState.musicFolders.none { sel -> sel.equals(df.relativePath, ignoreCase = true) }
                    }
                }
                if (unselectedDetected.isNotEmpty()) {
                    Spacer(Modifier.height(12.dp))
                    Text(
                        "Otras carpetas detectadas con música:",
                        color = colors.textMuted,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Spacer(Modifier.height(6.dp))
                    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        unselectedDetected.take(5).forEach { df ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(9.dp))
                                    .background(colors.bgPanel.copy(alpha = 0.7f))
                                    .clickable { onAddFolder(df.relativePath) }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = df.displayName,
                                    color = colors.textPrimary,
                                    fontSize = 12.5.sp,
                                    modifier = Modifier.weight(1f),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = "+ Agregar (${df.trackCount})",
                                    color = colors.accent,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }
                    }
                }

                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Incluir subcarpetas", color = colors.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                        Text("Escanea álbumes o artistas dentro de tus carpetas elegidas.", color = colors.textSecondary, fontSize = 11.5.sp)
                    }
                    Switch(
                        checked = userState.includeSubfolders,
                        onCheckedChange = onToggleSubfolders,
                        colors = SwitchDefaults.colors(checkedThumbColor = colors.onAccent, checkedTrackColor = colors.accent),
                    )
                }

                Spacer(Modifier.height(6.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Ignorar WhatsApp y grabaciones", color = colors.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                        Text("Evita notas de voz, audios de chat, tonos y notificaciones.", color = colors.textSecondary, fontSize = 11.5.sp)
                    }
                    Switch(
                        checked = userState.excludeVoiceAndSystemAudio,
                        onCheckedChange = onToggleExcludeJunk,
                        colors = SwitchDefaults.colors(checkedThumbColor = colors.onAccent, checkedTrackColor = colors.accent),
                    )
                }
            }
        }

        // Videos que acompañan a las canciones
        item {
            SettingsCard(title = "Videos en las canciones (Canvas)", icon = Icons.Rounded.VideoLibrary) {
                Text(
                    "Elegí una carpeta con videos y Play Any une cada uno con su canción si tienen el mismo nombre " +
                        "o el mismo [ID] de YouTube. Para traer los de la PC: Configuración → Exportar videos para el celu, " +
                        "y copiá esa carpeta acá.",
                    color = colors.textSecondary,
                    fontSize = 12.5.sp,
                    lineHeight = 17.sp,
                )
                Spacer(Modifier.height(10.dp))
                userState.canvasFolderUri?.let { folder ->
                    val name = remember(folder) {
                        LibraryScanner.treeUriToRelativePath(Uri.parse(folder))?.trimEnd('/') ?: "Carpeta elegida"
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                name,
                                color = colors.textPrimary,
                                fontSize = 13.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text("Canciones con video: $tracksWithVideo", color = colors.accent, fontSize = 12.sp)
                        }
                        IconButton(onClick = onRemoveCanvasFolder) {
                            Icon(Icons.Rounded.Delete, "Quitar carpeta de videos", tint = colors.danger, modifier = Modifier.size(18.dp))
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                }
                Button(
                    onClick = onPickCanvasFolder,
                    colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                    shape = CircleShape,
                ) {
                    Text(
                        if (userState.canvasFolderUri == null) "Elegir carpeta de videos" else "Cambiar carpeta",
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        }

        // 1. UI Layouts
        item {
            SettingsCard(title = "Diseño de interfaz (Layouts)", icon = Icons.Rounded.Palette) {
                Text(
                    "Cambiá la experiencia completa del reproductor en tiempo real.",
                    color = colors.textSecondary,
                    fontSize = 12.5.sp,
                )
                Spacer(Modifier.height(10.dp))
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    AndroidUiLayout.entries.forEach { layout ->
                        val active = userState.uiLayout == layout
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (active) colors.accentDim else colors.bgPanel)
                                .border(
                                    1.dp,
                                    if (active) colors.accent else colors.borderSubtle,
                                    RoundedCornerShape(12.dp),
                                )
                                .clickable { onSelectLayout(layout) }
                                .padding(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Text(layout.displayName, color = colors.textPrimary, fontSize = 14.5.sp, fontWeight = FontWeight.Bold)
                                    Text(
                                        layout.tag,
                                        color = if (active) colors.onAccent else colors.textSecondary,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold,
                                        modifier = Modifier
                                            .clip(CircleShape)
                                            .background(if (active) colors.accent else Color(0x16FFFFFF))
                                            .padding(horizontal = 8.dp, vertical = 2.dp),
                                    )
                                }
                                Spacer(Modifier.height(3.dp))
                                Text(layout.description, color = colors.textSecondary, fontSize = 12.sp, lineHeight = 16.sp)
                            }
                        }
                    }
                }
            }
        }

        // 2. Color Palettes
        item {
            SettingsCard(title = "Gama de colores (8 paletas)", icon = Icons.Rounded.Palette) {
                Text(
                    "Combiná cualquier paleta con el diseño que quieras. Camaleón adapta los colores a la portada.",
                    color = colors.textSecondary,
                    fontSize = 12.5.sp,
                )
                Spacer(Modifier.height(10.dp))
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    AndroidPalette.entries.chunked(2).forEach { pair ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            pair.forEach { pal ->
                                val active = userState.uiPalette == pal
                                Column(
                                    modifier = Modifier
                                        .weight(1f)
                                        .clip(RoundedCornerShape(12.dp))
                                        .background(if (active) colors.accentDim else colors.bgPanel)
                                        .border(
                                            1.dp,
                                            if (active) colors.accent else colors.borderSubtle,
                                            RoundedCornerShape(12.dp),
                                        )
                                        .clickable { onSelectPalette(pal) }
                                        .padding(10.dp),
                                ) {
                                    if (pal.isAdaptive) {
                                        Box(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .height(14.dp)
                                                .clip(CircleShape)
                                                .background(
                                                    Brush.horizontalGradient(
                                                        listOf(Color(0xFF1ED760), Color(0xFF38BDF8), Color(0xFFA855F7), Color(0xFFFA2D48), Color(0xFFF59E0B))
                                                    )
                                                ),
                                        )
                                    } else {
                                        Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                                            pal.previewColors.forEach { hex ->
                                                Box(
                                                    modifier = Modifier
                                                        .size(16.dp)
                                                        .clip(CircleShape)
                                                        .background(Color(hex))
                                                        .border(1.dp, Color(0x44FFFFFF), CircleShape),
                                                )
                                            }
                                        }
                                    }
                                    Spacer(Modifier.height(7.dp))
                                    Text(pal.displayName, color = colors.textPrimary, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                                    Text(pal.description, color = colors.textSecondary, fontSize = 11.sp, maxLines = 2, lineHeight = 14.sp)
                                }
                            }
                        }
                    }
                }
            }
        }

        // 3. Equalizer
        item {
            SettingsCard(title = "Ecualizador de audio", icon = Icons.Rounded.Equalizer) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Activar ecualizador", color = colors.textPrimary, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                    Switch(
                        checked = userState.eqEnabled,
                        onCheckedChange = { onUpdateEq(it, userState.eqPreset) },
                        colors = SwitchDefaults.colors(checkedThumbColor = colors.onAccent, checkedTrackColor = colors.accent),
                    )
                }
                Spacer(Modifier.height(8.dp))
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    EqPreset.entries.chunked(3).forEach { rowPresets ->
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                            rowPresets.forEach { preset ->
                                val sel = userState.eqPreset == preset
                                FilterChip(
                                    selected = sel,
                                    onClick = { onUpdateEq(true, preset) },
                                    label = { Text(preset.label, fontSize = 11.5.sp, maxLines = 1) },
                                    modifier = Modifier.weight(1f),
                                    colors = FilterChipDefaults.filterChipColors(
                                        selectedContainerColor = colors.accent,
                                        selectedLabelColor = colors.onAccent,
                                    ),
                                )
                            }
                        }
                    }
                }
            }
        }

        // 4. Widget 4x2 Info + 1-Tap Pin Button
        item {
            SettingsCard(title = "Widget 4×2 de pantalla de inicio", icon = Icons.Rounded.Widgets) {
                Text(
                    "Widget 4×2 redimensionable con portada, barra de progreso, botón Me Gusta y controles de reproducción.",
                    color = colors.textSecondary,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
                Spacer(Modifier.height(10.dp))
                Button(
                    onClick = {
                        val awm = AppWidgetManager.getInstance(context)
                        val provider = ComponentName(context, PlayAnyWidgetProvider::class.java)
                        if (awm.isRequestPinAppWidgetSupported) {
                            awm.requestPinAppWidget(provider, null, null)
                        } else {
                            Toast.makeText(
                                context,
                                "Mantené presionada la pantalla de inicio → Widgets → Play Any",
                                Toast.LENGTH_LONG,
                            ).show()
                        }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                    shape = CircleShape,
                ) {
                    Icon(Icons.Rounded.Widgets, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Agregar widget a mi pantalla", fontWeight = FontWeight.Bold)
                }
            }
        }

        // 5. GitHub Releases In-App Auto-Updater
        item {
            SettingsCard(title = "Actualizaciones automáticas", icon = Icons.Rounded.Download) {
                Text(
                    text = when {
                        updateDownloadProgress != null -> "Descargando Play Any v${updateInfo?.latestVersion ?: ""}... $updateDownloadProgress%"
                        updateInfo?.updateAvailable == true -> "¡Disponible Play Any v${updateInfo.latestVersion}! Actualizá en 1 toque conservando tus playlists y carpetas."
                        updateInfo != null -> "Tenés la última versión instalada (v${updateInfo.currentVersion})."
                        else -> "Comprobá y descargá actualizaciones firmadas directo desde Neflim/play-any sin desinstalar."
                    },
                    color = if (updateInfo?.updateAvailable == true) colors.accent else colors.textSecondary,
                    fontSize = 13.sp,
                    fontWeight = if (updateInfo?.updateAvailable == true) FontWeight.Bold else FontWeight.Normal,
                )
                if (updateDownloadProgress != null) {
                    Spacer(Modifier.height(10.dp))
                    LinearProgressIndicator(
                        progress = { (updateDownloadProgress / 100f).coerceIn(0f, 1f) },
                        color = colors.accent,
                        trackColor = colors.bgPanel,
                        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
                    )
                }
                Spacer(Modifier.height(10.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(
                        onClick = onCheckUpdates,
                        enabled = !checkingUpdates && updateDownloadProgress == null,
                        shape = CircleShape,
                    ) {
                        Text(if (checkingUpdates) "Buscando..." else "Buscar actualizaciones")
                    }
                    if (updateInfo?.updateAvailable == true) {
                        if (!updateInfo.apkDownloadUrl.isNullOrBlank()) {
                            Button(
                                onClick = onInstallUpdate,
                                enabled = updateDownloadProgress == null,
                                colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                                shape = CircleShape,
                            ) {
                                Text(
                                    if (updateDownloadProgress != null) "Descargando..." else "Actualizar ahora",
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        } else {
                            Button(
                                onClick = {
                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(updateInfo.releaseUrl)))
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
                                shape = CircleShape,
                            ) {
                                Text("Abrir release", fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsCard(
    title: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    content: @Composable () -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(colors.bgElevated)
            .border(1.dp, colors.borderSubtle, RoundedCornerShape(16.dp))
            .padding(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(icon, null, tint = colors.accent, modifier = Modifier.size(20.dp))
            Text(title, color = colors.textPrimary, fontSize = 15.5.sp, fontWeight = FontWeight.ExtraBold)
        }
        Spacer(Modifier.height(8.dp))
        content()
    }
}

@Composable
fun SectionHeader(title: String) {
    val colors = LocalPlayAnyColors.current
    Text(
        text = title,
        color = colors.textPrimary,
        fontSize = 18.sp,
        fontWeight = FontWeight.ExtraBold,
        letterSpacing = (-0.3).sp,
    )
}

@Composable
fun TrackRowItem(
    track: Track,
    isCurrent: Boolean,
    isPlaying: Boolean,
    selectMode: Boolean = false,
    selected: Boolean = false,
    onClick: () -> Unit,
    onMoreClick: () -> Unit,
    trailingExtra: (@Composable () -> Unit)? = null,
) {
    val colors = LocalPlayAnyColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(11.dp))
            .background(if (isCurrent || selected) colors.accentDim else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selectMode) {
            Checkbox(
                checked = selected,
                onCheckedChange = { onClick() },
                colors = CheckboxDefaults.colors(checkedColor = colors.accent, checkmarkColor = colors.onAccent),
            )
        }
        TrackArtwork(
            coverUri = track.effectiveCoverUri,
            contentDescription = track.title,
            modifier = Modifier.size(48.dp),
            shape = RoundedCornerShape(8.dp),
        )
        Spacer(Modifier.width(11.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = track.title,
                color = if (isCurrent) colors.accent else colors.textPrimary,
                fontSize = 14.sp,
                fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(2.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                CodecBadge(codec = track.codec, label = track.codec)
                Text(
                    text = "${track.artist} · ${formatDuration(track.durationMs)}",
                    color = colors.textSecondary,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (track.liked && !selectMode) {
            Icon(
                imageVector = Icons.Rounded.Favorite,
                contentDescription = "Me gusta",
                tint = colors.accent,
                modifier = Modifier.size(16.dp).padding(end = 2.dp),
            )
        }
        trailingExtra?.invoke()
        if (!selectMode) {
            IconButton(onClick = onMoreClick, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Rounded.MoreVert, "Opciones", tint = colors.textMuted, modifier = Modifier.size(18.dp))
            }
        }
    }
}
