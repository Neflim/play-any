package com.neflim.playany

import android.app.Application
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.TextView
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.test.core.app.ApplicationProvider
import com.neflim.playany.data.PlaybackResumeStore
import com.neflim.playany.data.ResumeItem
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.player.PlayAnyPlaybackService
import com.neflim.playany.widget.PlayAnyWidgetProvider
import com.neflim.playany.widget.WidgetSize
import com.neflim.playany.widget.WidgetTrackSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h850dp-xxhdpi")
class WidgetTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    private val song = WidgetTrackSnapshot(
        trackId = 7L,
        title = "Una canción de prueba",
        artist = "Artista, Invitado",
        codec = "OPUS",
        positionMs = 116_000L,
        durationMs = 236_000L,
        hasTrack = true,
    )

    private fun items(count: Int) = (1..count).map {
        ResumeItem("$it", "content://media/external/audio/media/$it", "Tema $it", "Artista", "Álbum", "OPUS", null, 200_000L)
    }

    /** Miniatura 16:9 como las de YouTube: la tapa cuadrada va al medio, con relleno gris a los costados. */
    private fun youtubeThumbnail(): Bitmap {
        val bmp = Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        c.drawColor(Color.GRAY)
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        p.shader = LinearGradient(280f, 0f, 1000f, 720f, 0xFFB3261E.toInt(), 0xFF3A0CA3.toInt(), Shader.TileMode.CLAMP)
        c.drawRect(280f, 0f, 1000f, 720f, p)
        p.shader = null
        p.color = Color.WHITE
        c.drawCircle(640f, 360f, 190f, p)
        return bmp
    }

    private fun inflate(size: WidgetSize, snap: WidgetTrackSnapshot, widthDp: Int, heightDp: Int, cover: Bitmap?): View {
        val density = context.resources.displayMetrics.density
        val parent = FrameLayout(context)
        val view = PlayAnyWidgetProvider.buildRemoteViews(context, snap, cover, size).apply(context, parent)
        parent.addView(view, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        val w = (widthDp * density).toInt()
        val h = (heightDp * density).toInt()
        parent.measure(
            View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY),
        )
        parent.layout(0, 0, w, h)
        return parent
    }

    private fun capture(name: String, view: View) {
        val bmp = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        Canvas(bmp).apply { drawColor(0xFF6E6480.toInt()) }.let(view::draw)
        val dir = File("build/capturas").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun picksTheLayoutThatFitsTheSpace() {
        assertEquals(WidgetSize.MINI, WidgetSize.forSpace(300, 60))
        assertEquals(WidgetSize.COMPACT, WidgetSize.forSpace(250, 115))
        assertEquals(WidgetSize.NORMAL, WidgetSize.forSpace(300, 170))
        assertEquals(WidgetSize.LARGE, WidgetSize.forSpace(336, 243))
        assertEquals(WidgetSize.POSTER, WidgetSize.forSpace(336, 380))
        assertEquals(WidgetSize.MINI, WidgetSize.forSpace(100, 30))
    }

    @Test
    fun nothingIsCutOffAtTheSmallestSizeOfEachLayout() {
        val cover = PlayAnyWidgetProvider.squareCover(youtubeThumbnail())
        val longTitle = song.copy(title = "Un título larguísimo que no entra de ninguna manera en el widget", liked = true)
        for (size in WidgetSize.entries) {
            val root = inflate(size, longTitle, size.minWidthDp, size.minHeightDp, cover)
            val rootAt = IntArray(2).also(root::getLocationInWindow)
            fun check(v: View) {
                if (v is ViewGroup) (0 until v.childCount).forEach { check(v.getChildAt(it)) }
                if (v.visibility != View.VISIBLE || (v !is ImageButton && v !is TextView)) return
                val at = IntArray(2).also(v::getLocationInWindow)
                val name = "$size/${context.resources.getResourceEntryName(v.id)}"
                assertTrue("$name sin tamaño", v.width > 0 && v.height > 0)
                assertTrue("$name se corta arriba", at[1] >= rootAt[1])
                assertTrue("$name se corta abajo", at[1] - rootAt[1] + v.height <= root.height)
                assertTrue("$name se corta a la derecha", at[0] - rootAt[0] + v.width <= root.width)
            }
            check(root)
            capture("minimo-${size.name.lowercase()}", root)
        }
    }

    @Test
    fun capturesTheUsualSizes() {
        val cover = PlayAnyWidgetProvider.squareCover(youtubeThumbnail())
        capture("4x2-pausa", inflate(WidgetSize.forSpace(336, 243), song, 336, 243, cover))
        capture("4x2-sonando", inflate(WidgetSize.forSpace(336, 243), song.copy(isPlaying = true, liked = true), 336, 243, cover))
        capture("4x2-vacio", inflate(WidgetSize.forSpace(336, 243), WidgetTrackSnapshot(), 336, 243, null))
        capture("4x2-bajo", inflate(WidgetSize.forSpace(336, 175), song, 336, 175, cover))
        capture("4x1-alto", inflate(WidgetSize.forSpace(336, 118), song, 336, 118, cover))
        capture("4x1", inflate(WidgetSize.forSpace(336, 64), song, 336, 64, cover))
        capture("4x3", inflate(WidgetSize.forSpace(336, 372), song.copy(isPlaying = true), 336, 372, cover))
    }

    @Test
    fun youtubeCoverIsCroppedInsteadOfSquashed() {
        val out = PlayAnyWidgetProvider.squareCover(youtubeThumbnail())
        assertEquals(out.width, out.height)
        // Aplastada, el relleno gris ocuparía los costados
        assertFalse(out.getPixel(6, out.height / 2) == Color.GRAY)
        assertFalse(out.getPixel(out.width - 6, out.height / 2) == Color.GRAY)
        // Y el círculo del medio sigue siendo un círculo
        val mid = out.width / 2
        val across = (0 until out.width).count { out.getPixel(it, mid) == Color.WHITE }
        val down = (0 until out.height).count { out.getPixel(mid, it) == Color.WHITE }
        assertTrue("círculo de $across × $down", kotlin.math.abs(across - down) <= 3)
    }

    @Test
    fun resumeStoreRemembersQueueAndPosition() {
        val store = PlaybackResumeStore(context)
        assertNull(store.load())
        store.writeQueue(items(5))
        store.saveProgress(index = 3, itemId = "4", positionMs = 61_000L, shuffle = true, repeatMode = Player.REPEAT_MODE_ALL)
        val state = store.load()!!
        assertEquals(5, state.items.size)
        assertEquals(3, state.index)
        assertEquals(61_000L, state.positionMs)
        assertTrue(state.shuffle)

        // Si la cola guardada no coincide con el índice, manda la canción
        store.writeQueue(items(5).drop(2))
        assertEquals("4", store.load()!!.let { it.items[it.index].id })
    }

    @Test
    fun hugeQueuesAreSavedAroundTheCurrentSong() {
        assertEquals(0 until 40, PlaybackResumeStore.windowFor(40, 39))
        assertEquals(1000, PlaybackResumeStore.windowFor(5000, 2500).count())
        assertTrue(2500 in PlaybackResumeStore.windowFor(5000, 2500))
        assertTrue(4999 in PlaybackResumeStore.windowFor(5000, 4999))
        assertTrue(0 in PlaybackResumeStore.windowFor(5000, 0))
    }

    @Test
    fun widgetPlayStartsTheServiceWhenAndroidClosedTheApp() {
        assertNull(PlayAnyPlaybackService.running)
        PlayAnyWidgetProvider().onReceive(context, Intent(PlayAnyWidgetProvider.ACTION_PLAY_PAUSE))
        val started = shadowOf(context as Application).nextStartedService
        assertNotNull(started)
        assertEquals(PlayAnyPlaybackService.ACTION_TOGGLE_PLAY_PAUSE, started.action)
    }

    @Test
    fun serviceResumesTheLastSongAndLeavesItWhereItWas() {
        PlaybackResumeStore(context).apply {
            writeQueue(items(5))
            saveProgress(2, "3", 45_000L, shuffle = false, repeatMode = Player.REPEAT_MODE_OFF)
        }
        val controller = Robolectric.buildService(
            PlayAnyPlaybackService::class.java,
            Intent(PlayAnyPlaybackService.ACTION_TOGGLE_PLAY_PAUSE),
        ).create()
        val service = controller.get()
        val player = service.onGetSessionForTest()
        assertEquals("3", player.currentMediaItem?.mediaId)
        assertEquals(45_000L, player.currentPosition)
        assertFalse(player.playWhenReady)

        controller.startCommand(0, 1)
        assertTrue(player.playWhenReady)
        assertNotNull(shadowOf(service).lastForegroundNotification)

        service.handleTransportAction(PlayAnyPlaybackService.ACTION_NEXT)
        assertEquals("4", player.currentMediaItem?.mediaId)
        controller.destroy()
        assertNull(PlayAnyPlaybackService.running)
        assertEquals("4", PlaybackResumeStore(context).load()!!.let { it.items[it.index].id })
    }

    @Test
    fun shuffleGoesThroughEverySong() {
        val controller = Robolectric.buildService(PlayAnyPlaybackService::class.java).create()
        val player = controller.get().onGetSessionForTest()
        player.shuffleModeEnabled = true
        repeat(5) {
            // Como al tocar una canción de la mitad de la lista
            player.setMediaItems((1..30).map { MediaItem.Builder().setMediaId("$it").setUri("content://a/$it").build() }, 14, 0L)
            shadowOf(android.os.Looper.getMainLooper()).idle()
            val heard = mutableSetOf(player.currentMediaItem!!.mediaId)
            while (player.hasNextMediaItem()) {
                player.seekToNextMediaItem()
                heard += player.currentMediaItem!!.mediaId
            }
            assertEquals(30, heard.size)
            player.clearMediaItems()
        }
        controller.destroy()
    }

    @Test
    fun serviceWithNothingToPlayDoesNotStayOpen() {
        val controller = Robolectric.buildService(
            PlayAnyPlaybackService::class.java,
            Intent(PlayAnyPlaybackService.ACTION_TOGGLE_PLAY_PAUSE),
        ).create().startCommand(0, 1)
        assertTrue(shadowOf(controller.get()).isStoppedBySelf)
        controller.destroy()
    }

    @Test
    fun likeFromTheWidgetIsSaved() {
        val store = UserStateStore(context)
        assertTrue(store.toggleLikeExternally(7L))
        assertTrue(7L in UserStateStore(context).load().likedTrackIds)
        assertFalse(store.toggleLikeExternally(7L))
        assertFalse(7L in UserStateStore(context).load().likedTrackIds)
    }
}

private fun PlayAnyPlaybackService.onGetSessionForTest(): Player = sessions.first().player
