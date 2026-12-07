package io.dualwave.app.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat
import io.dualwave.app.data.MobilePrefsStore

/**
 * Starts DualWave's background foreground audio service automatically after device boot
 * when the user enables "开机自动启动后台服务" in Settings.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action ?: return
        if (action != Intent.ACTION_BOOT_COMPLETED && action != "android.intent.action.QUICKBOOT_POWERON") {
            return
        }
        val prefs = MobilePrefsStore(context).load()
        if (prefs.autostartOnBoot) {
            val svc = Intent(context, DualWaveForegroundService::class.java).apply {
                this.action = DualWaveForegroundService.ACTION_START
            }
            try {
                ContextCompat.startForegroundService(context, svc)
            } catch (_: Throwable) {
            }
        }
    }
}
