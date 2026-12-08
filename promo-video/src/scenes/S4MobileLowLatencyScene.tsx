// S4: Mobile 5ms Low-Latency + Lossless Audio + Dual Wired/Wireless (B24 -> B34, 172f / 5.73s)
// Adapted faithfully from demos/effects/radial-ripple-phone-chips/RadialRipplePhoneChips.tsx for 9:16 Douyin safe zone:
// - 4 dark acoustic concentric breathing rings (scale 1 +/- 0.055, phase offset 1.7 rad)
// - Titanium-framed 1:1 Compose-token Android showcase (textures/android-phone.png, 3x DPI, ZERO QR code!)
// - 3 staggered spring-pop feature chips arriving on exact downbeats B26, B28, B30 inside safe zone
import React from 'react';
import { AbsoluteFill, Img, spring, staticFile, useCurrentFrame, useVideoConfig } from 'remotion';
import { DW, EASE, FONT, SAFE, StudioDotGrid, StudioVignette, alpha, ramp } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';

export const S4_MOBILE_DEFAULTS = {
  kicker: '手机端 · 低延迟高音质',
  headline: '5ms 级低延迟\n原声直传',
  chip1Title: '5ms 级低延迟',
  chip1Sub: 'Oboe 原生引擎',
  chip2Title: '24-bit 无损音质',
  chip2Sub: '48kHz 原声直传',
  chip3Title: 'Wi-Fi / USB 直连',
  chip3Sub: '有线稳 · 无线自由',
  accentLink: DW.link,
  accentDsp: DW.dsp,
};

export type S4MobileProps = Partial<typeof S4_MOBILE_DEFAULTS> & { duration?: number };

const RINGS = [
  { size: 1580, bg: '#15161d', border: 'rgba(0,184,230,0.12)' },
  { size: 1200, bg: '#181a24', border: 'rgba(0,184,230,0.16)' },
  { size: 840, bg: '#1c1f2b', border: 'rgba(230,52,98,0.18)' },
  { size: 520, bg: '#212433', border: 'rgba(86,221,255,0.22)' },
].map((r, i) => ({ ...r, phase: i * 1.7 }));

const ChipSvg: React.FC<{ kind: 'bolt' | 'wave' | 'cable'; color: string }> = ({ kind, color }) => (
  <div
    style={{
      width: 56,
      height: 56,
      borderRadius: 18,
      flex: 'none',
      background: alpha(color, 0.2),
      border: `1.5px solid ${alpha(color, 0.55)}`,
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      boxShadow: `inset 0 1px 0 ${alpha('#ffffff', 0.18)}`,
    }}
  >
    <svg width={28} height={28} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round">
      {kind === 'bolt' && <path d="M13 2 L4 14 H12 L11 22 L20 10 H12 Z" />}
      {kind === 'wave' && (
        <>
          <path d="M3 12 H6 L8.5 5 L12 19 L15.5 8 L18 12 H21" />
        </>
      )}
      {kind === 'cable' && (
        <>
          <path d="M5 12.55a11 11 0 0 1 14.08 0" />
          <path d="M8.53 16.11a6 6 0 0 1 6.95 0" />
          <circle cx={12} cy={19.5} r={1.2} fill={color} />
        </>
      )}
    </svg>
  </div>
);

export const S4MobileLowLatencyScene: React.FC<S4MobileProps> = (rawProps) => {
  const p = { ...S4_MOBILE_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();
  const { fps } = useVideoConfig();

  const dur = rawProps.duration ?? SHOTS.s4_mobile.duration;
  const t = Math.min(1, f / Math.max(1, dur - 1));

  // Beat-synced chip pop timings: B26, B28, B30
  const C1 = beatF(26) - SHOTS.s4_mobile.from; // ~34f
  const C2 = beatF(28) - SHOTS.s4_mobile.from; // ~69f
  const C3 = beatF(30) - SHOTS.s4_mobile.from; // ~103f

  const headIn = ramp(f, 0, 14, EASE.snappy);
  const rise = ramp(f, 0, 24, EASE.snappy);
  const phoneY = (1 - rise) * 86;
  const phoneOp = Math.min(1, rise * 2.2);

  // Phone positioned cleanly on left half of Douyin safe zone (x=64..446, y=560..1364), leaving 18px right safe margin for chips!
  const PW = 382;
  const PH = 804;
  const PX = SAFE.left; // 64px
  const PY = 560;
  const RING_CX = PX + PW * 0.56;
  const RING_CY = PY + PH * 0.5;

  const chipAnim = (t0: number, ph: number): React.CSSProperties => {
    const s = f >= t0 ? spring({ frame: f - t0, fps, config: { damping: 13, stiffness: 190, mass: 0.85 } }) : 0;
    const slide = ramp(f, t0, 18, EASE.snappy);
    const floatIn = ramp(f, t0 + 18, 22, EASE.smooth);
    const fl = Math.sin(t * Math.PI * 2 * 2 + ph) * 7 * floatIn;
    return {
      opacity: Math.min(1, Math.max(0, (f - t0) / 5)),
      transform: `translateX(${((1 - slide) * -32).toFixed(2)}px) translateY(${fl.toFixed(2)}px) scale(${(0.82 + 0.18 * s).toFixed(4)})`,
      transformOrigin: 'left center',
    };
  };

  const chips = [
    { t0: C1, ph: 0.0, top: 642, kind: 'bolt' as const, color: DW.linkLight, title: p.chip1Title, sub: p.chip1Sub },
    { t0: C2, ph: 1.7, top: 860, kind: 'wave' as const, color: DW.dspLight, title: p.chip2Title, sub: p.chip2Sub },
    { t0: C3, ph: 3.4, top: 1078, kind: 'cable' as const, color: DW.liveLight, title: p.chip3Title, sub: p.chip3Sub },
  ];

  return (
    <AbsoluteFill style={{ background: DW.bg0, fontFamily: FONT.sans, overflow: 'hidden' }}>
      {/* Four concentric acoustic studio breathing rings */}
      {RINGS.map(({ size, bg, border, phase }, i) => (
        <div
          key={i}
          style={{
            position: 'absolute',
            left: RING_CX - size / 2,
            top: RING_CY - size / 2,
            width: size,
            height: size,
            borderRadius: '50%',
            background: `linear-gradient(180deg, rgba(255,255,255,0.04) 0%, rgba(255,255,255,0) 45%), ${bg}`,
            border: `1.5px solid ${border}`,
            boxShadow: `inset 0 2px 0 rgba(255,255,255,0.06), 0 12px 48px rgba(0,0,0,${(0.24 + i * 0.06).toFixed(2)})`,
            transform: `scale(${(1 + 0.055 * Math.sin(t * Math.PI * 2 * 1.5 + phase)).toFixed(5)})`,
          }}
        />
      ))}

      {/* Soft center acoustic glow behind phone */}
      <AbsoluteFill
        style={{
          background: `radial-gradient(ellipse 46% 34% at 32% 52%, ${alpha(p.accentLink, 0.22)} 0%, ${alpha(p.accentDsp, 0.08)} 48%, transparent 74%)`,
          pointerEvents: 'none',
        }}
      />
      <StudioDotGrid opacity={0.1} />

      {/* Douyin Safe-Zone Header (top 250..500) */}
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
            background: alpha(p.accentLink, 0.16),
            border: `2px solid ${alpha(p.accentLink, 0.5)}`,
            color: DW.linkLight,
            fontSize: 34,
            fontWeight: 700,
          }}
        >
          {p.kicker}
        </div>
        <div
          style={{
            fontSize: 80,
            fontWeight: 900,
            lineHeight: 1.13,
            letterSpacing: '-0.025em',
            color: '#ffffff',
            whiteSpace: 'pre-line',
          }}
        >
          {p.headline}
        </div>
      </div>

      {/* Real Titanium-Framed Android Phone Mockup (left half of safe zone) */}
      <div
        style={{
          position: 'absolute',
          left: PX,
          top: PY,
          width: PW,
          height: PH,
          transform: `translateY(${phoneY.toFixed(2)}px)`,
          opacity: phoneOp,
        }}
      >
        {/* Contact & soft ambient floor shadow */}
        <div
          style={{
            position: 'absolute',
            inset: 0,
            borderRadius: 56,
            boxShadow: `0 6px 16px rgba(0,0,0,0.45), 0 ${(34 + (1 - rise) * 28).toFixed(0)}px ${(72 + (1 - rise) * 32).toFixed(0)}px -14px rgba(0,0,0,0.75), 0 0 60px ${alpha(p.accentLink, 0.2)}`,
          }}
        />
        {/* Physical side buttons */}
        {[
          { side: -1, y: 170, h: 52 },
          { side: -1, y: 240, h: 52 },
          { side: 1, y: 205, h: 86 },
        ].map((b, i) => (
          <div
            key={i}
            style={{
              position: 'absolute',
              top: b.y,
              width: 5,
              height: b.h,
              borderRadius: 3,
              left: b.side < 0 ? -3.5 : PW - 1.5,
              background: 'linear-gradient(90deg, #3c3e4a, #7d8194, #3c3e4a)',
            }}
          />
        ))}
        {/* Dark titanium outer bezel */}
        <div
          style={{
            position: 'absolute',
            inset: 0,
            borderRadius: 56,
            padding: 10,
            background: 'linear-gradient(145deg, #5c6070 0%, #2c2e38 30%, #4b4f5e 56%, #1f2028 82%, #3f4250 100%)',
            boxShadow: 'inset 0 0 0 1.5px rgba(255,255,255,0.22), inset 0 0 0 3px rgba(0,0,0,0.45)',
            boxSizing: 'border-box',
          }}
        >
          {/* Inner OLED black bezel */}
          <div
            style={{
              position: 'relative',
              width: '100%',
              height: '100%',
              borderRadius: 46,
              background: '#08080b',
              padding: 7,
              boxSizing: 'border-box',
            }}
          >
            {/* 3x DPI DualWave Android DualModeTab showcase (1:1 Compose tokens, full-bleed, ZERO QR & ZERO clipping) */}
            <div
              style={{
                position: 'relative',
                width: '100%',
                height: '100%',
                borderRadius: 40,
                background: '#121215',
                overflow: 'hidden',
              }}
            >
              <Img
                src={staticFile('textures/android-phone.png')}
                style={{
                  position: 'absolute',
                  inset: 0,
                  width: '100%',
                  height: '100%',
                  objectFit: 'cover',
                  objectPosition: 'top center',
                  display: 'block',
                }}
              />
              {/* Crisp static diagonal glass reflection */}
              <div
                style={{
                  position: 'absolute',
                  inset: 0,
                  pointerEvents: 'none',
                  background:
                    'linear-gradient(118deg, rgba(255,255,255,0) 30%, rgba(255,255,255,0.08) 43%, rgba(255,255,255,0) 55%)',
                }}
              />
            </div>
          </div>
        </div>
      </div>

      {/* 3 Staggered Spring-Pop Feature Chips (strictly inside Douyin safe width x=464..892, Q11 >=32px subtitle readability!) */}
      {chips.map((c, idx) => (
        <div
          key={idx}
          style={{
            position: 'absolute',
            left: PX + PW + 18, // 464px
            top: c.top,
            width: SAFE.left + SAFE.width - 18 - (PX + PW + 18), // 428px -> right edge at 892px!
            padding: '18px 16px',
            borderRadius: 26,
            background: 'linear-gradient(180deg, rgba(32,33,42,0.96) 0%, rgba(21,22,29,0.98) 100%)',
            border: `2px solid ${alpha(c.color, 0.5)}`,
            boxShadow: `inset 0 1px 0 rgba(255,255,255,0.12), 0 18px 42px rgba(0,0,0,0.6), 0 0 28px ${alpha(c.color, 0.16)}`,
            display: 'flex',
            alignItems: 'center',
            gap: 14,
            boxSizing: 'border-box',
            ...chipAnim(c.t0, c.ph),
          }}
        >
          <ChipSvg kind={c.kind} color={c.color} />
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6, minWidth: 0 }}>
            <div style={{ fontSize: 36, fontWeight: 900, color: '#ffffff', lineHeight: 1.12, whiteSpace: 'nowrap' }}>
              {c.title}
            </div>
            <div style={{ fontSize: 32, fontWeight: 700, color: DW.ink2, lineHeight: 1.2, whiteSpace: 'nowrap' }}>
              {c.sub}
            </div>
          </div>
        </div>
      ))}

      <StudioVignette strength={0.5} />
    </AbsoluteFill>
  );
};
