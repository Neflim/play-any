package com.neflim.playany.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.text.format.DateUtils
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.LayoutRes
import androidx.annotation.VisibleForTesting
import androidx.core.content.ContextCompat
import com.neflim.playany.MainActivity
import com.neflim.playany.R
import com.neflim.playany.data.UserStateStore
import com.neflim.playany.player.PlayAnyPlaybackService
import java.util.concurrent.Executors

data class WidgetTrackSnapshot(
    val trackId: Long? = null,
    val title: String = "Play Any",
    val artist: String = "Tocá para elegir música",
    val codec: String = "OPUS · FLAC",
    val coverUri: String? = null,
    val isPlaying: Boolean = false,
    val liked: Boolean = false,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val hasTrack: Boolean = false,
)

/** Diseños del widget, de menor a mayor. Se usa el más grande que entra en el espacio disponible. */
enum class WidgetSize(@LayoutRes val layout: Int, val minWidthDp: Int, val minHeightDp: Int) {
    MINI(R.layout.widget_play_any_mini, 220, 50),
    COMPACT(R.layout.widget_play_any_compact, 200, 112),
    NORMAL(R.layout.widget_play_any, 200, 160),
    LARGE(R.layout.widget_play_any_large, 270, 206),
    POSTER(R.layout.widget_play_any_poster, 200, 320);

    companion object {
        fun forSpace(widthDp: Int, heightDp: Int): WidgetSize =
            entries.lastOrNull { widthDp >= it.minWidthDp && heightDp >= it.minHeightDp } ?: MINI
    }
}

class PlayAnyWidgetProvider : AppWidgetProvider() {

    companion object {
        const val ACTION_PLAY_PAUSE = "com.neflim.playany.WIDGET_PLAY_PAUSE"
        const val ACTION_NEXT = "com.neflim.playany.WIDGET_NEXT"
        const val ACTION_PREV = "com.neflim.playany.WIDGET_PREV"
        const val ACTION_TOGGLE_LIKE = "com.neflim.playany.WIDGET_TOGGLE_LIKE"

        private const val COVER_PX = 360
        private const val COVER_RADIUS = 0.14f

        @Volatile
        private var lastSnapshot: WidgetTrackSnapshot? = null

        // Solo se tocan desde widgetExecutor
        private var cachedCoverUri: String? = null
        private var cachedCoverBitmap: Bitmap? = null

        private val widgetExecutor = Executors.newSingleThreadExecutor()

        private fun widgetIds(context: Context): IntArray =
            AppWidgetManager.getInstance(context)
                .getAppWidgetIds(ComponentName(context, PlayAnyWidgetProvider::class.java))

        fun hasActiveWidgets(context: Context): Boolean = widgetIds(context.applicationContext).isNotEmpty()

        fun updateAllWidgets(context: Context, snapshot: WidgetTrackSnapshot, persist: Boolean = true) {
            val appCtx = context.applicationContext
            lastSnapshot = snapshot
            if (persist) WidgetSnapshotStore.save(appCtx, snapshot)
            render(appCtx, widgetIds(appCtx), snapshot)
        }

        /** Lo último que se mostró, también después de que Android cierre la app o se reinicie el celu. */
        private fun snapshot(context: Context): WidgetTrackSnapshot =
            lastSnapshot ?: WidgetSnapshotStore.load(context).also { lastSnapshot = it }

        private fun render(
            context: Context,
            ids: IntArray,
            snapshot: WidgetTrackSnapshot,
            onDone: () -> Unit = {},
        ) {
            if (ids.isEmpty()) return onDone()
            // La portada se decodifica fuera del hilo del reproductor y se reutiliza
            widgetExecutor.execute {
                runCatching {
                    val manager = AppWidgetManager.getInstance(context)
                    val cover = resolveCachedCover(context, snapshot.coverUri)
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        val bySize = WidgetSize.entries.associate { size ->
                            SizeF(size.minWidthDp.toFloat(), size.minHeightDp.toFloat()) to
                                buildRemoteViews(context, snapshot, cover, size)
                        }
                        manager.updateAppWidget(ids, RemoteViews(bySize))
                    } else {
                        ids.forEach { id ->
                            val opts = manager.getAppWidgetOptions(id)
                            // En vertical el widget mide ancho mínimo × alto máximo
                            val size = WidgetSize.forSpace(
                                opts.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250),
                                opts.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 160),
                            )
                            manager.updateAppWidget(id, buildRemoteViews(context, snapshot, cover, size))
                        }
                    }
                }
                onDone()
            }
        }

        private fun resolveCachedCover(context: Context, uriStr: String?): Bitmap? {
            if (uriStr.isNullOrBlank()) return null
            if (uriStr != cachedCoverUri) {
                cachedCoverUri = uriStr
                cachedCoverBitmap = loadCover(context, uriStr)
            }
            return cachedCoverBitmap
        }

        @VisibleForTesting
        internal fun buildRemoteViews(
            context: Context,
            snap: WidgetTrackSnapshot,
            cover: Bitmap?,
            size: WidgetSize,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, size.layout)
            views.setTextViewText(R.id.widget_title, snap.title)
            views.setTextViewText(R.id.widget_artist, snap.artist)
            views.setImageViewResource(
                R.id.widget_btn_play,
                if (snap.isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setContentDescription(
                R.id.widget_btn_play,
                context.getString(if (snap.isPlaying) R.string.widget_pause else R.string.widget_play),
            )

            if (cover != null) {
                views.setImageViewBitmap(R.id.widget_cover, cover)
            } else {
                views.setImageViewResource(R.id.widget_cover, R.mipmap.ic_launcher_round)
            }

            if (size != WidgetSize.MINI) {
                val dur = snap.durationMs.coerceAtLeast(0L)
                val pos = snap.positionMs.coerceIn(0L, dur.coerceAtLeast(1L))
                val prog = if (dur > 0L) ((pos * 1000L) / dur).toInt().coerceIn(0, 1000) else 0
                views.setProgressBar(R.id.widget_progress, 1000, prog, false)

                views.setImageViewResource(
                    R.id.widget_btn_like,
                    if (snap.liked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
                )
                views.setContentDescription(
                    R.id.widget_btn_like,
                    context.getString(if (snap.liked) R.string.widget_unlike else R.string.widget_like),
                )
                views.setViewVisibility(R.id.widget_btn_like, if (snap.hasTrack) View.VISIBLE else View.GONE)

                if (size != WidgetSize.COMPACT) {
                    views.setTextViewText(R.id.widget_codec, snap.codec)
                    views.setViewVisibility(
                        R.id.widget_codec,
                        if (snap.codec.isBlank()) View.GONE else View.VISIBLE,
                    )
                    views.setTextViewText(R.id.widget_time_dur, formatClock(dur))
                    // Sonando, el tiempo avanza solo segundo a segundo sin volver a dibujar el widget.
                    // En pausa va como texto fijo, porque el cronómetro se recalcula al redibujarse.
                    views.setTextViewText(R.id.widget_time_cur, formatClock(pos))
                    views.setChronometer(
                        R.id.widget_time_live,
                        SystemClock.elapsedRealtime() - pos,
                        null,
                        snap.isPlaying,
                    )
                    views.setViewVisibility(R.id.widget_time_cur, if (snap.isPlaying) View.GONE else View.VISIBLE)
                    views.setViewVisibility(R.id.widget_time_live, if (snap.isPlaying) View.VISIBLE else View.GONE)
                }
                views.setOnClickPendingIntent(R.id.widget_btn_like, broadcastAction(context, ACTION_TOGGLE_LIKE, 204))
            }

            val openPi = openAppIntent(context, snap.hasTrack)
            views.setOnClickPendingIntent(R.id.widget_cover, openPi)
            views.setOnClickPendingIntent(R.id.widget_text_area, openPi)

            // Sin canción todavía, los controles abren la app para elegir una
            views.setOnClickPendingIntent(
                R.id.widget_btn_play,
                if (snap.hasTrack) broadcastAction(context, ACTION_PLAY_PAUSE, 202) else openPi,
            )
            views.setOnClickPendingIntent(
                R.id.widget_btn_next,
                if (snap.hasTrack) broadcastAction(context, ACTION_NEXT, 203) else openPi,
            )
            if (size != WidgetSize.MINI) {
                views.setOnClickPendingIntent(
                    R.id.widget_btn_prev,
                    if (snap.hasTrack) broadcastAction(context, ACTION_PREV, 201) else openPi,
                )
            }
            return views
        }

        /** Mismo formato que el cronómetro del sistema, para que los dos tiempos se vean iguales. */
        private fun formatClock(ms: Long): String = DateUtils.formatElapsedTime(ms / 1000L)

        private fun openAppIntent(context: Context, openPlayer: Boolean): PendingIntent {
            val intent = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
                putExtra(MainActivity.EXTRA_OPEN_PLAYER, openPlayer)
            }
            return PendingIntent.getActivity(
                context,
                200,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun broadcastAction(context: Context, action: String, reqCode: Int): PendingIntent {
            val intent = Intent(context, PlayAnyWidgetProvider::class.java).apply {
                this.action = action
                addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            }
            return PendingIntent.getBroadcast(
                context,
                reqCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun loadCover(context: Context, uriStr: String): Bitmap? = runCatching {
            val uri = Uri.parse(uriStr)
            val resolver = context.contentResolver
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
            val shortSide = minOf(bounds.outWidth, bounds.outHeight)
            if (shortSide <= 0) return null
            var sample = 1
            while (shortSide / (sample * 2) >= COVER_PX) sample *= 2
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val raw = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }
                ?: return null
            squareCover(raw)
        }.getOrNull()

        /** Recorta al centro en vez de aplastar: las portadas de YouTube vienen en 16:9. */
        @VisibleForTesting
        internal fun squareCover(raw: Bitmap): Bitmap {
            val scale = COVER_PX.toFloat() / minOf(raw.width, raw.height)
            val shader = BitmapShader(raw, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
                setLocalMatrix(
                    Matrix().apply {
                        setScale(scale, scale)
                        postTranslate((COVER_PX - raw.width * scale) / 2f, (COVER_PX - raw.height * scale) / 2f)
                    }
                )
            }
            val out = Bitmap.createBitmap(COVER_PX, COVER_PX, Bitmap.Config.ARGB_8888)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply { this.shader = shader }
            val side = COVER_PX.toFloat()
            val radius = side * COVER_RADIUS
            Canvas(out).drawRoundRect(RectF(0f, 0f, side, side), radius, radius, paint)
            return out
        }
    }

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        renderCurrent(context, appWidgetIds)
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetId: Int,
        newOptions: Bundle,
    ) {
        // Desde Android 12 el sistema elige el diseño solo
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) renderCurrent(context, intArrayOf(appWidgetId))
    }

    private fun renderCurrent(context: Context, ids: IntArray) {
        val appCtx = context.applicationContext
        val service = PlayAnyPlaybackService.running
        val snap = snapshot(appCtx).let { if (service == null) it.copy(isPlaying = false) else it }
        val pending = goAsync()
        render(appCtx, ids, snap) { pending?.finish() }
        // Si se agregó el widget con música sonando, retoma la barra de progreso
        service?.refreshWidget()
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        val appCtx = context.applicationContext
        val service = PlayAnyPlaybackService.running

        if (intent.action == ACTION_TOGGLE_LIKE) {
            val snap = snapshot(appCtx)
            val trackId = snap.trackId ?: return
            val liked = UserStateStore(appCtx).toggleLikeExternally(trackId)
            if (service != null) {
                service.refreshWidget()
            } else {
                updateAllWidgets(appCtx, snap.copy(liked = liked, isPlaying = false))
            }
            return
        }

        val serviceAction = when (intent.action) {
            ACTION_PLAY_PAUSE -> PlayAnyPlaybackService.ACTION_TOGGLE_PLAY_PAUSE
            ACTION_NEXT -> PlayAnyPlaybackService.ACTION_NEXT
            ACTION_PREV -> PlayAnyPlaybackService.ACTION_PREV
            else -> return
        }
        if (service != null) {
            service.handleTransportAction(serviceAction)
        } else {
            // Android cerró la app: se levanta el reproductor y sigue donde había quedado
            val start = Intent(appCtx, PlayAnyPlaybackService::class.java).setAction(serviceAction)
            runCatching { ContextCompat.startForegroundService(appCtx, start) }
        }
    }
}
