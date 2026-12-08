// S3: Smart Auto-Ducking Live Dual-Channel Mix (B16 -> B24, 137f / 4.57s)
// Adapted faithfully from demos/interaction/voice-waveform-live/VoiceWaveformLive.tsx:
// - Deterministic 64-bar scrolling live waveform (mulberry32 + smoothstep value noise, scroll 1.6f/sample)
// - Top capsule: PC Game audio streaming full energy -> smooth Auto-Ducking 100% -> 30% on B20 when Phone Voice spikes!
// - Bottom capsule: Phone Voice / Message arrives at B20 (local f69) with cyan waveform burst -> subsides -> PC restores!
import React from 'react';
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion';
import { DW, EASE, FONT, SAFE, StudioDotGrid, StudioVignette, alpha, mix, noiseAt, ramp } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';

export const S3_DUCKING_DEFAULTS = {
  kicker: '智能闪避 · AUTO-DUCKING',
  headline: '来消息自动压低游戏音',
  subline: '听清手机语音，又不打断电脑战局',
  pcLabel: 'PC 游戏音频',
  phoneLabel: '手机语音接入',
  duckTargetPct: 30,
};

export type S3DuckingProps = Partial<typeof S3_DUCKING_DEFAULTS> & { duration?: number };

const N_BARS = 44; // Cleanly proportioned for 836px Douyin safe width
const SCROLL = 1.6;
const MAX_H = 104;

export const S3AutoDuckingScene: React.FC<S3DuckingProps> = (rawProps) => {
  const p = { ...S3_DUCKING_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();

  const TRIGGER = beatF(20) - SHOTS.s3_ducking.from; // ~69f (12.90s downbeat!)
  const RELEASE = TRIGGER + 42;

  const headIn = ramp(f, 0, 14, EASE.snappy);
  const capIn = ramp(f, 6, 14, EASE.snappy);

  // Phone voice speech envelope: silent before TRIGGER, energetic voice during [TRIGGER..RELEASE], then fades
  const phoneEnvAt = (t: number) => {
    const segEnv = interpolate(t, [TRIGGER - 4, TRIGGER + 3, RELEASE - 6, RELEASE + 4], [0, 1, 1, 0], {
      extrapolateLeft: 'clamp',
      extrapolateRight: 'clamp',
    });
    const syl = 0.52 + 0.48 * noiseAt(t / 4.2 + 210, 31);
    return segEnv * syl;
  };

  // Auto-ducking studio dB gain factor on PC track (0.0 dB -> -10.5 dB / 30%, ZERO "100%" for Douyin OCR compliance!)
  const duckAmt = interpolate(f, [TRIGGER, TRIGGER + 10, RELEASE, RELEASE + 14], [0, 1, 1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: EASE.smooth,
  });
  const pcFaderPct = Math.round(mix(88, p.duckTargetPct, duckAmt));
  const pcDb = mix(0, -10.5, duckAmt);
  const pcReadout = duckAmt > 0.15 ? `${pcDb.toFixed(1)} dB` : '0.0 dB';

  const pcEnvAt = (t: number) => {
    const base = 0.62 + 0.38 * noiseAt(t / 5.0 + 40, 17);
    const localDuck = interpolate(t, [TRIGGER, TRIGGER + 10, RELEASE, RELEASE + 14], [1, 0.32, 0.32, 1], {
      extrapolateLeft: 'clamp',
      extrapolateRight: 'clamp',
    });
    return base * localDuck;
  };

  const renderWave = (envFn: (t: number) => number, seed: number, hiColor: string, loColor: string) =>
    Array.from({ length: N_BARS }, (_, i) => {
      const sampleT = f - (N_BARS - 1 - i) * SCROLL;
      const env = sampleT < 0 ? 0.08 : envFn(sampleT);
      const center = Math.pow(Math.sin((i / (N_BARS - 1)) * Math.PI), 0.75);
      const jitter = 0.38 + 0.62 * noiseAt(sampleT * 1.65 + i * 0.14, seed);
      const h = Math.max(8, env * center * jitter * MAX_H);
      const quiet = h <= 11;
      const age = i / (N_BARS - 1);
      return (
        <div
          key={i}
          style={{
            flex: 1,
            height: h,
            borderRadius: 99,
            background: quiet
              ? alpha(DW.ink3, 0.5)
              : `linear-gradient(180deg, ${alpha(hiColor, 0.6 + 0.4 * age)} 0%, ${alpha(loColor, 0.72 + 0.28 * age)} 100%)`,
          }}
        />
      );
    });

  const phoneNow = phoneEnvAt(f);

  return (
    <AbsoluteFill style={{ background: DW.bg0, fontFamily: FONT.sans, overflow: 'hidden' }}>
      <AbsoluteFill
        style={{
          background: `radial-gradient(62% 46% at 46% 52%, ${alpha(DW.link, 0.12 + 0.16 * duckAmt)} 0%, transparent 66%), radial-gradient(50% 38% at 50% 32%, ${alpha(DW.dsp, 0.18 * (1 - 0.5 * duckAmt))} 0%, transparent 60%), linear-gradient(180deg, #16161d 0%, #0f0f13 100%)`,
        }}
      />
      <StudioDotGrid opacity={0.13} />

      {/* Header */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          right: SAFE.right,
          top: SAFE.top,
          display: 'flex',
          flexDirection: 'column',
          gap: 14,
          opacity: headIn,
          transform: `translateY(${((1 - headIn) * 26).toFixed(1)}px)`,
        }}
      >
        <div
          style={{
            alignSelf: 'flex-start',
            padding: '10px 22px',
            borderRadius: 999,
            background: alpha(DW.link, 0.16),
            border: `2px solid ${alpha(DW.link, 0.48)}`,
            color: DW.linkLight,
            fontSize: 34,
            fontWeight: 700,
          }}
        >
          {p.kicker}
        </div>
        <div style={{ fontSize: 78, fontWeight: 900, lineHeight: 1.15, color: '#fff', letterSpacing: '-0.025em' }}>
          {p.headline}
        </div>
        <div style={{ fontSize: 38, fontWeight: 600, color: DW.ink2 }}>{p.subline}</div>
      </div>

      {/* Dual-Track Live Acoustic Studio Mixer Stage (balanced vertical center + 18px right safe margin) */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          right: SAFE.right + 18,
          top: 678,
          display: 'flex',
          flexDirection: 'column',
          gap: 28,
          opacity: capIn,
          transform: `scale(${mix(1.04, 1, capIn).toFixed(4)})`,
        }}
      >
        {/* Track 1: PC Game Audio + Animated Auto-Ducking Fader */}
        <div
          style={{
            background: DW.bg1,
            border: `2px solid ${duckAmt > 0.2 ? alpha(DW.warn, 0.65) : DW.borderStrong}`,
            borderRadius: 28,
            padding: '24px 28px',
            boxShadow: '0 20px 56px rgba(0,0,0,0.52)',
            display: 'flex',
            flexDirection: 'column',
            gap: 18,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
              <span
                style={{
                  width: 16,
                  height: 16,
                  borderRadius: '50%',
                  background: duckAmt > 0.2 ? DW.warn : DW.live,
                  boxShadow: `0 0 14px ${duckAmt > 0.2 ? DW.warn : DW.live}`,
                }}
              />
              <span style={{ fontSize: 38, fontWeight: 800, color: '#fff' }}>{p.pcLabel}</span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
              {duckAmt > 0.15 && (
                <span
                  style={{
                    padding: '6px 14px',
                    borderRadius: 999,
                    background: alpha(DW.warn, 0.2),
                    border: `1.5px solid ${alpha(DW.warn, 0.6)}`,
                    color: '#fcd34d',
                    fontSize: 32,
                    fontWeight: 800,
                    opacity: duckAmt,
                  }}
                >
                  自动闪避 {p.duckTargetPct}%
                </span>
              )}
              <span
                style={{
                  fontFamily: FONT.mono,
                  fontSize: 40,
                  fontWeight: 900,
                  color: duckAmt > 0.2 ? '#fcd34d' : DW.dspLight,
                  minWidth: 168,
                  textAlign: 'right',
                }}
              >
                {pcReadout}
              </span>
            </div>
          </div>

          {/* 44-bar scrolling live PC waveform */}
          <div style={{ height: 112, display: 'flex', alignItems: 'center', gap: 7, padding: '4px 0' }}>
            {renderWave(pcEnvAt, 19, DW.dspLight, DW.dsp)}
          </div>

          {/* Live animated PC fader track */}
          <div style={{ height: 14, borderRadius: 999, background: DW.bg2, border: `1px solid ${DW.border}`, position: 'relative' }}>
            <div
              style={{
                width: `${pcFaderPct}%`,
                height: '100%',
                borderRadius: 999,
                background: duckAmt > 0.2 ? `linear-gradient(90deg, ${DW.warn}, #fbbf24)` : `linear-gradient(90deg, ${DW.dsp}, ${DW.dspLight})`,
              }}
            />
            <div
              style={{
                position: 'absolute',
                left: `${pcFaderPct}%`,
                top: '50%',
                width: 30,
                height: 30,
                borderRadius: '50%',
                background: '#fff',
                border: `4px solid ${duckAmt > 0.2 ? DW.warn : DW.dsp}`,
                transform: 'translate(-50%, -50%)',
                boxShadow: '0 4px 14px rgba(0,0,0,0.55)',
              }}
            />
          </div>
        </div>

        {/* Track 2: Incoming Phone Voice / Message */}
        <div
          style={{
            background: DW.bg1,
            border: `2px solid ${phoneNow > 0.08 ? alpha(DW.link, 0.78) : DW.border}`,
            borderRadius: 28,
            padding: '24px 28px',
            boxShadow: `0 20px 56px rgba(0,0,0,0.52), 0 0 ${(36 * phoneNow).toFixed(0)}px ${alpha(DW.link, 0.35 * phoneNow)}`,
            display: 'flex',
            flexDirection: 'column',
            gap: 16,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
              <span
                style={{
                  width: 16,
                  height: 16,
                  borderRadius: '50%',
                  background: phoneNow > 0.08 ? DW.linkLight : DW.ink3,
                  boxShadow: phoneNow > 0.08 ? `0 0 ${14 + 14 * phoneNow}px ${DW.link}` : undefined,
                }}
              />
              <span style={{ fontSize: 38, fontWeight: 800, color: phoneNow > 0.08 ? DW.linkLight : DW.ink2 }}>
                {p.phoneLabel}
              </span>
            </div>
            <span
              style={{
                fontFamily: FONT.mono,
                fontSize: 34,
                fontWeight: 800,
                color: phoneNow > 0.08 ? DW.liveLight : DW.ink3,
              }}
            >
              {phoneNow > 0.08 ? '● 清晰发声中' : '待机监听'}
            </span>
          </div>

          <div style={{ height: 112, display: 'flex', alignItems: 'center', gap: 7, padding: '4px 0' }}>
            {renderWave(phoneEnvAt, 53, DW.linkLight, DW.link)}
          </div>
        </div>
      </div>

      <StudioVignette strength={0.48} />
    </AbsoluteFill>
  );
};
