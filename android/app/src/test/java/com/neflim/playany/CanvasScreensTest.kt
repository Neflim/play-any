package com.neflim.playany

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.test.core.app.ApplicationProvider
import com.neflim.playany.data.PersistedUserState
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.model.AndroidPalette
import com.neflim.playany.model.CanvasClip
import com.neflim.playany.model.PlaybackUiState
import com.neflim.playany.model.Track
import com.neflim.playany.ui.screens.FullscreenNowPlayingScreen
import com.neflim.playany.ui.screens.SettingsScreen
import com.neflim.playany.ui.theme.LocalPlayAnyColors
import com.neflim.playany.ui.theme.PlayAnyTheme
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowLooper
import java.io.File
import java.util.concurrent.TimeUnit

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h850dp-xhdpi")
class CanvasScreensTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    private fun capture(name: String, content: @Composable () -> Unit) {
        shadowOf(context.packageManager).addActivityIfNotPresent(ComponentName(context, ComponentActivity::class.java))
        val controller = Robolectric.buildActivity(ComponentActivity::class.java).setup()
        controller.get().setContent {
            PlayAnyTheme(palette = AndroidPalette.EMERALD, adaptiveColorArgb = 0xFF1ED760) {
                Box(Modifier.background(LocalPlayAnyColors.current.bgRoot)) { content() }
            }
        }
        ShadowLooper.idleMainLooper(500, TimeUnit.MILLISECONDS)
        val view = controller.get().window.decorView
        val bmp = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(bmp))
        val dir = File("build/capturas").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
        controller.pause().stop().destroy()
    }

    @Test
    fun canvasSettingsSurviveARestart() {
        val state = PersistedUserState(
            customTrackCanvases = mapOf(3L to "content://video/3"),
            canvasFolderUri = "content://com.android.externalstorage.documents/tree/primary%3AMovies%2FCanvas",
            disabledAutoCanvasIds = setOf(8L),
            canvasClips = mapOf(3L to CanvasClip(12_000L, 10_000L)),
        )
        UserStateStore(context).save(state)
        assertEquals(state, UserStateStore(context).load())
    }

    @Test
    fun capturesSettingsAndPlayer() {
        val folder = "content://com.android.externalstorage.documents/tree/primary%3AMovies%2FCanvas"
        capture("config-videos") {
            SettingsScreen(
                userState = PersistedUserState(canvasFolderUri = folder),
                detectedFolders = emptyList(), trackCount = 120, updateInfo = null, checkingUpdates = false,
                updateDownloadProgress = null, onSelectLayout = {}, onSelectPalette = {}, onUpdateEq = { _, _ -> },
                onPickFolder = {}, onAddFolder = {}, onRemoveFolder = {}, onToggleSubfolders = {},
                onToggleExcludeJunk = {}, onRescan = {}, onCheckUpdates = {}, onInstallUpdate = {},
                tracksWithVideo = 34, onPickCanvasFolder = {}, onRemoveCanvasFolder = {},
                bottomPadding = PaddingValues(),
            )
        }
        val track = Track(1L, "content://a/1", "Una canción", "Artista", "Álbum", 200_000L, "OPUS", 160, 1L, null)
        for ((name, t) in listOf("player-sin-video" to track, "player-con-video" to track.copy(canvasUri = "content://v/1"))) {
            capture(name) {
                FullscreenNowPlayingScreen(
                    track = t, playback = PlaybackUiState(currentTrackId = 1L, durationMs = 200_000L),
                    startInVinylMode = true, onClose = {}, onTogglePlayPause = {}, onNext = {}, onPrev = {},
                    onSeek = {}, onToggleShuffle = {}, onCycleRepeat = {}, onToggleLike = {}, onAddToPlaylist = {},
                    onOpenQueue = {}, onOpenEq = {}, onOpenTrackMenu = {},
                )
            }
        }
    }
}
