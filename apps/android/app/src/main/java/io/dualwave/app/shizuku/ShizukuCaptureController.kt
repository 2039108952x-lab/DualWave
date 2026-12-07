package io.dualwave.app.shizuku

import android.content.ComponentName
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.os.IBinder
import io.dualwave.app.BuildConfig
import rikka.shizuku.Shizuku
import java.util.concurrent.atomic.AtomicBoolean

enum class ShizukuStatus {
    NOT_INSTALLED_OR_STOPPED,
    PERMISSION_REQUIRED,
    READY,
    CAPTURING,
}

/**
 * Optional Advanced Mode controller managing Shizuku permission + UserService REMOTE_SUBMIX capture.
 */
class ShizukuCaptureController(
    private val onPcm: (FloatArray, Int, Int, Int) -> Unit,
    private val onStatusChanged: (ShizukuStatus) -> Unit,
) {
    private var service: IShizukuAudioService? = null
    private val active = AtomicBoolean(false)
    private var readerThread: Thread? = null

    private val userServiceArgs = Shizuku.UserServiceArgs(
        ComponentName(BuildConfig.APPLICATION_ID, ShizukuAudioUserService::class.java.name)
    )
        .daemon(false)
        .processNameSuffix("shizuku_audio")
        .debuggable(BuildConfig.DEBUG)
        .version(BuildConfig.VERSION_CODE)

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, binder: IBinder?) {
            val svc = IShizukuAudioService.Stub.asInterface(binder) ?: return
            service = svc
            if (svc.startCapture(48_000, 2)) {
                active.set(true)
                onStatusChanged(ShizukuStatus.CAPTURING)
                readerThread = Thread({
                    while (active.get()) {
                        val pcm = try {
                            svc.readChunk()
                        } catch (_: Throwable) {
                            break
                        }
                        if (pcm.isNotEmpty()) {
                            onPcm(pcm, pcm.size / 2, 48_000, 2)
                        }
                    }
                }, "dw-shizuku-rx").apply { start() }
            }
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            active.set(false)
            service = null
            onStatusChanged(currentStatus())
        }
    }

    fun currentStatus(): ShizukuStatus {
        if (active.get()) return ShizukuStatus.CAPTURING
        return try {
            if (!Shizuku.pingBinder()) {
                ShizukuStatus.NOT_INSTALLED_OR_STOPPED
            } else if (Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED) {
                ShizukuStatus.READY
            } else {
                ShizukuStatus.PERMISSION_REQUIRED
            }
        } catch (_: Throwable) {
            ShizukuStatus.NOT_INSTALLED_OR_STOPPED
        }
    }

    fun requestPermission(requestCode: Int = 9001) {
        try {
            if (Shizuku.pingBinder() && Shizuku.checkSelfPermission() != PackageManager.PERMISSION_GRANTED) {
                Shizuku.requestPermission(requestCode)
            }
        } catch (_: Throwable) {
        }
    }

    fun startEnhancedCapture(): Boolean {
        if (currentStatus() != ShizukuStatus.READY) return false
        return try {
            Shizuku.bindUserService(userServiceArgs, connection)
            true
        } catch (_: Throwable) {
            false
        }
    }

    fun stopEnhancedCapture() {
        active.set(false)
        try {
            service?.stopCapture()
        } catch (_: Throwable) {
        }
        readerThread?.join(400)
        readerThread = null
        try {
            Shizuku.unbindUserService(userServiceArgs, connection, true)
        } catch (_: Throwable) {
        }
        service = null
        onStatusChanged(currentStatus())
    }
}
