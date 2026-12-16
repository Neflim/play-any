package com.neflim.playany.ui.components

import android.graphics.Matrix
import android.net.Uri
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
import androidx.compose.runtime.remember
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
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.exoplayer.ExoPlayer
import coil.compose.AsyncImage
import coil.request.ImageRequest
import com.neflim.playany.ui.theme.LocalPlayAnyColors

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
) {
    val context = LocalContext.current
    val videoPlayer = remember(videoUri) {
        ExoPlayer.Builder(context).build().apply {
            volume = 0f
            repeatMode = Player.REPEAT_MODE_ONE
            setMediaItem(MediaItem.fromUri(Uri.parse(videoUri)))
            prepare()
            playWhenReady = isPlaying
        }
    }

    LaunchedEffect(isPlaying, videoPlayer) {
        videoPlayer.playWhenReady = isPlaying
    }

    DisposableEffect(videoPlayer) {
        onDispose { videoPlayer.release() }
    }

    AndroidView(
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
    )
}
