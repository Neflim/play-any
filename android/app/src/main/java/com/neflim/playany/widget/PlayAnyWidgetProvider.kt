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
import com.neflim.playany.player.PlayAnyPlaybackService
import java.util.concurrent.Executors

data class WidgetTrackSnapshot(
    val title: String = "Play Any",
    val artist: String = "Tocá para elegir música",
    val codec: String = "OPUS · FLAC",
    val coverUri: String? = null,
    val isPlaying: Boolean = false,
    val hasTrack: Boolean = false,
)

class PlayAnyWidgetProvider : AppWidgetProvider() {

    companion object {
        const val ACTION_PLAY_PAUSE = "com.neflim.playany.WIDGET_PLAY_PAUSE"
        const val ACTION_NEXT = "com.neflim.playany.WIDGET_NEXT"
        const val ACTION_PREV = "com.neflim.playany.WIDGET_PREV"

        @Volatile
        private var lastSnapshot: WidgetTrackSnapshot = WidgetTrackSnapshot()

        @Volatile
        private var cachedCoverUri: String? = null

        @Volatile
        private var cachedCoverBitmap: Bitmap? = null

        private val widgetExecutor = Executors.newSingleThreadExecutor()

        fun updateAllWidgets(context: Context, snapshot: WidgetTrackSnapshot) {
            lastSnapshot = snapshot
            val appCtx = context.applicationContext
            val manager = AppWidgetManager.getInstance(appCtx)
            val ids = manager.getAppWidgetIds(ComponentName(appCtx, PlayAnyWidgetProvider::class.java))
            if (ids.isEmpty()) return

            // Decode/scale cover off the main playback thread and reuse cached Bitmap across play/pause ticks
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

            val targetPx = 144
            val scaled = Bitmap.createScaledBitmap(raw, targetPx, targetPx, true)
            if (scaled !== raw) raw.recycle()

            val out = Bitmap.createBitmap(targetPx, targetPx, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(out)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            val rect = Rect(0, 0, targetPx, targetPx)
            canvas.drawRoundRect(RectF(rect), 24f, 24f, paint)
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
            else -> return
        }

        if (!lastSnapshot.hasTrack) {
            // No active playback session yet: launch the app cleanly so user can pick a song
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
