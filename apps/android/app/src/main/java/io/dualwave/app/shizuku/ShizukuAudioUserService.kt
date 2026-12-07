package io.dualwave.app.shizuku

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Process
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Runs inside Shizuku's privileged `shell` UserService process (holding CAPTURE_AUDIO_OUTPUT)
 * so DualWave can capture REMOTE_SUBMIX with zero MediaProjection consent dialog, capture
 * playback-capture-restricted apps, and cleanly mute local speaker output.
 */
class ShizukuAudioUserService : IShizukuAudioService.Stub() {
    private val running = AtomicBoolean(false)
    private val audioThreadBoosted = AtomicBoolean(false)
    private var record: AudioRecord? = null
    private var chunkSize = 240 * 2 // 5ms @ 48kHz stereo

    override fun destroy() {
        stopCapture()
        kotlin.system.exitProcess(0)
    }

    @SuppressLint("MissingPermission")
    override fun startCapture(sampleRate: Int, channels: Int): Boolean {
        if (running.getAndSet(true)) return true
        audioThreadBoosted.set(false)
        val chMask = if (channels >= 2) AudioFormat.CHANNEL_IN_STEREO else AudioFormat.CHANNEL_IN_MONO
        chunkSize = (sampleRate / 200) * channels // 5ms chunks — exact 1:1 alignment with MTU-safe lossless packets
        val minBuf = AudioRecord.getMinBufferSize(sampleRate, chMask, AudioFormat.ENCODING_PCM_FLOAT)
            .coerceAtLeast(chunkSize * 4 * 4)

        return try {
            val format = AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                .setSampleRate(sampleRate)
                .setChannelMask(chMask)
                .build()
            val ar = AudioRecord.Builder()
                .setAudioSource(MediaRecorder.AudioSource.REMOTE_SUBMIX)
                .setAudioFormat(format)
                .setBufferSizeInBytes(minBuf * 2)
                .build()
            if (ar.state != AudioRecord.STATE_INITIALIZED) {
                ar.release()
                running.set(false)
                false
            } else {
                record = ar
                ar.startRecording()
                true
            }
        } catch (_: Throwable) {
            running.set(false)
            false
        }
    }

    override fun stopCapture() {
        running.set(false)
        try {
            record?.stop()
        } catch (_: Throwable) {
        }
        try {
            record?.release()
        } catch (_: Throwable) {
        }
        record = null
    }

    override fun readChunk(): FloatArray {
        val ar = record ?: return FloatArray(0)
        if (!running.get()) return FloatArray(0)
        if (audioThreadBoosted.compareAndSet(false, true)) {
            try {
                Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            } catch (_: Throwable) {
            }
        }
        val buf = FloatArray(chunkSize)
        val read = ar.read(buf, 0, buf.size, AudioRecord.READ_BLOCKING)
        return if (read > 0) {
            if (read == buf.size) buf else buf.copyOf(read)
        } else {
            FloatArray(0)
        }
    }

    override fun isRunning(): Boolean = running.get()
}
