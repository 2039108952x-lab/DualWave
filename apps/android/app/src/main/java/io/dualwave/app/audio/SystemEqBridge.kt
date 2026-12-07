package io.dualwave.app.audio

import android.media.audiofx.DynamicsProcessing
import io.dualwave.app.model.DspSettingsDto

/**
 * Applies DualWave's EQ + Bass + Clarity + Limiter globally to local Android apps
 * when Android acts as Hub (using Android 9+ official DynamicsProcessing API on session 0).
 */
class SystemEqBridge {
    private var dp: DynamicsProcessing? = null
    private var currentBandCount: Int = 10

    fun apply(settings: DspSettingsDto) {
        try {
            val bands = settings.bandFreqsHz.size.coerceIn(5, 31)
            if (dp == null || currentBandCount != bands) {
                release()
                val cfg = DynamicsProcessing.Config.Builder(
                    DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION,
                    2,
                    true, bands,   // preEq
                    true, 3,       // mbc (multiband compressor for Dynamic Boost)
                    false, 0,      // postEq
                    true,          // limiter (-0.3 dBFS safety)
                ).build()
                dp = DynamicsProcessing(0, 0, cfg)
                currentBandCount = bands
            }

            val instance = dp ?: return
            instance.enabled = settings.power
            if (!settings.power) return

            instance.setInputGainAllChannelsTo(settings.masterGainDb.coerceIn(-20f, 20f))

            val eq = DynamicsProcessing.Eq(true, settings.eqEnabled, bands)
            for (i in 0 until bands) {
                val cutoff = settings.bandFreqsHz.getOrElse(i) { 1000f }
                var gain = settings.bandGainsDb.getOrElse(i) { 0f }
                // Blend Bass Boost & Clarity sliders smoothly into system EQ for local Android apps
                if (cutoff <= 130f) gain += settings.bassBoost * 0.9f
                if (cutoff >= 4000f) gain += settings.clarity * 0.45f
                eq.setBand(i, DynamicsProcessing.EqBand(true, cutoff, gain.coerceIn(-12f, 15f)))
            }
            instance.setPreEqAllChannelsTo(eq)

            val limiter = DynamicsProcessing.Limiter(
                true, true, 0, 1.0f, 45.0f, 10.0f, -0.3f, settings.dynamicBoost * 0.6f
            )
            instance.setLimiterAllChannelsTo(limiter)
        } catch (_: Throwable) {
            // Some OEM ROMs restrict session 0 DynamicsProcessing; incoming PC stream still runs full Rust DSP!
        }
    }

    fun release() {
        try {
            dp?.enabled = false
            dp?.release()
        } catch (_: Throwable) {
        }
        dp = null
    }
}
