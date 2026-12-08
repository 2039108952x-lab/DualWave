// S2: Dual-Mode Toggle Hero (B8 -> B16, 137f / 4.57s)
// Adapted faithfully from demos/interaction/segmented-thumb-hero/SegmentedThumbHero.tsx:
// - Oversized Acoustic Studio segmented pill springs in from below (damping 14 / stiffness 120)
// - Oversized crisp arrow cursor glides from off-screen -> presses at B12 (local f69) with scale 0.86 + crimson ripple
// - Leading-edge / trailing-edge 8f rubber-stretch thumb slides cleanly into Mode 2 ("双设备同时发声")
// - Real 4x DualWave desktop-dual-card.png glides up underneath to anchor real product proof!
import React from 'react';
import { AbsoluteFill, Easing, Img, interpolate, spring, staticFile, useCurrentFrame, useVideoConfig } from 'remotion';
import { DW, EASE, FONT, SAFE, StudioDotGrid, StudioVignette, alpha, mix, mixColor, ramp } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';

export const S2_DUALMODE_DEFAULTS = {
  kicker: '双模自由切换 · 一键掌控',
  headline: '谁发声切谁\n也能同时发声',
  leftLabel: '谁发声切谁',
  rightLabel: '双设备同时发声',
  caption: '支持 350ms 防抖抢占 · 或双端实时混音',
  accent: DW.dsp,
};

export type S2DualModeProps = Partial<typeof S2_DUALMODE_DEFAULTS> & { duration?: number };

export const S2DualModeScene: React.FC<S2DualModeProps> = (rawProps) => {
  const p = { ...S2_DUALMODE_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();
  const { fps } = useVideoConfig();

  // Anchor click/slide strictly to B12 downbeat!
  const CLICK = beatF(12) - SHOTS.s2_dualmode.from; // ~69f
  const CURSOR_IN = CLICK - 24;
  const SLIDE = CLICK + 2;
  const SLIDE_END = SLIDE + 8; // Exact 8f heartbeat from segmented-thumb-hero spec!

  const headIn = ramp(f, 0, 14, EASE.snappy);
  const floatT = spring({ frame: f, fps, config: { damping: 14, stiffness: 120, mass: 0.9 } });
  const ctrlY = mix(150, 0, floatT);

  // Oversized vertical-adapted segmented control fitting Douyin 9:16 safe width with >=22px right buffer
  const CW = 824;
  const CH = 166;
  const PAD = 12;
  const SEGW = (CW - PAD * 2) / 2;
  const TH = CH - PAD * 2;

  const curT = interpolate(f, [CURSOR_IN, CLICK - 2], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.out(Easing.cubic),
  });
  // Clean cursor exit after switch lands so button typography is 100% unobstructed!
  const curExit = ramp(f, SLIDE_END + 6, 14, EASE.in);
  const curX = mix(980, SAFE.left + CW * 0.72, curT) + curExit * 95;
  const curY = mix(910, 815, curT) + curExit * 68;
  const curOp = (1 - curExit) * Math.min(1, Math.max(0, (f - CURSOR_IN) / 5));
  const press = interpolate(f, [CLICK, CLICK + 3, CLICK + 7], [0, 1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  // 8f rubber-stretch thumb with 1.5% settle overshoot (exact SegmentedThumbHero math)
  const slide = (fr: number, ease: (x: number) => number) =>
    interpolate(fr, [SLIDE, SLIDE_END], [0, 1], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp', easing: ease });
  const thumbT = slide(f, Easing.out(Easing.cubic));
  const settle = (fr: number) =>
    fr < SLIDE_END ? 0 : 0.015 * Math.sin(Math.min(1, (fr - SLIDE_END) / 6) * Math.PI) * (1 - Math.min(1, (fr - SLIDE_END) / 6));
  const leadAt = (fr: number) => slide(fr, Easing.out(Easing.poly(4))) + settle(fr);
  const trailAt = (fr: number) => slide(fr, Easing.out(Easing.quad)) + settle(fr);
  const thumbL = PAD + trailAt(f) * SEGW;
  const thumbR = PAD + SEGW + leadAt(f) * SEGW;

  const iconIn = spring({ frame: Math.max(0, f - SLIDE_END), fps, config: { damping: 10, stiffness: 220, mass: 0.6 } });
  const rightIconScale = f >= SLIDE_END ? iconIn : 0;
  const leftIconScale = interpolate(f, [SLIDE, SLIDE + 6], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.in(Easing.cubic),
  });

  const rippleT = interpolate(f, [CLICK, CLICK + 12], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.out(Easing.quad),
  });
  const activeRight = Math.min(1, Math.max(0, (thumbT - 0.18) / 0.64));

  // Real 4x DualWave Desktop Dual-Mode card proof rises softly below
  const cardIn = ramp(f, 16, 18, EASE.snappy);
  const cardGlow = ramp(f, SLIDE_END, 12, EASE.out);

  return (
    <AbsoluteFill style={{ background: DW.bg0, fontFamily: FONT.sans, overflow: 'hidden' }}>
      <AbsoluteFill
        style={{
          background: `radial-gradient(66% 45% at 46% 44%, ${alpha(p.accent, 0.22)} 0%, transparent 65%), linear-gradient(180deg, #17171f 0%, #101014 100%)`,
        }}
      />
      <StudioDotGrid opacity={0.13} />

      {/* Safe-Zone Header */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          right: SAFE.right,
          top: SAFE.top,
          display: 'flex',
          flexDirection: 'column',
          gap: 16,
          opacity: headIn,
          transform: `translateY(${((1 - headIn) * 28).toFixed(1)}px)`,
        }}
      >
        <div
          style={{
            alignSelf: 'flex-start',
            padding: '10px 22px',
            borderRadius: 999,
            background: alpha(p.accent, 0.16),
            border: `2px solid ${alpha(p.accent, 0.5)}`,
            color: DW.dspLight,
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
            lineHeight: 1.15,
            letterSpacing: '-0.025em',
            color: '#fff',
            whiteSpace: 'pre-line',
          }}
        >
          {p.headline}
        </div>
      </div>

      {/* Hero Oversized Segmented Control (Recessed dark studio track + glowing crimson thumb) */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          top: 720,
          width: CW,
          height: CH,
          borderRadius: CH / 2,
          background: 'linear-gradient(180deg, #0d0d11 0%, #14141a 100%)',
          border: `2px solid ${DW.borderStrong}`,
          boxShadow: `inset 0 4px 14px rgba(0,0,0,0.65), 0 ${mix(40, 20, floatT).toFixed(0)}px 64px rgba(0,0,0,0.55)`,
          transform: `translateY(${ctrlY.toFixed(1)}px)`,
          opacity: Math.min(1, floatT * 1.5),
          display: 'flex',
          alignItems: 'center',
          padding: PAD,
        }}
      >
        {/* Sliding Crimson Thumb */}
        <div
          style={{
            position: 'absolute',
            left: thumbL,
            top: PAD,
            width: thumbR - thumbL,
            height: TH,
            borderRadius: TH / 2,
            background: `linear-gradient(180deg, ${DW.dspLight} 0%, ${p.accent} 100%)`,
            boxShadow: `inset 0 2px 0 rgba(255,255,255,0.32), 0 12px 32px ${alpha(p.accent, 0.45)}`,
            zIndex: 1,
          }}
        />

        {/* Click Ripple pinned to click point above thumb */}
        {rippleT > 0 && rippleT < 1 && (
          <div
            style={{
              position: 'absolute',
              left: CW * 0.72 - 110 * rippleT,
              top: CH * 0.52 - 110 * rippleT,
              width: 220 * rippleT,
              height: 220 * rippleT,
              borderRadius: '50%',
              border: `4px solid ${DW.linkLight}`,
              opacity: (1 - rippleT) * 0.9,
              zIndex: 3,
              pointerEvents: 'none',
            }}
          />
        )}

        {/* Segment 1: Exclusive */}
        <div
          style={{
            width: SEGW,
            height: TH,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 12,
            position: 'relative',
            zIndex: 2,
            fontSize: 42,
            fontWeight: 800,
            color: mixColor(DW.ink2, '#ffffff', 1 - activeRight),
          }}
        >
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              width: leftIconScale < 0.05 ? 0 : 38,
              transform: `scale(${leftIconScale.toFixed(3)})`,
              overflow: 'hidden',
              justifyContent: 'center',
            }}
          >
            <svg width={34} height={34} viewBox="0 0 24 24" fill="none" stroke="#ffffff" strokeWidth={2.4} strokeLinecap="round" strokeLinejoin="round">
              <path d="M13 2 L4 14 H12 L11 22 L20 10 H12 Z" />
            </svg>
          </span>
          {p.leftLabel}
        </div>

        {/* Segment 2: Simultaneous Mix */}
        <div
          style={{
            width: SEGW,
            height: TH,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 12,
            position: 'relative',
            zIndex: 2,
            fontSize: 42,
            fontWeight: 800,
            color: mixColor(DW.ink2, '#ffffff', activeRight),
          }}
        >
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              width: rightIconScale < 0.05 ? 0 : 40,
              transform: `scale(${rightIconScale.toFixed(3)})`,
              overflow: 'hidden',
              justifyContent: 'center',
            }}
          >
            <svg width={36} height={36} viewBox="0 0 24 24" fill="none" stroke="#ffffff" strokeWidth={2.3} strokeLinecap="round" strokeLinejoin="round">
              <path d="M3 18v-6a9 9 0 0 1 18 0v6" />
              <path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z" />
            </svg>
          </span>
          {p.rightLabel}
        </div>
      </div>

      {/* Real 4x DualWave Desktop Dual-Mode Card Capture — switches from Mode 1 to Mode 2 in exact sync! */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          top: 942,
          width: CW,
          borderRadius: 22,
          overflow: 'hidden',
          border: `2px solid ${cardGlow > 0.1 ? alpha(p.accent, 0.35 + cardGlow * 0.4) : DW.borderStrong}`,
          boxShadow: `0 24px 60px rgba(0,0,0,0.55), 0 0 ${(28 * cardGlow).toFixed(0)}px ${alpha(p.accent, 0.25 * cardGlow)}`,
          opacity: cardIn,
          transform: `translateY(${((1 - cardIn) * 44).toFixed(1)}px)`,
        }}
      >
        <Img
          src={staticFile('textures/desktop-dual-card-mode1.png')}
          style={{ width: '100%', height: 'auto', display: 'block' }}
        />
        <Img
          src={staticFile('textures/desktop-dual-card.png')}
          style={{
            position: 'absolute',
            inset: 0,
            width: '100%',
            height: '100%',
            display: 'block',
            opacity: activeRight,
          }}
        />
      </div>

      {/* Bottom Safe Caption (above 470px Douyin bottom reserve) */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          right: SAFE.right,
          top: 1295,
          fontSize: 38,
          fontWeight: 700,
          color: DW.linkLight,
          opacity: ramp(f, SLIDE_END + 4, 12, EASE.out),
          transform: `translateY(${((1 - ramp(f, SLIDE_END + 4, 12, EASE.out)) * 16).toFixed(1)}px)`,
        }}
      >
        ✓ {p.caption}
      </div>

      {/* Crisp Oversized Pointer Cursor (exits cleanly right after click!) */}
      {f >= CURSOR_IN && curOp > 0.01 && (
        <svg
          width={92}
          height={106}
          viewBox="0 0 26 30"
          style={{
            position: 'absolute',
            left: curX,
            top: curY,
            opacity: curOp,
            transform: `scale(${(1 - press * 0.14).toFixed(3)})`,
            transformOrigin: '15% 10%',
            filter: 'drop-shadow(0 12px 22px rgba(0,0,0,0.65))',
            zIndex: 10,
          }}
        >
          <path
            d="M4 2 L4 24 L9.5 18.5 L13 27 L16.8 25.4 L13.3 17 L21 17 Z"
            fill="#ffffff"
            stroke="#121215"
            strokeWidth={1.8}
            strokeLinejoin="round"
          />
        </svg>
      )}

      <StudioVignette strength={0.48} />
    </AbsoluteFill>
  );
};
