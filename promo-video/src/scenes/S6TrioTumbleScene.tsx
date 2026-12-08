// S6: Cross-Platform 3D Card Flock Tumble -> Single Turbulent Shockwave -> Climax Headline (B46 -> B56, 171f / 5.70s)
// Adapted faithfully from demos/transition/card-flock-tumble/CardFlockTumble.tsx for 9:16 Douyin safe zone:
// - 3 DualWave device UI cards (real Windows Desktop 2x + 1:1 Compose-token Android Tablet/Phone) tumble along Catmull-Rom spline, ZERO blur
// - Continuous idle rotation after staircase landing (ry +0.34deg/f, NEVER freezes before suction!)
// - Fast 10f center suction right into B52 -> white-hot CoreFlash + SINGLE turbulent crimson/cyan SmokeRing -> bold headline!
import React, { useId } from 'react';
import { AbsoluteFill, Easing, Img, interpolate, staticFile, useCurrentFrame } from 'remotion';
import { DW, DualWaveMarkSvg, EASE, FONT, SAFE, StudioVignette, alpha, mix, ramp } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';

export const S6_TRIO_DEFAULTS = {
  eyebrow: '全平台双向中枢 · WINDOWS & ANDROID',
  headlineLine1: '一副耳机',
  headlineLine2: '双端通吃',
  subtitle: '耳机插电脑或插手机都行 · 双向互联',
  accent: DW.dsp,
  accentLink: DW.link,
};

export type S6TrioProps = Partial<typeof S6_TRIO_DEFAULTS> & { duration?: number };

type Pose = { x: number; y: number; rx: number; ry: number; rz: number; s: number };
const POSE_KEYS: (keyof Pose)[] = ['x', 'y', 'rx', 'ry', 'rz', 's'];

const catmull = (p0: number, p1: number, p2: number, p3: number, t: number): number => {
  const t2 = t * t;
  const t3 = t2 * t;
  return (
    0.5 *
    (2 * p1 +
      (-p0 + p2) * t +
      (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 +
      (-p0 + 3 * p1 - 3 * p2 + p3) * t3)
  );
};

const splinePose = (keys: [Pose, Pose, Pose], u: number): Pose => {
  const segIdx = u < 0.55 ? 0 : 1;
  const lt = segIdx === 0 ? u / 0.55 : (u - 0.55) / 0.45;
  const out = {} as Pose;
  for (const k of POSE_KEYS) {
    out[k] = catmull(
      keys[Math.max(0, segIdx - 1)][k],
      keys[segIdx][k],
      keys[segIdx + 1][k],
      keys[Math.min(2, segIdx + 2)][k],
      lt,
    );
  }
  return out;
};

const lerpPose = (a: Pose, b: Pose, t: number): Pose => {
  const out = {} as Pose;
  for (const k of POSE_KEYS) out[k] = a[k] + (b[k] - a[k]) * t;
  return out;
};

// 3 DualWave device cards proportioned cleanly for 9:16 safe area (center at SAFE.centerX=487, y=875)
const DEVICE_CARDS: {
  id: string;
  label: string;
  src: string;
  w: number;
  h: number;
  accent: string;
  k: [Pose, Pose, Pose];
  conv: Pose;
}[] = [
  {
    id: 'tablet',
    label: 'ANDROID TABLET',
    src: 'textures/android-tablet.png',
    w: 580,
    h: 362,
    accent: DW.link,
    k: [
      { x: -12, y: -120, rx: 10, ry: 88, rz: 12, s: 0.78 },
      { x: -115, y: -230, rx: 16, ry: 44, rz: -7, s: 0.96 },
      { x: -72, y: -195, rx: 4, ry: 14, rz: -2.5, s: 1.04 },
    ],
    conv: { x: -16, y: -14, rx: 0, ry: 55, rz: 4, s: 0.1 },
  },
  {
    id: 'desktop',
    label: 'WINDOWS 11 PRO',
    src: 'textures/desktop-full.png',
    w: 660,
    h: 383,
    accent: DW.dsp,
    k: [
      { x: 0, y: 0, rx: 8, ry: 89, rz: 12, s: 0.8 },
      { x: 18, y: 12, rx: 12, ry: 38, rz: -6, s: 1.02 },
      { x: 8, y: 20, rx: 3, ry: 10, rz: -1.5, s: 1.12 },
    ],
    conv: { x: 0, y: 0, rx: 0, ry: 60, rz: 4, s: 0.1 },
  },
  {
    id: 'phone',
    label: 'ANDROID PHONE',
    src: 'textures/android-phone.png',
    w: 244,
    h: 513,
    accent: DW.live,
    k: [
      { x: 18, y: 140, rx: 7, ry: 90, rz: 12, s: 0.78 },
      { x: 165, y: 168, rx: 11, ry: 32, rz: -5, s: 1.02 },
      { x: 164, y: 158, rx: 2, ry: -12, rz: 2, s: 1.08 },
    ],
    conv: { x: 14, y: 12, rx: 0, ry: 65, rz: 4, s: 0.1 },
  },
];

export const S6TrioTumbleScene: React.FC<S6TrioProps> = (rawProps) => {
  const p = { ...S6_TRIO_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();
  const uid = useId().replace(/[^a-zA-Z0-9]/g, '');

  // Anchor center collapse & smoke ring strictly to verified bar downbeat B52 (local ~103f)
  const RING_T0 = beatF(52) - SHOTS.s6_trio.from; // ~103f
  const CARD_OUT_0 = RING_T0 - 10; // ~93f (fast 10f suction!)
  const CARD_OUT_1 = RING_T0;
  const FLIGHT_0 = 8;
  const FLIGHT_1 = 62;
  const TEXT_T0 = RING_T0 + 4; // ~107f (gives ~2.1s calm read before S7!)

  const CX = SAFE.centerX; // 487px (visually centered in Douyin unobstructed band)
  const CY = 860;

  // Background dual-row kinetic outline typography wall
  const wallUp = ramp(f, 4, 16, EASE.out);
  const wallOut = ramp(f, CARD_OUT_0, 14, EASE.exit);
  const wallOp = wallUp * (1 - wallOut);
  const drift = f * 2.3;
  const bloomA = mix(0.42, 0.28, ramp(f, CARD_OUT_0, 14, EASE.smooth));

  // Continuous post-landing slow rotation (NEVER stops before suction!)
  const idleAt = (fr: number) => {
    const t = Math.min(fr, CARD_OUT_0) - FLIGHT_1 * 0.85;
    if (t <= 0) return { ry: 0, rx: 0, rz: 0 };
    const r = Math.min(1, t / 14) ** 2;
    return { ry: t * 0.34 * r, rx: t * -0.1 * r, rz: t * 0.05 * r };
  };

  // Core white-hot flash on exact collapse frame (RING_T0)
  const ft = f - RING_T0;
  const flashA = ft >= -1 && ft <= 14 ? (ft < 0 ? 0.4 : Math.exp(-ft / 3.2)) : 0;

  // Single turbulent crimson/cyan smoke ring framing cleanly outside headline + subtitle
  const stRing = f - RING_T0;
  const ringGrow = stRing >= 0 ? Easing.out(Easing.cubic)(Math.min(1, stRing / 52)) : 0;
  const ringR = 68 + 310 * ringGrow + Math.max(0, stRing - 52) * 1.4;
  const ringOp = stRing >= 0 ? interpolate(stRing, [0, 4, 32, 64], [0, 1, 0.92, 0.72], { extrapolateRight: 'clamp' }) : 0;
  const ringW = ringR * interpolate(Math.max(0, stRing), [0, 52], [0.36, 0.25], { extrapolateRight: 'clamp' });
  const ringDisp = 48 + ringGrow * 76;
  const ringRot = Math.max(0, stRing) * 0.35;

  // Giant solid climax headline slam-in + subtle eternal push-grow
  const textT = f - TEXT_T0;
  const slam = ramp(f, TEXT_T0, 14, EASE.snappy);
  const textScale = mix(1.2, 1, slam) + Math.max(0, textT - 14) * 0.0007;
  const textOp = ramp(f, TEXT_T0, 5, EASE.out);
  const glowK = 0.6 + 0.4 * Math.exp(-Math.max(0, textT) / 10);
  const eyebrowIn = ramp(f, TEXT_T0 + 8, 12, EASE.out);
  const subIn = ramp(f, TEXT_T0 + 16, 14, EASE.out);

  return (
    <AbsoluteFill style={{ background: DW.bg2, fontFamily: FONT.sans, overflow: 'hidden' }}>
      {/* Acoustic studio radial aura behind cards / ring */}
      <AbsoluteFill
        style={{
          background: `radial-gradient(ellipse 68% 46% at ${(CX / 10.8).toFixed(1)}% ${(CY / 19.2).toFixed(1)}%, ${alpha(p.accent, bloomA)} 0%, ${alpha(p.accentLink, bloomA * 0.4)} 42%, transparent 74%), linear-gradient(180deg, #171722 0%, #0e0e13 100%)`,
        }}
      />

      {/* Subtle opposing stroke typography wall */}
      {wallOp > 0.01 && (
        <AbsoluteFill style={{ opacity: wallOp, transform: `scale(${mix(1, 0.72, wallOut).toFixed(4)})` }}>
          {[0, 1].map((row) => (
            <div
              key={row}
              style={{
                position: 'absolute',
                top: row === 0 ? 310 : 1060,
                left: 0,
                whiteSpace: 'nowrap',
                fontWeight: 900,
                fontStyle: 'italic',
                fontSize: 220,
                letterSpacing: '-0.02em',
                lineHeight: 1,
                transform: `translateX(${((row === 0 ? -1 : 1) * drift - (row === 0 ? 220 : 1200)).toFixed(1)}px)`,
                color: 'transparent',
                WebkitTextStroke: `2px ${alpha(row === 0 ? DW.dspLight : DW.linkLight, row === 0 ? 0.16 : 0.13)}`,
              }}
            >
              {'DUALWAVE  ·  CROSS-PLATFORM  ·  DUALWAVE  ·  CROSS-PLATFORM  ·  '}
            </div>
          ))}
        </AbsoluteFill>
      )}

      {/* Restrained top safe-zone eyebrow during 3D card flight (eliminates >3s silent text opening per C1!) */}
      {f < CARD_OUT_1 && (
        <div
          style={{
            position: 'absolute',
            left: SAFE.left,
            right: SAFE.right + 18,
            top: SAFE.top,
            display: 'flex',
            justifyContent: 'center',
            opacity: ramp(f, 8, 12, EASE.out) * (1 - ramp(f, CARD_OUT_0, 8, EASE.exit)),
            transform: `translateY(${((1 - ramp(f, 8, 12, EASE.out)) * 16).toFixed(1)}px)`,
            pointerEvents: 'none',
          }}
        >
          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 12,
              padding: '10px 24px',
              borderRadius: 999,
              background: 'rgba(18, 18, 25, 0.86)',
              border: `2px solid ${alpha(p.accentLink, 0.5)}`,
              fontSize: 32,
              fontWeight: 800,
              color: DW.linkLight,
            }}
          >
            <span>Windows 11  ·  Android 手机 / 平板协同</span>
          </div>
        </div>
      )}

      {/* 3 Real Device UI Cards in true 3D perspective (ZERO blur!) */}
      {f < CARD_OUT_1 + 2 && (
        <AbsoluteFill style={{ perspective: 1400, perspectiveOrigin: `${CX}px ${CY}px` }}>
          {DEVICE_CARDS.map((c, i) => {
            let pose: Pose;
            let op = 1;
            const driftPose = idleAt(f);
            if (f < FLIGHT_0) {
              pose = c.k[0];
            } else if (f < CARD_OUT_0) {
              const raw = Math.min(1, (f - FLIGHT_0) / (FLIGHT_1 - FLIGHT_0));
              pose = splinePose(c.k, Easing.out(Easing.cubic)(raw));
              pose = { ...pose, ry: pose.ry + driftPose.ry, rx: pose.rx + driftPose.rx, rz: pose.rz + driftPose.rz };
            } else {
              const r = Math.min(1, (f - CARD_OUT_0) / (CARD_OUT_1 - CARD_OUT_0));
              const e = Easing.in(Easing.quad)(r);
              const from = {
                ...c.k[2],
                ry: c.k[2].ry + driftPose.ry,
                rx: c.k[2].rx + driftPose.rx,
                rz: c.k[2].rz + driftPose.rz,
              };
              pose = lerpPose(from, c.conv, e);
              op = 1 - Easing.in(Easing.cubic)(Math.max(0, (r - 0.55) / 0.45));
            }
            return (
              <div
                key={c.id}
                style={{
                  position: 'absolute',
                  left: CX - c.w / 2,
                  top: CY - c.h / 2,
                  width: c.w,
                  height: c.h,
                  opacity: op,
                  zIndex: 10 + i,
                  borderRadius: c.id === 'phone' ? 30 : 18,
                  overflow: 'hidden',
                  border: `2px solid ${alpha(c.accent, 0.55)}`,
                  boxShadow: `0 0 46px ${alpha(c.accent, 0.22)}, 0 28px 66px rgba(0,0,0,0.72)`,
                  background: DW.bg1,
                  transform: `translate3d(${pose.x.toFixed(2)}px, ${pose.y.toFixed(2)}px, 0) rotateX(${pose.rx.toFixed(2)}deg) rotateY(${pose.ry.toFixed(2)}deg) rotateZ(${pose.rz.toFixed(2)}deg) scale(${pose.s.toFixed(4)})`,
                }}
              >
                <Img src={staticFile(c.src)} style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }} />
                {/* Subtle depth tint on rear cards */}
                {i === 0 && (
                  <div style={{ position: 'absolute', inset: 0, background: 'rgba(10,10,18,0.16)', pointerEvents: 'none' }} />
                )}
              </div>
            );
          })}
        </AbsoluteFill>
      )}

      {/* SINGLE Turbulent Acoustic Shockwave Ring (crimson -> cyan gradient, slow dispersion) */}
      {stRing >= 0 && (
        <AbsoluteFill style={{ mixBlendMode: 'screen', pointerEvents: 'none' }}>
          <svg width={1080} height={1920} viewBox="0 0 1080 1920" style={{ position: 'absolute', inset: 0, overflow: 'visible' }}>
            <defs>
              <filter id={`dw-smokeA-${uid}`} x="-60%" y="-60%" width="220%" height="220%">
                <feTurbulence type="fractalNoise" baseFrequency="0.014 0.017" numOctaves={4} seed={11} result="n" />
                <feDisplacementMap in="SourceGraphic" in2="n" scale={ringDisp} xChannelSelector="R" yChannelSelector="G" />
              </filter>
              <filter id={`dw-smokeB-${uid}`} x="-60%" y="-60%" width="220%" height="220%">
                <feTurbulence type="fractalNoise" baseFrequency="0.022 0.019" numOctaves={4} seed={37} result="n" />
                <feDisplacementMap in="SourceGraphic" in2="n" scale={ringDisp * 0.85} xChannelSelector="R" yChannelSelector="G" />
              </filter>
              <filter id={`dw-smokeC-${uid}`} x="-60%" y="-60%" width="220%" height="220%">
                <feTurbulence type="fractalNoise" baseFrequency="0.019 0.023" numOctaves={3} seed={73} result="n" />
                <feDisplacementMap in="SourceGraphic" in2="n" scale={ringDisp * 1.1} xChannelSelector="R" yChannelSelector="G" />
              </filter>
              <linearGradient id={`dw-ringGrad-${uid}`} x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="rgba(255,92,138,0.92)" />
                <stop offset="52%" stopColor="rgba(230,52,98,0.85)" />
                <stop offset="100%" stopColor="rgba(0,184,230,0.92)" />
              </linearGradient>
            </defs>
            <g transform={`rotate(${ringRot.toFixed(2)} ${CX} ${CY})`} opacity={ringOp}>
              <g style={{ filter: `url(#dw-smokeA-${uid})` }}>
                <circle cx={CX} cy={CY} r={ringR} fill="none" stroke={alpha(p.accent, 0.32)} strokeWidth={ringW * 1.8} style={{ filter: 'blur(20px)' }} />
              </g>
              <g style={{ filter: `url(#dw-smokeA-${uid})` }}>
                <circle cx={CX} cy={CY} r={ringR} fill="none" stroke={`url(#dw-ringGrad-${uid})`} strokeWidth={ringW} style={{ filter: 'blur(9px)' }} opacity={0.9} />
              </g>
              <g style={{ filter: `url(#dw-smokeB-${uid})` }}>
                <circle cx={CX} cy={CY} r={ringR * 0.99} fill="none" stroke="rgba(180,242,255,0.58)" strokeWidth={ringW * 0.38} style={{ filter: 'blur(6px)' }} />
              </g>
              <g style={{ filter: `url(#dw-smokeC-${uid})` }}>
                <circle cx={CX} cy={CY} r={ringR * 1.005} fill="none" stroke="rgba(16,8,28,0.42)" strokeWidth={ringW * 0.4} style={{ filter: 'blur(7px)' }} />
              </g>
            </g>
          </svg>
        </AbsoluteFill>
      )}

      {/* White-Hot Suction Core Flash (6f decay) */}
      {flashA > 0.005 && (
        <AbsoluteFill style={{ pointerEvents: 'none', mixBlendMode: 'screen' }}>
          <div
            style={{
              position: 'absolute',
              left: CX - 380,
              top: CY - 380,
              width: 760,
              height: 760,
              borderRadius: '50%',
              background: `radial-gradient(circle, rgba(255,252,255,${flashA.toFixed(3)}) 0%, ${alpha(DW.dspLight, 0.78 * flashA)} 14%, ${alpha(DW.linkLight, 0.38 * flashA)} 34%, transparent 70%)`,
            }}
          />
        </AbsoluteFill>
      )}

      {/* Climax Poster Headline inside Douyin Safe Zone (after collapse B52) */}
      {textT >= 0 && (
        <div
          style={{
            position: 'absolute',
            left: SAFE.left,
            right: SAFE.right,
            top: SAFE.top,
            bottom: SAFE.bottom,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 26,
            textAlign: 'center',
          }}
        >
          {/* Eyebrow */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 14,
              padding: '10px 24px',
              borderRadius: 999,
              background: 'rgba(18,18,24,0.85)',
              border: `2px solid ${alpha(p.accentLink, 0.55)}`,
              opacity: eyebrowIn,
              transform: `translateY(${((1 - eyebrowIn) * 18).toFixed(1)}px)`,
            }}
          >
            <DualWaveMarkSvg size={38} />
            <span style={{ fontSize: 30, fontWeight: 800, color: DW.linkLight, letterSpacing: '0.04em' }}>
              {p.eyebrow}
            </span>
          </div>

          {/* Solid Gradient Climax Big Type (sole glow hero per Q4!) */}
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 8,
              opacity: textOp,
              transform: `scale(${textScale.toFixed(4)})`,
              filter: `drop-shadow(0 0 ${(18 * glowK).toFixed(1)}px ${alpha(p.accent, 0.55 * glowK)}) drop-shadow(0 0 ${(52 * glowK).toFixed(1)}px ${alpha(p.accentLink, 0.42 * glowK)})`,
            }}
          >
            <div
              style={{
                fontSize: 132,
                fontWeight: 900,
                lineHeight: 1.08,
                letterSpacing: '0.02em',
                backgroundImage: 'linear-gradient(180deg, #ffffff 0%, #f5f5fa 58%, #ffc2d4 100%)',
                WebkitBackgroundClip: 'text',
                backgroundClip: 'text',
                color: 'transparent',
              }}
            >
              {p.headlineLine1}
            </div>
            <div
              style={{
                fontSize: 132,
                fontWeight: 900,
                lineHeight: 1.08,
                letterSpacing: '0.02em',
                backgroundImage: `linear-gradient(180deg, #ffffff 0%, #d8f8ff 52%, ${DW.linkLight} 100%)`,
                WebkitBackgroundClip: 'text',
                backgroundClip: 'text',
                color: 'transparent',
              }}
            >
              {p.headlineLine2}
            </div>
          </div>

          {/* Subtitle with subtle dark acoustic pill backing so ring glow never reduces contrast */}
          <div
            style={{
              padding: '10px 26px',
              borderRadius: 999,
              background: 'rgba(12, 12, 18, 0.72)',
              border: '1px solid rgba(255,255,255,0.14)',
              fontSize: 38,
              fontWeight: 700,
              color: DW.ink,
              textShadow: '0 4px 18px rgba(0,0,0,0.85)',
              opacity: subIn,
              transform: `translateY(${((1 - subIn) * 18).toFixed(1)}px)`,
            }}
          >
            {p.subtitle}
          </div>
        </div>
      )}

      <StudioVignette strength={0.54} />
    </AbsoluteFill>
  );
};
