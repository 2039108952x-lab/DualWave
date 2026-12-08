// S7: Brand Shrink & Wordmark Lockup Outro (B56 -> B68, 206f / 6.87s)
// Adapted faithfully from demos/outro/logo-shrink-wordmark-lockup/LogoShrinkWordmarkLockup.tsx for 9:16 Douyin safe zone:
// - Glowing crimson/cyan split double-arc shrinks (5.2 -> 1.0) while counter-rotating -150deg + motion scale ghosts
// - Overshoot brake + single shockwave ring EXACTLY on SLAM #3 B60 (local f69) -> crossfade into official DualWave Plan A mark (no mark rotation!)
// - Mark shifts left -> "DualWave" letter-by-letter slide + deblur -> Douyin-compliant open-source tagline & badge -> 2.3s calm hold!
// - Douyin Compliance: ZERO external URLs, ZERO QR codes, ZERO off-platform CTAs, ZERO extreme words.
import React from 'react';
import { AbsoluteFill, Easing, useCurrentFrame } from 'remotion';
import { DW, DualWaveMarkSvg, FONT, SAFE, StudioDotGrid, StudioVignette, alpha, mix, seg } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';

export const S7_OUTRO_DEFAULTS = {
  wordmark: 'DualWave',
  tagline: '跨平台免费开源双模耳机中枢',
  platforms: 'Windows 11  ·  Android 10+',
  projectBadge: '开源项目名：DualWave',
  accent: DW.dsp,
  accentLink: DW.link,
};

export type S7OutroProps = Partial<typeof S7_OUTRO_DEFAULTS> & { duration?: number };

const E_INOUT_CUBIC = Easing.inOut(Easing.cubic);
const E_OUT_CUBIC = Easing.out(Easing.cubic);
const E_INOUT_QUAD = Easing.inOut(Easing.quad);
const E_OUT_QUAD = Easing.out(Easing.quad);

const arcPath = (cx: number, cy: number, r: number, a0: number, a1: number) => {
  const pt = (a: number) => [cx + r * Math.cos((a * Math.PI) / 180), cy + r * Math.sin((a * Math.PI) / 180)];
  const [x0, y0] = pt(a0);
  const [x1, y1] = pt(a1);
  const large = Math.abs(a1 - a0) > 180 ? 1 : 0;
  return `M${x0.toFixed(2)},${y0.toFixed(2)} A${r},${r} 0 ${large} 1 ${x1.toFixed(2)},${y1.toFixed(2)}`;
};

export const S7BrandOutroScene: React.FC<S7OutroProps> = (rawProps) => {
  const p = { ...S7_OUTRO_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();

  const dur = rawProps.duration ?? SHOTS.s7_outro.duration; // 206f
  const t = Math.min(1, f / Math.max(1, dur - 1));
  const DT = 1 / Math.max(1, dur - 1);

  // Align overshoot brake & shockwave strictly to SLAM #3 B60 (local ~69f -> t ≈ 0.335)
  const brakeT = (beatF(60) - SHOTS.s7_outro.from) / Math.max(1, dur - 1); // ~0.335

  const scaleAt = (u: number) => {
    const k = seg(u, 0.02, brakeT, E_INOUT_CUBIC);
    const brake = Math.sin(seg(u, brakeT - 0.02, brakeT + 0.08) * Math.PI) * 0.065;
    return mix(5.0, 1.0, k) * (1 + brake);
  };
  const spinAt = (u: number) => -150 * seg(u, 0.0, brakeT + 0.02, E_OUT_CUBIC);

  const s = scaleAt(t);
  const spin = spinAt(t);

  // Lockup horizontal shift inside SAFE.centerX (487px): icon (112px) + gap (24px) + measured wordmark (468px) = 604px
  // Measured actual rendered width of "DualWave" @ 94px/900 YaHei UI is ~466px -> SHIFT = -246, ROW_LEFT = -166 aligns group center dead-on 487px!
  const ICON = 112;
  const GAP = 24;
  const WORD_W = 468;
  const SHIFT = -(ICON + GAP + WORD_W) / 2 + ICON / 2; // -246px
  const ROW_LEFT = SHIFT + ICON / 2 + GAP; // -166px

  const shift = seg(t, brakeT + 0.04, brakeT + 0.14, E_INOUT_CUBIC) * SHIFT;
  const heal = seg(t, 0.12, brakeT, E_INOUT_QUAD);
  const markIn = seg(t, brakeT - 0.05, brakeT + 0.02, E_INOUT_QUAD);

  // Velocity-proportional scale motion ghosts (zero when still)
  const ds = Math.abs(scaleAt(t) - scaleAt(Math.max(0, t - DT)));
  const trail = Math.min(1, ds / 0.28);

  // Single crisp concentric shockwave starting right on B60 brake (visible burst right at f1073!)
  const wave = seg(t, brakeT - 0.015, brakeT + 0.14, E_OUT_CUBIC);

  // Collapsing studio halo -> gentle calm aura during final 2.3s hold
  const haloR = mix(440, 175, seg(t, 0.02, brakeT + 0.02, E_INOUT_CUBIC));
  const haloA = 0.56 - 0.28 * seg(t, brakeT + 0.02, brakeT + 0.2, E_OUT_CUBIC);

  const CX = SAFE.centerX; // 487px
  const CY = 805; // Upper-middle of Douyin unobstructed band, leaving room for tagline + badge cleanly above bottom 470px!

  const renderIcon = (sc: number, rot: number, op: number, ghost = false) => (
    <div
      style={{
        position: 'absolute',
        left: CX - ICON / 2,
        top: CY - ICON / 2,
        width: ICON,
        height: ICON,
        transform: `translateX(${shift.toFixed(2)}px) scale(${sc.toFixed(4)})`,
        opacity: op,
      }}
    >
      {/* Split Crimson + Cyan glowing double arcs rotating & shrinking into ring */}
      <svg
        viewBox="0 0 100 100"
        style={{
          position: 'absolute',
          inset: 0,
          width: '100%',
          height: '100%',
          overflow: 'visible',
          transform: `rotate(${rot.toFixed(2)}deg)`,
          opacity: 1 - markIn,
        }}
      >
        {/* Top Crimson Arc */}
        <path
          d={arcPath(50, 50, 38, -145, -18)}
          fill="none"
          stroke={p.accent}
          strokeWidth={ghost ? 12 : 14}
          strokeLinecap="round"
          style={{ filter: 'blur(5px)' }}
          opacity={1 - heal * 0.5}
        />
        {!ghost && (
          <path
            d={arcPath(50, 50, 38, -145, -18)}
            fill="none"
            stroke={heal > 0.5 ? '#ffffff' : DW.dspLight}
            strokeWidth={7.5}
            strokeLinecap="round"
          />
        )}
        {/* Bottom Cyan Arc */}
        <path
          d={arcPath(50, 50, 38, 35, 162)}
          fill="none"
          stroke={p.accentLink}
          strokeWidth={ghost ? 12 : 14}
          strokeLinecap="round"
          style={{ filter: 'blur(5px)' }}
          opacity={1 - heal * 0.5}
        />
        {!ghost && (
          <path
            d={arcPath(50, 50, 38, 35, 162)}
            fill="none"
            stroke={heal > 0.5 ? '#ffffff' : DW.linkLight}
            strokeWidth={7.5}
            strokeLinecap="round"
          />
        )}
      </svg>

      {/* Official DualWave Plan A Vector Mark (NEVER rotated, crisp un-bloomed brand lockup per spec!) */}
      {!ghost && markIn > 0.001 && (
        <DualWaveMarkSvg
          size={ICON}
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            opacity: markIn,
            filter: 'drop-shadow(0 10px 24px rgba(0,0,0,0.55))',
          }}
        />
      )}
    </div>
  );

  // Wordmark letter stagger (B61.5 -> B63.3)
  const chars = [...p.wordmark];
  const wordStart = brakeT + 0.13; // ~0.465 (~f96)
  const stagger = 0.14 / Math.max(1, chars.length);

  // Tagline & Douyin-compliant project badge (settle by t=0.61 / f126 -> 2.33s pure calm hold + silky 10f ending fade-out!)
  const tagOp = seg(t, 0.51, 0.59, E_OUT_QUAD);
  const tagY = mix(18, 0, seg(t, 0.51, 0.60, E_OUT_CUBIC));
  const badgeOp = seg(t, 0.54, 0.61, E_OUT_QUAD);
  const badgeY = mix(16, 0, seg(t, 0.54, 0.62, E_OUT_CUBIC));
  const tailFade = 1 - seg(t, 0.95, 1.0, E_INOUT_QUAD);

  return (
    <AbsoluteFill style={{ background: '#0c0c10', fontFamily: FONT.sans, overflow: 'hidden' }}>
      <AbsoluteFill style={{ background: 'linear-gradient(180deg, #15161f 0%, #0e0e14 60%, #09090d 100%)' }} />
      <StudioDotGrid opacity={0.11} />

      {/* Collapsing Dual-Tone Acoustic Halo */}
      <div
        style={{
          position: 'absolute',
          left: CX + shift - haloR,
          top: CY - haloR,
          width: haloR * 2,
          height: haloR * 2,
          borderRadius: '50%',
          opacity: haloA,
          background: `radial-gradient(circle, ${alpha(p.accent, 0.38)} 0%, ${alpha(p.accentLink, 0.22)} 42%, transparent 72%)`,
        }}
      />

      {/* Single Subtle Shockwave Ring on B60 Brake */}
      {wave > 0 && wave < 1 && (
        <div
          style={{
            position: 'absolute',
            left: CX - mix(78, 320, wave),
            top: CY - mix(78, 320, wave),
            width: mix(156, 640, wave),
            height: mix(156, 640, wave),
            borderRadius: '50%',
            boxSizing: 'border-box',
            border: `${mix(4.5, 1.2, wave).toFixed(2)}px solid rgba(255,216,232,${(0.78 * (1 - wave)).toFixed(3)})`,
            boxShadow: `0 0 ${mix(18, 42, wave).toFixed(1)}px ${alpha(p.accentLink, 0.6 * (1 - wave))}, inset 0 0 18px ${alpha(p.accent, 0.35 * (1 - wave))}`,
          }}
        />
      )}

      {/* Velocity-Driven Scale Motion Ghosts */}
      {trail > 0.02 && renderIcon(scaleAt(Math.max(0, t - 2 * DT)), spinAt(Math.max(0, t - 2 * DT)), 0.16 * trail, true)}
      {trail > 0.02 && renderIcon(scaleAt(Math.max(0, t - DT)), spinAt(Math.max(0, t - DT)), 0.3 * trail, true)}

      {/* Hero Shrinking Double-Arc -> DualWave Plan A Mark */}
      {renderIcon(s, spin, 1)}

      {/* Letter-by-Letter Staggered Wordmark */}
      <div
        style={{
          position: 'absolute',
          left: CX + ROW_LEFT,
          top: CY - ICON / 2,
          height: ICON,
          display: 'flex',
          alignItems: 'center',
        }}
      >
        {chars.map((ch, i) => {
          const lk = seg(t, wordStart + i * stagger, wordStart + i * stagger + 0.09, E_OUT_CUBIC);
          return (
            <span
              key={i}
              style={{
                color: '#f7f8fc',
                fontSize: 94,
                fontWeight: 900,
                lineHeight: 1,
                letterSpacing: '-0.02em',
                whiteSpace: 'pre',
                opacity: lk,
                transform: `translateX(${mix(22, 0, lk).toFixed(2)}px)`,
                filter: lk < 0.995 ? `blur(${mix(5, 0, lk).toFixed(2)}px)` : undefined,
                textShadow: `0 6px 26px rgba(0,0,0,0.6), 0 0 22px ${alpha(p.accentLink, 0.18)}`,
              }}
            >
              {ch}
            </span>
          );
        })}
      </div>

      {/* Douyin-Compliant Tagline, Platform Line & Open-Source Name Badge (safely above bottom 470px reserve!) */}
      <div
        style={{
          position: 'absolute',
          left: SAFE.left,
          right: SAFE.right,
          top: CY + 106,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          gap: 18,
          textAlign: 'center',
        }}
      >
        <div
          style={{
            fontSize: 46,
            fontWeight: 800,
            color: '#f4f4f7',
            letterSpacing: '0.02em',
            opacity: tagOp,
            transform: `translateY(${tagY.toFixed(1)}px)`,
          }}
        >
          {p.tagline}
        </div>

        <div
          style={{
            fontSize: 38,
            fontWeight: 700,
            color: DW.linkLight,
            letterSpacing: '0.03em',
            opacity: tagOp,
            transform: `translateY(${tagY.toFixed(1)}px)`,
          }}
        >
          {p.platforms}
        </div>

        <div
          style={{
            marginTop: 10,
            padding: '16px 34px',
            borderRadius: 999,
            background: alpha(DW.live, 0.14),
            border: `2px solid ${alpha(DW.live, 0.55)}`,
            boxShadow: `0 12px 32px rgba(0,0,0,0.45), 0 0 26px ${alpha(DW.live, 0.16)}`,
            fontSize: 36,
            fontWeight: 800,
            color: DW.liveLight,
            letterSpacing: '0.02em',
            opacity: badgeOp,
            transform: `translateY(${badgeY.toFixed(1)}px)`,
          }}
        >
          {p.projectBadge}
        </div>
      </div>

      <StudioVignette strength={0.56} />
      {/* Silky 10f ending dark curtain synced with BGM fade-out (after 2.33s pure still brand hold!) */}
      {tailFade < 0.999 && (
        <AbsoluteFill style={{ background: '#09090d', opacity: 1 - tailFade, pointerEvents: 'none' }} />
      )}
    </AbsoluteFill>
  );
};
