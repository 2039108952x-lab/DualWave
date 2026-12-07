package io.dualwave.app.nativebridge

/**
 * Thin JNI gateway to `libdualwave_jni.so` (Oboe AAudio + Rust `libdualwave_ffi.so`).
 */
object NativeBridge {
    init {
        System.loadLibrary("dualwave_ffi")
        System.loadLibrary("dualwave_jni")
    }

    external fun nativeCreate(deviceName: String, dataDir: String): Long
    external fun nativeDestroy(ptr: Long)
    external fun nativeStartHubOutput(ptr: Long): Boolean
    external fun nativeStopHubOutput(ptr: Long)
    external fun nativePushSourceCapture(
        ptr: Long,
        pcm: FloatArray,
        frames: Int,
        sampleRate: Int,
        channels: Int,
    )
    external fun nativePollRemotePause(ptr: Long): Boolean
    external fun nativeCommandJson(ptr: Long, cmdJson: String): String
}
