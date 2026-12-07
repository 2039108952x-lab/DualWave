package io.dualwave.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import io.dualwave.app.MainActivity
import io.dualwave.app.R
import io.dualwave.app.data.DualWaveRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * Persistent foreground service keeping DualWave's UDP/USB audio stream, low-latency Wi-Fi lock,
 * CPU WakeLock, active MediaSession, and Mode 1/2 quick-switch notification alive in the background.
 */
class DualWaveForegroundService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var pollJob: Job? = null
    private lateinit var repo: DualWaveRepository
    private lateinit var keepAliveLocks: KeepAliveLocks
    private var foregroundPromoted = false
    private var projectionActive = false
    private var lastNotifSignature: String = ""

    override fun onCreate() {
        super.onCreate()
        repo = DualWaveRepository.get(this)
        keepAliveLocks = KeepAliveLocks(this)
        ensureChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_MODE_EXCLUSIVE -> {
                ensureForegroundStarted()
                repo.setMode("exclusive")
                syncKeepAliveAndNotification()
                return START_STICKY
            }
            ACTION_MODE_MIX -> {
                ensureForegroundStarted()
                repo.setMode("simultaneous_mix")
                syncKeepAliveAndNotification()
                return START_STICKY
            }
            ACTION_REFRESH_LOCKS -> {
                ensureForegroundStarted()
                syncKeepAliveAndNotification()
                return START_STICKY
            }
            ACTION_STOP -> {
                keepAliveLocks.releaseAll()
                repo.stopSourceCapture()
                repo.disconnect()
                foregroundPromoted = false
                projectionActive = false
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_START_PROJECTION -> {
                val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, -1)
                val data: Intent? = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(EXTRA_RESULT_DATA)
                }
                startForegroundCompat(withProjection = true)
                syncKeepAliveLocks()
                if (data != null) {
                    val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                    val proj = mpm.getMediaProjection(resultCode, data)
                    if (proj != null) {
                        repo.startMediaProjectionCapture(proj)
                    }
                }
            }
            else -> {
                startForegroundCompat(withProjection = false)
                syncKeepAliveLocks()
            }
        }

        if (pollJob == null) {
            pollJob = scope.launch {
                while (isActive) {
                    repo.pollTelemetryAndRemoteControl()
                    val snap = repo.snapshot.value
                    val tele = repo.telemetry.value
                    val peer = tele.connectedPeerName ?: snap.connectedPeerName
                    val transport = tele.transportKind ?: snap.transportKind
                    val sig = "$peer|$transport|${snap.arbiter.mode}|${snap.latencyTier}|${repo.preferences.value.keepAliveLocksEnabled}"
                    if (sig != lastNotifSignature) {
                        lastNotifSignature = sig
                        syncKeepAliveAndNotification()
                    }
                    delay(40)
                }
            }
        }
        return START_STICKY
    }

    private fun syncKeepAliveLocks() {
        val prefs = repo.preferences.value
        val snap = repo.snapshot.value
        val tele = repo.telemetry.value
        val peerName = tele.connectedPeerName ?: snap.connectedPeerName
        val transport = tele.transportKind ?: snap.transportKind
        val modeLabel = if (snap.arbiter.mode == "exclusive") "模式一：谁发声切谁" else "模式二：双设备同时发声"
        val linkTag = if (transport == "usb_wired") "USB" else "5GHz"
        val linkLabel = peerName?.let { "已连 $it ($linkTag)" } ?: "DualWave 后台待命"
        if (prefs.keepAliveLocksEnabled) {
            keepAliveLocks.acquireAll("DualWave · $linkLabel", modeLabel)
        } else {
            keepAliveLocks.releaseAll()
        }
    }

    private fun syncKeepAliveAndNotification() {
        syncKeepAliveLocks()
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.notify(NOTIF_ID, buildNotification())
    }

    private fun ensureForegroundStarted() {
        if (!foregroundPromoted) {
            startForegroundCompat(withProjection = projectionActive)
        }
    }

    private fun startForegroundCompat(withProjection: Boolean) {
        val notif = buildNotification()
        if (Build.VERSION.SDK_INT >= 29) {
            val type = if (withProjection) {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK or
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            } else {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            }
            startForeground(NOTIF_ID, notif, type)
        } else {
            startForeground(NOTIF_ID, notif)
        }
        foregroundPromoted = true
        if (withProjection) projectionActive = true
    }

    private fun buildNotification(): Notification {
        val snap = repo.snapshot.value
        val tele = repo.telemetry.value
        val peerName = tele.connectedPeerName ?: snap.connectedPeerName
        val transport = tele.transportKind ?: snap.transportKind
        val modeLabel = if (snap.arbiter.mode == "exclusive") "模式一：谁发声切谁" else "模式二：双设备同时发声"
        val tierTag = when (snap.latencyTier) {
            "hi_fi" -> "24-bit 母带无损"
            "esports_low_latency" -> "5ms 电竞无损"
            else -> "16-bit 均衡无损"
        }
        val linkTag = if (transport == "usb_wired") "USB" else "5GHz"
        val linkLabel = peerName?.let { "已连 $it ($linkTag)" } ?: "等待扫码连接 PC"
        val lockTag = if (repo.preferences.value.keepAliveLocksEnabled) " · 保活中" else ""

        val openPi = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
        )
        val exclPi = PendingIntent.getService(
            this, 1, Intent(this, DualWaveForegroundService::class.java).setAction(ACTION_MODE_EXCLUSIVE),
            PendingIntent.FLAG_IMMUTABLE
        )
        val mixPi = PendingIntent.getService(
            this, 2, Intent(this, DualWaveForegroundService::class.java).setAction(ACTION_MODE_MIX),
            PendingIntent.FLAG_IMMUTABLE
        )
        val stopPi = PendingIntent.getService(
            this, 3, Intent(this, DualWaveForegroundService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_dualwave)
            .setContentTitle("DualWave · $linkLabel")
            .setContentText("$modeLabel · $tierTag$lockTag")
            .setContentIntent(openPi)
            .setOngoing(true)
            .addAction(0, "独占切换", exclPi)
            .addAction(0, "同时发声", mixPi)
            .addAction(0, "断开", stopPi)
            .build()
    }

    private fun ensureChannel() {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (nm.getNotificationChannel(CHANNEL_ID) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "DualWave 音频通道", NotificationManager.IMPORTANCE_LOW)
            )
        }
    }

    override fun onDestroy() {
        pollJob?.cancel()
        pollJob = null
        keepAliveLocks.releaseAll()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val CHANNEL_ID = "dualwave_audio_channel"
        const val NOTIF_ID = 47881
        const val ACTION_START = "io.dualwave.app.START"
        const val ACTION_START_PROJECTION = "io.dualwave.app.START_PROJECTION"
        const val ACTION_MODE_EXCLUSIVE = "io.dualwave.app.MODE_EXCLUSIVE"
        const val ACTION_MODE_MIX = "io.dualwave.app.MODE_MIX"
        const val ACTION_REFRESH_LOCKS = "io.dualwave.app.REFRESH_LOCKS"
        const val ACTION_STOP = "io.dualwave.app.STOP"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
    }
}
