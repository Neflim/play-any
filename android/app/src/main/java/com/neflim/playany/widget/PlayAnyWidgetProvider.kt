package com.neflim.playany.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Rect
import android.graphics.RectF
import android.net.Uri
import android.widget.RemoteViews
import com.neflim.playany.MainActivity
import com.neflim.playany.R
import com.neflim.playany.model.formatDuration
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

class PlayAnyWidgetProvider : AppWidgetProvider() {

    companion object {
        const val ACTION_PLAY_PAUSE = "com.neflim.playany.WIDGET_PLAY_PAUSE"
        const val ACTION_NEXT = "com.neflim.playany.WIDGET_NEXT"
        const val ACTION_PREV = "com.neflim.playany.WIDGET_PREV"
        const val ACTION_TOGGLE_LIKE = "com.neflim.playany.WIDGET_TOGGLE_LIKE"

        @Volatile
        private var lastSnapshot: WidgetTrackSnapshot = WidgetTrackSnapshot()

        @Volatile
        private var cachedCoverUri: String? = null

        @Volatile
        private var cachedCoverBitmap: Bitmap? = null

        private val widgetExecutor = Executors.newSingleThreadExecutor()

        fun hasActiveWidgets(context: Context): Boolean {
            val manager = AppWidgetManager.getInstance(context.applicationContext)
            val ids = manager.getAppWidgetIds(ComponentName(context.applicationContext, PlayAnyWidgetProvider::class.java))
            return ids.isNotEmpty()
        }

        fun updateAllWidgets(context: Context, snapshot: WidgetTrackSnapshot) {
            lastSnapshot = snapshot
            val appCtx = context.applicationContext
            val manager = AppWidgetManager.getInstance(appCtx)
            val ids = manager.getAppWidgetIds(ComponentName(appCtx, PlayAnyWidgetProvider::class.java))
            if (ids.isEmpty()) return

            // Decode/scale cover off the main playback thread and reuse cached Bitmap across ticks
            widgetExecutor.execute {
                val bmp = resolveCachedCover(appCtx, snapshot.coverUri)
                val views = buildRemoteViews(appCtx, snapshot, bmp)
                ids.forEach { id -> manager.updateAppWidget(id, views) }
            }
        }

        private fun resolveCachedCover(context: Context, uriStr: String?): Bitmap? {
            if (uriStr.isNullOrBlank()) return null
            if (uriStr == cachedCoverUri) {
                cachedCoverBitmap?.takeIf { !it.isRecycled }?.let { return it }
            }
            val fresh = loadRoundedCover(context, uriStr)
            cachedCoverUri = uriStr
            cachedCoverBitmap = fresh
            return fresh
        }

        private fun buildRemoteViews(
            context: Context,
            snap: WidgetTrackSnapshot,
            roundedBmp: Bitmap?,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_play_any)
            views.setTextViewText(R.id.widget_title, snap.title)
            views.setTextViewText(R.id.widget_artist, snap.artist)
            views.setTextViewText(R.id.widget_codec, snap.codec)
            views.setImageViewResource(
                R.id.widget_btn_play,
                if (snap.isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setImageViewResource(
                R.id.widget_btn_like,
                if (snap.liked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
            )

            val dur = snap.durationMs.coerceAtLeast(0L)
            val pos = snap.positionMs.coerceIn(0L, dur.coerceAtLeast(1L))
            val prog = if (dur > 0L) ((pos * 1000L) / dur).toInt().coerceIn(0, 1000) else 0
            views.setProgressBar(R.id.widget_progress, 1000, prog, false)
            views.setTextViewText(R.id.widget_time_cur, formatDuration(pos))
            views.setTextViewText(R.id.widget_time_dur, formatDuration(dur))

            if (roundedBmp != null) {
                views.setImageViewBitmap(R.id.widget_cover, roundedBmp)
            } else {
                views.setImageViewResource(R.id.widget_cover, R.mipmap.ic_launcher_round)
            }

            // Open Play Any fullscreen player on cover/title tap
            val openIntent = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
                putExtra(MainActivity.EXTRA_OPEN_PLAYER, snap.hasTrack)
            }
            val openPi = PendingIntent.getActivity(
                context,
                200,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            views.setOnClickPendingIntent(R.id.widget_cover, openPi)
            views.setOnClickPendingIntent(R.id.widget_text_area, openPi)

            views.setOnClickPendingIntent(R.id.widget_btn_prev, broadcastAction(context, ACTION_PREV, 201))
            views.setOnClickPendingIntent(R.id.widget_btn_play, broadcastAction(context, ACTION_PLAY_PAUSE, 202))
            views.setOnClickPendingIntent(R.id.widget_btn_next, broadcastAction(context, ACTION_NEXT, 203))
            views.setOnClickPendingIntent(R.id.widget_btn_like, broadcastAction(context, ACTION_TOGGLE_LIKE, 204))

            return views
        }

        private fun broadcastAction(context: Context, action: String, reqCode: Int): PendingIntent {
            val intent = Intent(context, PlayAnyWidgetProvider::class.java).apply {
                this.action = action
            }
            return PendingIntent.getBroadcast(
                context,
                reqCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun loadRoundedCover(context: Context, uriStr: String): Bitmap? = runCatching {
            val opts = BitmapFactory.Options().apply { inSampleSize = 2 }
            val raw = context.contentResolver.openInputStream(Uri.parse(uriStr))?.use { stream ->
                BitmapFactory.decodeStream(stream, null, opts)
            } ?: return null

            val targetPx = 160
            val scaled = Bitmap.createScaledBitmap(raw, targetPx, targetPx, true)
            if (scaled !== raw) raw.recycle()

            val out = Bitmap.createBitmap(targetPx, targetPx, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(out)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            val rect = Rect(0, 0, targetPx, targetPx)
            canvas.drawRoundRect(RectF(rect), 26f, 26f, paint)
            paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_IN)
            canvas.drawBitmap(scaled, rect, rect, paint)
            scaled.recycle()
            out
        }.getOrNull()
    }

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        val appCtx = context.applicationContext
        val snap = lastSnapshot
        widgetExecutor.execute {
            val bmp = resolveCachedCover(appCtx, snap.coverUri)
            val views = buildRemoteViews(appCtx, snap, bmp)
            appWidgetIds.forEach { id -> appWidgetManager.updateAppWidget(id, views) }
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        val serviceAction = when (intent.action) {
            ACTION_PLAY_PAUSE -> PlayAnyPlaybackService.ACTION_TOGGLE_PLAY_PAUSE
            ACTION_NEXT -> PlayAnyPlaybackService.ACTION_NEXT
            ACTION_PREV -> PlayAnyPlaybackService.ACTION_PREV
            ACTION_TOGGLE_LIKE -> PlayAnyPlaybackService.ACTION_TOGGLE_LIKE
            else -> return
        }

        if (!lastSnapshot.hasTrack) {
            val launch = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
            }
            context.startActivity(launch)
            return
        }

        val svcIntent = Intent(context, PlayAnyPlaybackService::class.java).apply {
            action = serviceAction
        }
        runCatching { context.startService(svcIntent) }
    }
}
