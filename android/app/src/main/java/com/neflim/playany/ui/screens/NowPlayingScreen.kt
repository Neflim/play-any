package com.neflim.playany.ui.screens

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.VideoLibrary
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import com.neflim.playany.model.PlaybackUiState
import com.neflim.playany.model.RepeatModeOption
import com.neflim.playany.model.Track
import com.neflim.playany.model.formatDuration
import com.neflim.playany.ui.components.CodecBadge
import com.neflim.playany.ui.components.LoopingCanvasVideo
import com.neflim.playany.ui.components.TrackArtwork
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToLong
import kotlin.math.sin

private const val ARC_START_DEG = 135f
private const val ARC_SWEEP_DEG = 270f

@Composable
fun FullscreenNowPlayingScreen(
    track: Track,
    playback: PlaybackUiState,
    startInVinylMode: Boolean,
    onClose: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
    onPrev: () -> Unit,
    onSeek: (Long) -> Unit,
    onToggleShuffle: () -> Unit,
    onCycleRepeat: () -> Unit,
    onToggleLike: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onOpenQueue: () -> Unit,
    onOpenEq: () -> Unit,
    onOpenTrackMenu: () -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    val context = LocalContext.current
    // Si la canción tiene video se muestra directo; si tocás Vinilo o Canvas, se respeta tu elección
    var chosenVinyl by remember(startInVinylMode) { mutableStateOf<Boolean?>(null) }
    var canvasFailed by remember(track.canvasUri) { mutableStateOf(false) }
    val hasCanvas = !track.canvasUri.isNullOrBlank() && !canvasFailed
    val vinylView = chosenVinyl ?: (startInVinylMode && !hasCanvas)
    val showCanvasBg = !vinylView && hasCanvas

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xFF080706)),
    ) {
        // Ambient background: Looping Canvas video (in modern mode) or blurred cover glow
        if (showCanvasBg) {
            LoopingCanvasVideo(
                videoUri = track.canvasUri!!,
                isPlaying = playback.isPlaying,
                modifier = Modifier.fillMaxSize(),
                clip = track.canvasClip,
                onError = { canvasFailed = true },
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            listOf(
                                Color(0x99000000),
                                Color(0x33000000),
                                Color(0x66000000),
                                Color(0xEC000000),
                            )
                        )
                    )
            )
        } else {
            if (!track.effectiveCoverUri.isNullOrBlank()) {
                AsyncImage(
                    model = ImageRequest.Builder(context)
                        .data(track.effectiveCoverUri)
                        .crossfade(true)
                        .build(),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .fillMaxSize()
                        .blur(46.dp)
                        .graphicsLayer { alpha = 0.36f },
                )
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.radialGradient(
                            colors = listOf(
                                colors.ambient.copy(alpha = 0.24f),
                                Color(0xCC090807),
                                Color(0xF5050404),
                            )
                        )
                    )
            )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            // Top bar
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                IconButton(
                    onClick = onClose,
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(Color(0x26FFFFFF)),
                ) {
                    Icon(Icons.Rounded.KeyboardArrowDown, "Cerrar", tint = Color.White)
                }

                // Switch seamlessly between Spinning Vinyl & Modern/Canvas right inside Now Playing
                Row(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(Color(0x22FFFFFF))
                        .border(1.dp, Color(0x28FFFFFF), CircleShape)
                        .padding(3.dp),
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    PlayerModePill(
                        label = "Vinilo",
                        icon = Icons.Rounded.Album,
                        selected = vinylView,
                        onClick = { chosenVinyl = true },
                    )
                    PlayerModePill(
                        label = if (hasCanvas) "Canvas" else "Portada",
                        icon = Icons.Rounded.VideoLibrary,
                        selected = !vinylView,
                        onClick = { chosenVinyl = false },
                    )
                }

                IconButton(
                    onClick = onOpenTrackMenu,
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(Color(0x26FFFFFF)),
                ) {
                    Icon(Icons.Rounded.MoreVert, "Opciones", tint = Color.White)
                }
            }

            // Center Stage: Either Interactive Spinning Vinyl + Circular Arc OR Modern Cover + Slider
            if (vinylView) {
                InteractiveVinylTurntable(
                    track = track,
                    playback = playback,
                    onSeek = onSeek,
                    onTogglePlayPause = onTogglePlayPause,
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                )
            } else {
                ModernCoverStage(
                    track = track,
                    playback = playback,
                    hasCanvas = showCanvasBg,
                    onSeek = onSeek,
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                )
            }

            // Track Metadata + Like
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        CodecBadge(codec = track.codec, label = track.qualityBadge)
                        if (vinylView) {
                            Text(
                                text = "Girá el disco o el anillo",
                                color = Color.White.copy(alpha = 0.56f),
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = track.title,
                        color = Color.White,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Black,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = "${track.artist} · ${track.album}",
                        color = Color.White.copy(alpha = 0.74f),
                        fontSize = 14.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = onToggleLike) {
                    Icon(
                        imageVector = if (track.liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                        contentDescription = "Me gusta",
                        tint = if (track.liked) colors.accent else Color.White.copy(alpha = 0.85f),
                        modifier = Modifier.size(28.dp),
                    )
                }
            }

            Spacer(Modifier.height(14.dp))

            // Transport controls row
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onToggleShuffle) {
                    Icon(
                        Icons.Rounded.Shuffle,
                        contentDescription = "Aleatorio",
                        tint = if (playback.shuffleEnabled) colors.accent else Color.White.copy(alpha = 0.7f),
                        modifier = Modifier.size(24.dp),
                    )
                }
                IconButton(onClick = onPrev, modifier = Modifier.size(48.dp)) {
                    Icon(
                        Icons.Rounded.SkipPrevious,
                        contentDescription = "Anterior",
                        tint = Color.White,
                        modifier = Modifier.size(34.dp),
                    )
                }
                Box(
                    modifier = Modifier
                        .size(66.dp)
                        .clip(CircleShape)
                        .background(Color.White)
                        .clickable(onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = if (playback.isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                        contentDescription = "Reproducir / Pausar",
                        tint = Color(0xFF0A0A0D),
                        modifier = Modifier.size(36.dp),
                    )
                }
                IconButton(onClick = onNext, modifier = Modifier.size(48.dp)) {
                    Icon(
                        Icons.Rounded.SkipNext,
                        contentDescription = "Siguiente",
                        tint = Color.White,
                        modifier = Modifier.size(34.dp),
                    )
                }
                IconButton(onClick = onCycleRepeat) {
                    Icon(
                        imageVector = if (playback.repeatMode == RepeatModeOption.ONE) Icons.Rounded.RepeatOne else Icons.Rounded.Repeat,
                        contentDescription = "Repetir",
                        tint = if (playback.repeatMode != RepeatModeOption.OFF) colors.accent else Color.White.copy(alpha = 0.7f),
                        modifier = Modifier.size(24.dp),
                    )
                }
            }

            Spacer(Modifier.height(10.dp))

            // Secondary actions bar: Playlist · EQ · Queue
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 6.dp),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                SmallActionChip(Icons.AutoMirrored.Rounded.PlaylistAdd, "Playlist", onAddToPlaylist)
                SmallActionChip(Icons.Rounded.Equalizer, "Ecualizador", onOpenEq)
                SmallActionChip(Icons.AutoMirrored.Rounded.QueueMusic, "Cola", onOpenQueue)
            }
        }
    }
}

@Composable
private fun InteractiveVinylTurntable(
    track: Track,
    playback: PlaybackUiState,
    onSeek: (Long) -> Unit,
    onTogglePlayPause: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalPlayAnyColors.current
    val durationMs = playback.durationMs.takeIf { it > 0L } ?: track.durationMs.coerceAtLeast(1L)

    // Rotational physics state (60fps smooth turntable inertia)
    var rotationDeg by remember { mutableFloatStateOf(0f) }
    var angularVel by remember { mutableFloatStateOf(0f) }
    var scrubbingArc by remember { mutableStateOf(false) }
    var scrubbingDisc by remember { mutableStateOf(false) }
    var scrubMs by remember { mutableLongStateOf(playback.positionMs) }
    var scrubDeltaSecs by remember { mutableLongStateOf(0L) }

    val latestIsPlaying by rememberUpdatedState(playback.isPlaying)
    val latestDurationMs by rememberUpdatedState(durationMs)
    val latestPositionMs by rememberUpdatedState(playback.positionMs)
    val latestOnSeek by rememberUpdatedState(onSeek)
    val latestOnTogglePlay by rememberUpdatedState(onTogglePlayPause)

    // Only run VSync frame loop while playing or coasting to stop (0% GPU/CPU when paused!)
    LaunchedEffect(playback.isPlaying) {
        if (!playback.isPlaying && abs(angularVel) < 0.05f) {
            angularVel = 0f
            return@LaunchedEffect
        }
        var lastNanos = 0L
        while (latestIsPlaying || abs(angularVel) >= 0.05f) {
            withFrameNanos { frameNanos ->
                if (lastNanos == 0L) {
                    lastNanos = frameNanos
                    return@withFrameNanos
                }
                val dt = ((frameNanos - lastNanos) / 1_000_000_000f).coerceIn(0f, 0.05f)
                lastNanos = frameNanos
                if (!scrubbingDisc) {
                    val targetVel = if (latestIsPlaying) 38f else 0f
                    val blend = (dt * if (latestIsPlaying) 4.8f else 5.8f).coerceAtMost(1f)
                    angularVel += (targetVel - angularVel) * blend
                    if (abs(angularVel) < 0.05f && targetVel == 0f) angularVel = 0f
                    rotationDeg = (rotationDeg + angularVel * dt) % 360f
                }
            }
        }
    }

    val tonearmAngle by animateFloatAsState(
        targetValue = if (playback.isPlaying) 19f else -14f,
        animationSpec = tween(durationMillis = 620, easing = FastOutSlowInEasing),
        label = "tonearm",
    )

    val displayPosMs = if (scrubbingArc || scrubbingDisc) scrubMs else playback.positionMs
    val progressRatio = (displayPosMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
    val remainingMs = (durationMs - displayPosMs).coerceAtLeast(0L)

    BoxWithConstraints(
        modifier = modifier,
        contentAlignment = Alignment.Center,
    ) {
        val stageSize = minOf(maxWidth, maxHeight, 360.dp)
        val discSize = stageSize * 0.76f

        Box(
            modifier = Modifier
                .size(stageSize)
                .pointerInput(track.id) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        val cx = size.width / 2f
                        val cy = size.height / 2f
                        val discRadius = (size.width * 0.76f) / 2f
                        val dist = hypot(down.position.x - cx, down.position.y - cy)
                        val dur = latestDurationMs

                        if (dist >= discRadius * 0.90f) {
                            // 1. Circular Arc Drag Scrubbing (punta a punta 270°)
                            scrubbingArc = true
                            scrubDeltaSecs = 0L
                            var curRatio = pointerToArcRatio(down.position.x, down.position.y, cx, cy)
                            scrubMs = (curRatio * dur).roundToLong()
                            down.consume()

                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) {
                                    change.consume()
                                    break
                                }
                                curRatio = pointerToArcRatio(change.position.x, change.position.y, cx, cy)
                                scrubMs = (curRatio * dur).roundToLong()
                                change.consume()
                            }
                            scrubbingArc = false
                            latestOnSeek(scrubMs)
                        } else {
                            // 2. Direct Vinyl Disc / Album Cover Rotational Scrubbing
                            scrubbingDisc = true
                            val startPosMs = latestPositionMs
                            scrubMs = startPosMs
                            scrubDeltaSecs = 0L
                            var lastAngle = atan2(down.position.y - cy, down.position.x - cx)
                            var totalAngleMoved = 0f
                            down.consume()

                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) {
                                    change.consume()
                                    break
                                }
                                val currAngle = atan2(change.position.y - cy, change.position.x - cx)
                                var delta = currAngle - lastAngle
                                if (delta > PI.toFloat()) delta -= (2.0 * PI).toFloat()
                                if (delta < -PI.toFloat()) delta += (2.0 * PI).toFloat()
                                lastAngle = currAngle
                                totalAngleMoved += abs(delta)

                                // Rotate the vinyl live under the user's finger!
                                rotationDeg = (rotationDeg + Math.toDegrees(delta.toDouble()).toFloat()) % 360f

                                // 1 full turn = 25% of song (clamped to 24..60s for natural feel)
                                val msPerTurn = (dur * 0.25f).coerceIn(24_000f, 60_000f)
                                val nextMs = (scrubMs + (delta / (2.0 * PI).toFloat()) * msPerTurn)
                                    .roundToLong()
                                    .coerceIn(0L, dur)
                                scrubMs = nextMs
                                scrubDeltaSecs = (nextMs - startPosMs) / 1000L
                                change.consume()
                            }
                            scrubbingDisc = false
                            if (totalAngleMoved >= 0.08f && abs(scrubMs - startPosMs) >= 400L) {
                                latestOnSeek(scrubMs)
                            } else {
                                // Quick tap on the circular vinyl cover toggles Play/Pause!
                                latestOnTogglePlay()
                            }
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            // Circular 270° Progress Ring (punta a punta) + Glowing Thumb
            Canvas(modifier = Modifier.fillMaxSize()) {
                val strokePx = 6.5.dp.toPx()
                val inset = 16.dp.toPx()
                val arcSize = Size(size.width - inset * 2f, size.height - inset * 2f)
                val topLeft = Offset(inset, inset)

                // Track arc
                drawArc(
                    color = Color.White.copy(alpha = 0.15f),
                    startAngle = ARC_START_DEG,
                    sweepAngle = ARC_SWEEP_DEG,
                    useCenter = false,
                    topLeft = topLeft,
                    size = arcSize,
                    style = Stroke(width = strokePx, cap = StrokeCap.Round),
                )

                // Active progress arc
                if (progressRatio > 0.001f) {
                    drawArc(
                        brush = Brush.sweepGradient(
                            colors = listOf(colors.accent, colors.vinylArcEnd, colors.accent),
                        ),
                        startAngle = ARC_START_DEG,
                        sweepAngle = ARC_SWEEP_DEG * progressRatio,
                        useCenter = false,
                        topLeft = topLeft,
                        size = arcSize,
                        style = Stroke(width = strokePx, cap = StrokeCap.Round),
                    )
                }

                // Thumb position at tip of progress arc
                val rad = Math.toRadians((ARC_START_DEG + ARC_SWEEP_DEG * progressRatio).toDouble())
                val r = arcSize.width / 2f
                val tx = center.x + (r * cos(rad)).toFloat()
                val ty = center.y + (r * sin(rad)).toFloat()

                drawCircle(
                    color = colors.accent.copy(alpha = 0.30f),
                    radius = 14.dp.toPx(),
                    center = Offset(tx, ty),
                )
                drawCircle(
                    color = Color.White,
                    radius = 7.5.dp.toPx(),
                    center = Offset(tx, ty),
                )
                drawCircle(
                    color = colors.accent,
                    radius = 7.5.dp.toPx(),
                    center = Offset(tx, ty),
                    style = Stroke(width = 2.8.dp.toPx()),
                )
            }

            // Spinning Vinyl Record + Circular Album Cover
            Box(
                modifier = Modifier
                    .size(discSize)
                    .graphicsLayer {
                        scaleX = if (scrubbingDisc) 0.98f else 1f
                        scaleY = if (scrubbingDisc) 0.98f else 1f
                    }
                    .clip(CircleShape)
                    .background(Color(0xFF0C0C0F)),
                contentAlignment = Alignment.Center,
            ) {
                // Rotating vinyl grooves + circular album cover
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer { rotationZ = rotationDeg },
                    contentAlignment = Alignment.Center,
                ) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val maxR = size.minDimension / 2f
                        drawCircle(color = Color(0xFF0E0E12), radius = maxR)
                        var r = maxR * 0.66f
                        while (r < maxR - 2.dp.toPx()) {
                            drawCircle(
                                color = Color.White.copy(alpha = 0.055f),
                                radius = r,
                                style = Stroke(width = 1.dp.toPx()),
                            )
                            r += 4.dp.toPx()
                        }
                        drawCircle(
                            color = Color.White.copy(alpha = 0.14f),
                            radius = maxR - 1.dp.toPx(),
                            style = Stroke(width = 1.2.dp.toPx()),
                        )
                    }

                    // Circular Album Cover inside the Vinyl Label
                    Box(
                        modifier = Modifier
                            .fillMaxSize(0.64f)
                            .clip(CircleShape)
                            .border(3.dp, Color(0xCC000000), CircleShape),
                        contentAlignment = Alignment.Center,
                    ) {
                        TrackArtwork(
                            coverUri = track.effectiveCoverUri,
                            contentDescription = track.title,
                            modifier = Modifier.fillMaxSize(),
                            shape = CircleShape,
                            iconSize = 48.dp,
                        )
                    }
                }

                // Stationary specular light sheen on top of spinning vinyl
                Canvas(modifier = Modifier.fillMaxSize()) {
                    drawCircle(
                        brush = Brush.sweepGradient(
                            0.0f to Color.White.copy(alpha = 0.11f),
                            0.12f to Color.Transparent,
                            0.46f to Color.Transparent,
                            0.58f to Color.White.copy(alpha = 0.08f),
                            0.70f to Color.Transparent,
                            1.0f to Color.White.copy(alpha = 0.11f),
                        )
                    )
                    // Metallic center spindle pin
                    drawCircle(color = Color(0xE00A0A0D), radius = 11.dp.toPx())
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(Color(0xFFF4F4F5), Color(0xFF71717A), Color(0xFF27272A)),
                            center = Offset(center.x - 2.dp.toPx(), center.y - 2.dp.toPx()),
                            radius = 9.dp.toPx(),
                        ),
                        radius = 7.5.dp.toPx(),
                    )
                }

                // Live floating scrub badge while spinning the disc or dragging the ring
                AnimatedVisibility(
                    visible = scrubbingArc || scrubbingDisc,
                    enter = fadeIn(tween(100)),
                    exit = fadeOut(tween(150)),
                ) {
                    val text = if (scrubbingDisc) {
                        val sign = if (scrubDeltaSecs >= 0) "+" else "-"
                        "${formatDuration(scrubMs)} ($sign${abs(scrubDeltaSecs)}s)"
                    } else {
                        formatDuration(scrubMs)
                    }
                    Text(
                        text = text,
                        color = Color.White,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.ExtraBold,
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(Color(0xDF0D0B09))
                            .border(1.2.dp, colors.accent, CircleShape)
                            .padding(horizontal = 14.dp, vertical = 6.dp),
                    )
                }
            }

            // Minimalist Animated Brushed-Metal Tonearm on top-right
            Canvas(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = 14.dp, end = 6.dp)
                    .size(width = 68.dp, height = 144.dp),
            ) {
                val pivot = Offset(size.width - 18.dp.toPx(), 18.dp.toPx())
                rotate(degrees = tonearmAngle, pivot = pivot) {
                    // Arm rod
                    drawLine(
                        color = Color(0xFFD4D4D8),
                        start = pivot,
                        end = Offset(pivot.x - 16.dp.toPx(), pivot.y + 92.dp.toPx()),
                        strokeWidth = 3.5.dp.toPx(),
                        cap = StrokeCap.Round,
                    )
                    // Headshell cartridge
                    drawLine(
                        color = colors.accent,
                        start = Offset(pivot.x - 16.dp.toPx(), pivot.y + 88.dp.toPx()),
                        end = Offset(pivot.x - 28.dp.toPx(), pivot.y + 106.dp.toPx()),
                        strokeWidth = 7.dp.toPx(),
                        cap = StrokeCap.Round,
                    )
                }
                // Pivot base
                drawCircle(color = Color(0xFF3F3F46), radius = 12.dp.toPx(), center = pivot)
                drawCircle(color = Color(0xFFE4E4E7), radius = 5.dp.toPx(), center = pivot)
            }

            // Punta a punta circular timestamps (bottom-left elapsed & bottom-right remaining)
            Row(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(0.76f)
                    .padding(bottom = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = formatDuration(displayPosMs),
                    color = Color.White.copy(alpha = 0.85f),
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "-${formatDuration(remainingMs)}",
                    color = Color.White.copy(alpha = 0.85f),
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.End,
                )
            }
        }
    }
}

@Composable
private fun ModernCoverStage(
    track: Track,
    playback: PlaybackUiState,
    hasCanvas: Boolean,
    onSeek: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalPlayAnyColors.current
    val durationMs = playback.durationMs.takeIf { it > 0L } ?: track.durationMs.coerceAtLeast(1L)
    var dragging by remember { mutableStateOf(false) }
    var dragRatio by remember { mutableFloatStateOf(0f) }

    val ratio = if (dragging) {
        dragRatio
    } else {
        (playback.positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
    }
    val curMs = (ratio * durationMs).roundToLong()

    Column(
        modifier = modifier.padding(vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        if (!hasCanvas) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentAlignment = Alignment.Center,
            ) {
                TrackArtwork(
                    coverUri = track.effectiveCoverUri,
                    contentDescription = track.title,
                    modifier = Modifier
                        .fillMaxWidth(0.84f)
                        .aspectRatio(1f),
                    shape = RoundedCornerShape(20.dp),
                    iconSize = 64.dp,
                )
            }
        } else {
            Spacer(Modifier.weight(1f))
        }

        Column(modifier = Modifier.fillMaxWidth()) {
            Slider(
                value = ratio,
                onValueChange = {
                    dragging = true
                    dragRatio = it
                },
                onValueChangeFinished = {
                    dragging = false
                    onSeek((dragRatio * durationMs).roundToLong())
                },
                colors = SliderDefaults.colors(
                    thumbColor = Color.White,
                    activeTrackColor = colors.accent,
                    inactiveTrackColor = Color.White.copy(alpha = 0.22f),
                ),
                modifier = Modifier.fillMaxWidth(),
            )
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(formatDuration(curMs), color = Color.White.copy(alpha = 0.78f), fontSize = 11.5.sp)
                Text("-${formatDuration((durationMs - curMs).coerceAtLeast(0L))}", color = Color.White.copy(alpha = 0.78f), fontSize = 11.5.sp)
            }
        }
    }
}

@Composable
private fun PlayerModePill(
    label: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val colors = LocalPlayAnyColors.current
    Row(
        modifier = Modifier
            .clip(CircleShape)
            .background(if (selected) colors.accent else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = if (selected) colors.onAccent else Color.White.copy(alpha = 0.8f),
            modifier = Modifier.size(15.dp),
        )
        Text(
            text = label,
            color = if (selected) colors.onAccent else Color.White.copy(alpha = 0.85f),
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
        )
    }
}

@Composable
private fun SmallActionChip(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .clip(CircleShape)
            .background(Color(0x1CFFFFFF))
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(icon, null, tint = Color.White.copy(alpha = 0.85f), modifier = Modifier.size(16.dp))
        Text(label, color = Color.White.copy(alpha = 0.9f), fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
    }
}

private fun pointerToArcRatio(x: Float, y: Float, cx: Float, cy: Float): Float {
    val angleDeg = ((Math.toDegrees(atan2((y - cy).toDouble(), (x - cx).toDouble())) + 360.0) % 360.0).toFloat()
    val rel = (angleDeg - ARC_START_DEG + 360f) % 360f
    return if (rel <= ARC_SWEEP_DEG) {
        (rel / ARC_SWEEP_DEG).coerceIn(0f, 1f)
    } else {
        if (rel < ARC_SWEEP_DEG + 45f) 1f else 0f
    }
}
