package com.neflim.playany.ui.components

import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.neflim.playany.model.CanvasClip
import com.neflim.playany.model.Track
import com.neflim.playany.model.formatDuration
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val LENGTHS_MS = listOf(5_000L, 10_000L, 15_000L, 30_000L)

/** Elegir qué parte del video se repite. El archivo original no se modifica. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CanvasClipSheet(
    track: Track,
    onSave: (CanvasClip?) -> Unit,
    onDismiss: () -> Unit,
) {
    val uri = track.canvasUri ?: return
    val colors = LocalPlayAnyColors.current
    val context = LocalContext.current

    // null = leyendo, 0 = no se puede recortar (por ejemplo un GIF)
    val durationMs by produceState<Long?>(initialValue = null, uri) {
        value = withContext(Dispatchers.IO) {
            val retriever = MediaMetadataRetriever()
            try {
                retriever.setDataSource(context, Uri.parse(uri))
                retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
            } catch (_: Exception) {
                0L
            } finally {
                runCatching { retriever.release() }
            }
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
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
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Parte del video que se repite", color = colors.textPrimary, fontSize = 17.sp, fontWeight = FontWeight.ExtraBold)
            val total = durationMs
            if (total == null) {
                Text("Leyendo el video…", color = colors.textSecondary, fontSize = 13.sp)
            } else if (total < 3_000L) {
                Text("Este video es muy corto o es un GIF: se repite entero.", color = colors.textSecondary, fontSize = 13.sp)
            } else {
                ClipEditor(uri, total, track.canvasClip, onSave)
            }
        }
    }
}

@Composable
private fun ClipEditor(uri: String, totalMs: Long, current: CanvasClip?, onSave: (CanvasClip?) -> Unit) {
    val colors = LocalPlayAnyColors.current
    // null = video completo
    var lengthMs by remember {
        mutableStateOf(
            if (current != null) current.lengthMs.coerceAtMost(totalMs)
            else 10_000L.takeIf { it < totalMs }
        )
    }
    var startMs by remember { mutableLongStateOf(current?.startMs ?: 0L) }
    fun clip(): CanvasClip? = lengthMs?.let { len ->
        CanvasClip(startMs.coerceIn(0L, (totalMs - len).coerceAtLeast(0L)), len)
    }
    var preview by remember { mutableStateOf(clip()) }

    Box(
        Modifier
            .fillMaxWidth()
            .aspectRatio(16f / 9f)
            .clip(RoundedCornerShape(14.dp))
            .background(Color.Black),
    ) {
        LoopingCanvasVideo(uri, isPlaying = true, clip = preview, modifier = Modifier.fillMaxSize())
    }

    Row(
        Modifier.horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        (LENGTHS_MS.filter { it < totalMs } + null).forEach { option ->
            FilterChip(
                selected = lengthMs == option,
                onClick = {
                    lengthMs = option
                    preview = clip()
                },
                label = { Text(if (option == null) "Completo" else "${option / 1000} s") },
                colors = FilterChipDefaults.filterChipColors(
                    labelColor = colors.textSecondary,
                    selectedContainerColor = colors.accent,
                    selectedLabelColor = colors.onAccent,
                ),
            )
        }
    }

    lengthMs?.let { len ->
        val maxStart = (totalMs - len).coerceAtLeast(1L)
        val start = startMs.coerceIn(0L, maxStart)
        Text(
            "Desde ${formatDuration(start)} hasta ${formatDuration(start + len)}",
            color = colors.textPrimary,
            fontSize = 13.5.sp,
        )
        Slider(
            value = start.toFloat(),
            onValueChange = { startMs = it.toLong() },
            onValueChangeFinished = { preview = clip() },
            valueRange = 0f..maxStart.toFloat(),
            colors = SliderDefaults.colors(thumbColor = colors.accent, activeTrackColor = colors.accent),
        )
    }

    Button(
        onClick = { onSave(clip()) },
        shape = CircleShape,
        colors = ButtonDefaults.buttonColors(containerColor = colors.accent, contentColor = colors.onAccent),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text("Guardar", fontWeight = FontWeight.Bold)
    }
}
