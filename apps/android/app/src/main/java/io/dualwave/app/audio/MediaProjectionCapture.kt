package io.dualwave.app.audio

import android.annotation.SuppressLint
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.os.Process
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Standard Android 10+ (API 29+) non-root system playback capture via MediaProjection.
 * Feeds 48 kHz Stereo Float32 frames straight into Rust encoder via `onPcm`.
 */
class MediaProjectionCapture(
    private val onPcm: (FloatArray, Int, Int, Int) -> Unit,
) {
    private val running = AtomicBoolean(false)
    private var worker: Thread? = null
    private var record: AudioRecord? = null

    @SuppressLint("MissingPermission")
    fun start(projection: MediaProjection): Boolean {
        if (running.getAndSet(true)) return true

        val config = AudioPlaybackCaptureConfiguration.Builder(projection)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .build()

        val sampleRate = 48_000
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
            .setSampleRate(sampleRate)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()

        val minBuf = AudioRecord.getMinBufferSize(
            sampleRate,
            AudioFormat.CHANNEL_IN_STEREO,
            AudioFormat.ENCODING_PCM_FLOAT,
        ).coerceAtLeast(480 * 2 * 4)

        val audioRecord = AudioRecord.Builder()
            .setAudioFormat(format)
            .setBufferSizeInBytes(minBuf * 2)
            .setAudioPlaybackCaptureConfig(config)
            .build()

        if (audioRecord.state != AudioRecord.STATE_INITIALIZED) {
            audioRecord.release()
            running.set(false)
            return false
        }

        record = audioRecord
        audioRecord.startRecording()

        worker = Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            val chunkFrames = 240 // 5ms @ 48kHz — exact 1:1 alignment with MTU-safe lossless packets
            val pcm = FloatArray(chunkFrames * 2)
            while (running.get()) {
                val read = audioRecord.read(pcm, 0, pcm.size, AudioRecord.READ_BLOCKING)
                if (read > 0) {
                    onPcm(pcm, read / 2, sampleRate, 2)
                }
            }
        }, "dw-android-mp-capture").apply { start() }
        return true
    }

    fun stop() {
        running.set(false)
        try {
            record?.stop()
        } catch (_: Throwable) {
        }
        worker?.join(500)
        worker = null
        try {
            record?.release()
        } catch (_: Throwable) {
        }
        record = null
    }
}
