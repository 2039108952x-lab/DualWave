package io.dualwave.app.audio

import android.content.Context
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Handler
import android.os.Looper

data class ConnectedHeadphone(
    val id: String,
    val name: String,
)

/**
 * Watches wired, USB-C, and Bluetooth headphone attachment/detachment to automatically
 * restore per-headphone EQ presets and optionally switch Hub role.
 */
class HeadphoneWatcher(
    context: Context,
    private val onChanged: (ConnectedHeadphone?) -> Unit,
) {
    private val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private var registered = false

    private val callback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            onChanged(currentHeadphone())
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            onChanged(currentHeadphone())
        }
    }

    fun start() {
        if (!registered) {
            audioManager.registerAudioDeviceCallback(callback, Handler(Looper.getMainLooper()))
            registered = true
            onChanged(currentHeadphone())
        }
    }

    fun stop() {
        if (registered) {
            audioManager.unregisterAudioDeviceCallback(callback)
            registered = false
        }
    }

    fun currentHeadphone(): ConnectedHeadphone? {
        val outputs = audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val hp = outputs.firstOrNull { d ->
            when (d.type) {
                AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
                AudioDeviceInfo.TYPE_BLE_HEADSET,
                AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                AudioDeviceInfo.TYPE_WIRED_HEADSET,
                AudioDeviceInfo.TYPE_USB_HEADSET,
                AudioDeviceInfo.TYPE_USB_DEVICE -> true
                else -> false
            }
        } ?: return null
        val addr = hp.address.takeIf { it.isNotBlank() } ?: "type_${hp.type}_${hp.id}"
        val label = hp.productName?.toString()?.takeIf { it.isNotBlank() } ?: "Headphone"
        return ConnectedHeadphone(id = "${label}_$addr", name = label)
    }
}
