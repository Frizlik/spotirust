package com.local.spotirust

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit

class PlaybackService : Service() {
    companion object {
        private const val CHANNEL_ID = "spotirust_playback"
        private const val NOTIF_ID = 1
        private const val BRIDGE_BASE = "http://127.0.0.1:41937"
        private const val ACTION_PREV = "com.local.spotirust.ACTION_PREV"
        private const val ACTION_TOGGLE = "com.local.spotirust.ACTION_TOGGLE"
        private const val ACTION_NEXT = "com.local.spotirust.ACTION_NEXT"
    }

    private var wakeLock: PowerManager.WakeLock? = null
    private var mediaSession: MediaSession? = null
    private var scheduler: ScheduledExecutorService? = null
    private var lastSeq: Long = -1L
    private var lastCoverUrl: String = ""
    private var cachedArtwork: Bitmap? = null

    override fun onCreate() {
        super.onCreate()
        createChannel()
        initMediaSession()

        val initialNotif = buildMediaNotification("SpotiRust", "Готов к воспроизведению", false, null)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIF_ID, initialNotif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(NOTIF_ID, initialNotif)
        }

        val pm = getSystemService(POWER_SERVICE) as? PowerManager
        wakeLock = pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SpotiRust::AudioWakeLock")?.apply {
            setReferenceCounted(false)
            acquire()
        }

        scheduler = Executors.newSingleThreadScheduledExecutor().also { exec ->
            exec.scheduleWithFixedDelay({ syncFromRustBridge() }, 500, 900, TimeUnit.MILLISECONDS)
        }
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Воспроизведение SpotiRust",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                setShowBadge(false)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
            getSystemService(NotificationManager::class.java)?.createNotificationChannel(channel)
        }
    }

    private fun initMediaSession() {
        val session = MediaSession(this, "SpotiRustMedia")
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() { sendRustCmd("play") }
            override fun onPause() { sendRustCmd("pause") }
            override fun onSkipToPrevious() { sendRustCmd("prev") }
            override fun onSkipToNext() { sendRustCmd("next") }
            override fun onStop() { sendRustCmd("stop") }
            override fun onSeekTo(pos: Long) {
                val sec = (pos.coerceAtLeast(0L) / 1000.0)
                sendRustCmd("seek&pos=$sec")
            }
        })
        session.setPlaybackState(buildPlaybackState(false, 0L))
        session.isActive = true
        mediaSession = session
    }

    private fun buildPlaybackState(isPlaying: Boolean, positionMs: Long): PlaybackState {
        // Prev / Play-Pause / Next + Seek (no ±10s skip)
        val actions = PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_PREVIOUS or
            PlaybackState.ACTION_SKIP_TO_NEXT or
            PlaybackState.ACTION_SEEK_TO
        val state = if (isPlaying) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        val speed = if (isPlaying) 1.0f else 0.0f
        return PlaybackState.Builder()
            .setActions(actions)
            .setState(state, positionMs.coerceAtLeast(0L), speed)
            .build()
    }

    private fun serviceActionIntent(action: String, reqCode: Int): PendingIntent {
        val intent = Intent(this, PlaybackService::class.java).setAction(action)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
        return PendingIntent.getService(this, reqCode, intent, flags)
    }

    private fun buildMediaNotification(
        title: String,
        artist: String,
        isPlaying: Boolean,
        artwork: Bitmap?
    ): Notification {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        val playPauseIcon = if (isPlaying) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play
        val playPauseLabel = if (isPlaying) "Пауза" else "Играть"

        val prevAction = Notification.Action.Builder(
            android.R.drawable.ic_media_previous,
            "Предыдущий",
            serviceActionIntent(ACTION_PREV, 101)
        ).build()
        val toggleAction = Notification.Action.Builder(
            playPauseIcon,
            playPauseLabel,
            serviceActionIntent(ACTION_TOGGLE, 102)
        ).build()
        val nextAction = Notification.Action.Builder(
            android.R.drawable.ic_media_next,
            "Следующий",
            serviceActionIntent(ACTION_NEXT, 103)
        ).build()

        val style = Notification.MediaStyle()
            .setShowActionsInCompactView(0, 1, 2)
        mediaSession?.sessionToken?.let { style.setMediaSession(it) }

        builder
            .setContentTitle(title.ifBlank { "SpotiRust" })
            .setContentText(artist.ifBlank { "Воспроизведение в фоне" })
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(isPlaying)
            .addAction(prevAction)
            .addAction(toggleAction)
            .addAction(nextAction)
            .setStyle(style)

        if (artwork != null) {
            builder.setLargeIcon(artwork)
        }
        return builder.build()
    }

    private fun sendRustCmd(queryValue: String) {
        Executors.newSingleThreadExecutor().execute {
            try {
                val conn = (URL("$BRIDGE_BASE/media/cmd?action=$queryValue").openConnection() as HttpURLConnection)
                conn.connectTimeout = 1000
                conn.readTimeout = 1000
                conn.requestMethod = "GET"
                conn.inputStream.use { it.readBytes() }
                conn.disconnect()
            } catch (_: Throwable) {}
        }
    }

    private fun fetchCoverBitmap(urlStr: String): Bitmap? {
        if (urlStr.isBlank() || (!urlStr.startsWith("http://") && !urlStr.startsWith("https://"))) {
            return null
        }
        if (urlStr == lastCoverUrl && cachedArtwork != null) {
            return cachedArtwork
        }
        return try {
            val conn = (URL(urlStr).openConnection() as HttpURLConnection)
            conn.connectTimeout = 3000
            conn.readTimeout = 3000
            val bmp = conn.inputStream.use { BitmapFactory.decodeStream(it) }
            conn.disconnect()
            if (bmp != null) {
                lastCoverUrl = urlStr
                cachedArtwork = bmp
            }
            bmp
        } catch (_: Throwable) {
            cachedArtwork
        }
    }

    private fun syncFromRustBridge() {
        try {
            val conn = (URL("$BRIDGE_BASE/media/state").openConnection() as HttpURLConnection)
            conn.connectTimeout = 800
            conn.readTimeout = 800
            conn.requestMethod = "GET"
            if (conn.responseCode != 200) {
                conn.disconnect()
                return
            }
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            conn.disconnect()

            val json = JSONObject(body)
            val seq = json.optLong("seq", 0L)
            if (seq == lastSeq) return
            lastSeq = seq

            val title = json.optString("title", "SpotiRust")
            val artist = json.optString("artist", "")
            val album = json.optString("album", "")
            val coverUrl = json.optString("cover_url", "")
            val durationMs = json.optLong("duration_sec", 0L) * 1000L
            val isPlaying = json.optBoolean("is_playing", false)
            val posMs = (json.optDouble("position_sec", 0.0) * 1000.0).toLong()
            val artwork = fetchCoverBitmap(coverUrl)

            val metaBuilder = MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
            if (durationMs > 0L) {
                metaBuilder.putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs)
            }
            if (artwork != null) {
                metaBuilder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, artwork)
            }

            mediaSession?.setMetadata(metaBuilder.build())
            mediaSession?.setPlaybackState(buildPlaybackState(isPlaying, posMs))

            val nm = getSystemService(NotificationManager::class.java)
            nm?.notify(NOTIF_ID, buildMediaNotification(title, artist, isPlaying, artwork))
        } catch (_: Throwable) {}
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_PREV -> sendRustCmd("prev")
            ACTION_TOGGLE -> sendRustCmd("toggle")
            ACTION_NEXT -> sendRustCmd("next")
        }
        return START_STICKY
    }

    override fun onDestroy() {
        scheduler?.shutdownNow()
        scheduler = null
        mediaSession?.isActive = false
        mediaSession?.release()
        mediaSession = null
        wakeLock?.let {
            if (it.isHeld) {
                it.release()
            }
        }
        wakeLock = null
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
