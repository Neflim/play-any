package com.neflim.playany.ui.components

import android.graphics.Matrix
import android.net.Uri
import android.os.Build
import android.view.TextureView
import android.view.ViewGroup
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.exoplayer.ExoPlayer
import coil.ImageLoader
import coil.compose.AsyncImage
import coil.decode.GifDecoder
import coil.decode.ImageDecoderDecoder
import coil.request.ImageRequest
import com.neflim.playany.model.CanvasClip
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun TrackArtwork(
    coverUri: String?,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(10.dp),
    iconSize: Dp = 24.dp,
) {
    val colors = LocalPlayAnyColors.current
    val context = LocalContext.current

    Box(
        modifier = modifier
            .clip(shape)
            .background(
                Brush.linearGradient(
                    listOf(colors.bgElevated, colors.bgPanel)
                )
            ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = Icons.Rounded.MusicNote,
            contentDescription = null,
            tint = colors.textMuted,
            modifier = Modifier.size(iconSize),
        )
        if (!coverUri.isNullOrBlank()) {
            AsyncImage(
                model = ImageRequest.Builder(context)
                    .data(coverUri)
                    .crossfade(true)
                    .build(),
                contentDescription = contentDescription,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

@Composable
fun PlaylistArtwork(
    customCoverUri: String?,
    collageUris: List<String>,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(12.dp),
) {
    if (!customCoverUri.isNullOrBlank()) {
        TrackArtwork(coverUri = customCoverUri, contentDescription = null, modifier = modifier, shape = shape)
        return
    }
    if (collageUris.size >= 4) {
        Box(modifier = modifier.clip(shape)) {
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.weight(1f).fillMaxWidth()) {
                    TrackArtwork(collageUris[0], null, Modifier.weight(1f).fillMaxHeight(), RoundedCornerShape(0.dp), 16.dp)
                    TrackArtwork(collageUris[1], null, Modifier.weight(1f).fillMaxHeight(), RoundedCornerShape(0.dp), 16.dp)
                }
                Row(Modifier.weight(1f).fillMaxWidth()) {
                    TrackArtwork(collageUris[2], null, Modifier.weight(1f).fillMaxHeight(), RoundedCornerShape(0.dp), 16.dp)
                    TrackArtwork(collageUris[3], null, Modifier.weight(1f).fillMaxHeight(), RoundedCornerShape(0.dp), 16.dp)
                }
            }
        }
    } else {
        TrackArtwork(
            coverUri = collageUris.firstOrNull(),
            contentDescription = null,
            modifier = modifier,
            shape = shape,
        )
    }
}

@Composable
fun CodecBadge(
    codec: String,
    label: String = codec,
    modifier: Modifier = Modifier,
) {
    val colors = LocalPlayAnyColors.current
    val (bg, fg, border) = when (codec) {
        "FLAC" -> Triple(Color(0x28F5B942), colors.gold, Color(0x55F5B942))
        "OPUS" -> Triple(colors.accentDim, colors.accent, colors.accent.copy(alpha = 0.42f))
        "WAV" -> Triple(Color(0x262DD4BF), Color(0xFF2DD4BF), Color(0x502DD4BF))
        else -> Triple(Color(0x16FFFFFF), colors.textSecondary, Color(0x24FFFFFF))
    }

    Text(
        text = label,
        color = fg,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.4.sp,
        modifier = modifier
            .clip(RoundedCornerShape(5.dp))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(5.dp))
            .padding(horizontal = 7.dp, vertical = 2.dp),
    )
}

@Composable
fun LoopingCanvasVideo(
    videoUri: String,
    isPlaying: Boolean,
    modifier: Modifier = Modifier,
    clip: CanvasClip? = null,
    onError: () -> Unit = {},
) {
    val context = LocalContext.current
    val currentOnError by rememberUpdatedState(onError)

    val isGif by produceState<Boolean?>(initialValue = null, videoUri) {
        value = withContext(Dispatchers.IO) {
            runCatching { context.contentResolver.getType(Uri.parse(videoUri)) }.getOrNull() == "image/gif"
        }
    }
    if (isGif == null) return
    if (isGif == true) {
        val gifLoader = remember {
            ImageLoader.Builder(context).components {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) add(ImageDecoderDecoder.Factory())
                else add(GifDecoder.Factory())
            }.build()
        }
        DisposableEffect(gifLoader) { onDispose { gifLoader.shutdown() } }
        AsyncImage(
            model = videoUri,
            imageLoader = gifLoader,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            onError = { currentOnError() },
            modifier = modifier,
        )
        return
    }

    val videoPlayer = remember(videoUri, clip) {
        ExoPlayer.Builder(context).build().apply {
            volume = 0f
            // El video va mudo: ni siquiera se decodifica su audio
            trackSelectionParameters = trackSelectionParameters.buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, true)
                .build()
            repeatMode = Player.REPEAT_MODE_ONE
            val item = MediaItem.Builder().setUri(Uri.parse(videoUri))
            if (clip != null) {
                item.setClippingConfiguration(
                    MediaItem.ClippingConfiguration.Builder()
                        .setStartPositionMs(clip.startMs)
                        .setEndPositionMs(clip.startMs + clip.lengthMs)
                        .build()
                )
            }
            setMediaItem(item.build())
            addListener(object : Player.Listener {
                override fun onPlayerError(error: PlaybackException) = currentOnError()
            })
            prepare()
        }
    }

    // Con la app en segundo plano la música sigue, pero el video se frena para no gastar batería
    val lifecycleState by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    val visible = lifecycleState.isAtLeast(Lifecycle.State.STARTED)
    LaunchedEffect(isPlaying, visible, videoPlayer) {
        videoPlayer.playWhenReady = isPlaying && visible
    }

    DisposableEffect(videoPlayer) {
        onDispose { videoPlayer.release() }
    }

    key(videoPlayer) { AndroidView(
        factory = { ctx ->
            val tv = TextureView(ctx).apply {
                layoutParams = ViewGroup.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                )
            }
            val applyCenterCrop = { vw: Int, vh: Int ->
                if (vw > 0 && vh > 0 && tv.width > 0 && tv.height > 0) {
                    val viewRatio = tv.width.toFloat() / tv.height.toFloat()
                    val videoRatio = vw.toFloat() / vh.toFloat()
                    val sx = if (videoRatio > viewRatio) videoRatio / viewRatio else 1f
                    val sy = if (videoRatio < viewRatio) viewRatio / videoRatio else 1f
                    val matrix = Matrix().apply {
                        setScale(sx, sy, tv.width / 2f, tv.height / 2f)
                    }
                    tv.setTransform(matrix)
                }
            }
            videoPlayer.addListener(object : Player.Listener {
                override fun onVideoSizeChanged(videoSize: VideoSize) {
                    applyCenterCrop(videoSize.width, videoSize.height)
                }
            })
            tv.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
                val vs = videoPlayer.videoSize
                applyCenterCrop(vs.width, vs.height)
            }
            videoPlayer.setVideoTextureView(tv)
            tv
        },
        modifier = modifier,
    ) }
}
