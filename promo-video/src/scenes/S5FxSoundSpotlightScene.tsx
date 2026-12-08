// S5: 1:1 FxSound Pro 10-Band EQ Spotlight Hero Card (B34 -> B46, 206f / 6.87s)
// Adapted faithfully from demos/opening/spotlight-hero-card/SpotlightHeroCard.tsx for 9:16 Douyin safe zone:
// - Dark acoustic theater -> stage light flicks on (f1..6) -> spotlight sweeps 3 stops across real desktop-full.png
// - Locks onto 10-band EQ card on B36 -> 20f oblique 3D layout-zoom push (Q2 crisp 4x texture!) -> camera locks completely still (R1)
// - EQ card lifts with shadow + SINGLE rounded-rect outline beam (Q4, hero only, 2 laps) + floating callout card -> reseats cleanly on B44!
import React from 'react';
import { AbsoluteFill, Easing, Img, interpolate, staticFile, useCurrentFrame } from 'remotion';
import { DW, EASE, FONT, SAFE, StudioVignette, alpha, mulberry32, ramp } from '../lib/tokens';
import { SHOTS, beatF } from '../timeline';
import layout from '../lib/desktop-layout.json';

export const S5_FXSOUND_DEFAULTS = {
  kicker: '内置免费音效 · 1:1 FXSOUND 级',
  headline: '10 段参量 EQ\n游戏听声辨位',
  noteTitle: '专业级 DSP 实时调音',
  noteHighlight: '清晰度 · 环绕声场 · 低音增强',
  accent: DW.dsp,
  accentLink: DW.link,
};

export type S5FxSoundProps = Partial<typeof S5_FXSOUND_DEFAULTS> & { duration?: number };

const PAGE_W = layout.viewport.w; // 1120
const PAGE_H = layout.viewport.h; // 650
const CARD = layout.eqCard; // { x: 302, y: 271, w: 804, h: 365 }
const MCX = CARD.x + CARD.w / 2; // 704
const MCY = CARD.y + CARD.h / 2; // 453.5
const RADIUS = 14;

const PUSH_EASE = Easing.bezier(0.35, 0, 0.2, 1);
const POP_EASE = Easing.bezier(0.2, 1.25, 0.3, 1);
const RESEAT_EASE = Easing.bezier(0.4, 0, 0.3, 1.05);
const CLAMP = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const;

// Deterministic dust motes inside the volumetric light beam
const DUST_PARTICLES = (() => {
  const rng = mulberry32(5077);
  return Array.from({ length: 26 }, () => ({
    x: rng() * 1080,
    y: rng() * 1500,
    r: 1.5 + rng() * 3.2,
    vx: (rng() - 0.5) * 0.55,
    vy: -0.35 - rng() * 0.55,
    op: 0.25 + rng() * 0.5,
  }));
})();

export const S5FxSoundSpotlightScene: React.FC<S5FxSoundProps> = (rawProps) => {
  const p = { ...S5_FXSOUND_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();

  // Exact beat-derived local cues
  const LOCK = beatF(36) - SHOTS.s5_fxsound.from; // ~34f
  const PUSH0 = LOCK + 3; // ~37f
  const PUSH1 = PUSH0 + 20; // ~57f
  const RISE0 = PUSH1 - 2; // ~55f
  const RISE1 = RISE0 + 11; // ~66f
  const BEAM1_0 = beatF(39) - SHOTS.s5_fxsound.from; // ~86f
  const BEAM1_1 = BEAM1_0 + 18; // ~104f
  const BEAM2_0 = BEAM1_1 + 8; // ~112f
  const BEAM2_1 = BEAM2_0 + 22; // ~134f
  const LAND = beatF(44) - SHOTS.s5_fxsound.from; // ~171f
  const RESEAT0 = LAND - 18; // ~153f

  // Camera framing center inside Douyin safe zone (x=456, y=942 -> keeps elevated 3D EQ card + 3D NoteCam strictly inside safe area!)
  const VIEW_CX = 456;
  const VIEW_CY = 942;

  // Wide full-window view -> oblique 3D close-up onto 10-band EQ card (locked still after PUSH1!)
  const pushT = interpolate(f, [PUSH0, PUSH1], [0, 1], { ...CLAMP, easing: PUSH_EASE });
  const cx = 560 + (MCX - 18 - 560) * pushT;
  const cy = 325 + (MCY - 325) * pushT;
  const zoom = 0.72 + (0.95 - 0.72) * pushT;
  const rotX = 7 * pushT;
  const rotY = 13 * pushT;
  const rotZ = -1.0 * pushT;
  const persp = 1400;

  // Stage lamp push-on switch flicker (f1..6)
  const lamp = interpolate(f, [1, 3, 4, 6], [0, 1, 0.58, 1], CLAMP);

  // Spotlight search stops (screen %) -> locks onto EQ card center
  const ST = [4, 10, 13, 19, 22, 28, LOCK, PUSH1];
  const spotX = interpolate(f, ST, [28, 28, 64, 64, 38, 38, 52, 44], { ...CLAMP, easing: EASE.smooth });
  const spotY = interpolate(f, ST, [44, 44, 46, 46, 54, 54, 53, 50], { ...CLAMP, easing: EASE.smooth });
  const poolBase = interpolate(f, [22, LOCK, PUSH1], [470, 320, 440], { ...CLAMP, easing: EASE.swift });
  const lockPulse = interpolate(f, [LOCK, LOCK + 4, LOCK + 10], [0, 0.06, 0], CLAMP);
  const breathe = 1 + 0.015 * Math.sin((f - LAND) / 14) * ramp(f, LAND, 20, EASE.out);
  const poolRx = poolBase * (1 + lockPulse) * breathe;
  const poolRy = poolBase * interpolate(f, [PUSH0, PUSH1], [0.76, 0.88], CLAMP) * (1 + lockPulse) * breathe;
  const dark = interpolate(f, [0, LOCK, PUSH1], [0.58, 0.72, 0.92], CLAMP);

  const cardLight = ramp(f, LOCK + 4, PUSH1 - LOCK - 4, EASE.smooth);
  const holdBreath = 1 + 0.012 * Math.sin((f - LAND) / 14) * ramp(f, LAND, 20, EASE.out);

  // Card lift -> gentle hover bob -> reseat with micro-press & landing glow
  const rise = interpolate(f, [RISE0, RISE1], [0, 1], { ...CLAMP, easing: POP_EASE });
  const reseat = interpolate(f, [RESEAT0, LAND], [0, 1], { ...CLAMP, easing: RESEAT_EASE });
  const lift = rise * (1 - reseat);
  const bob = Math.sin(((f - RISE1) / 40) * Math.PI * 2) * 3.5 * lift;
  const z = 84 * lift + bob;
  const landed = f >= LAND;
  const press = interpolate(f, [LAND - 4, LAND - 1, LAND], [1, 0.996, 1], CLAMP);
  const shadow = `${(-10 * lift).toFixed(1)}px ${(12 * lift).toFixed(1)}px ${(14 + 12 * lift).toFixed(1)}px rgba(0,0,0,${(0.42 * lift).toFixed(3)}), ${(-30 * lift).toFixed(1)}px ${(44 * lift).toFixed(1)}px ${(76 * lift).toFixed(1)}px rgba(0,0,0,${(0.55 * lift).toFixed(3)})`;

  const slotVis = Math.min(1, rise * 2) * (1 - reseat);
  const landPulse = interpolate(f, [LAND - 4, LAND, LAND + 16], [0, 1, 0], CLAMP);
  const slotEdge = Math.min(1, 0.48 * (1 - reseat)) + landPulse * 0.55;

  // Outline light beam: STRICTLY 2 laps on hero EQ card only (Q4)
  const beam1Prog = interpolate(f, [BEAM1_0, BEAM1_1], [0, 1], { ...CLAMP, easing: EASE.linear });
  const beam1On = f >= BEAM1_0 - 1 && f <= BEAM1_1 + 1;
  const beam2Prog = interpolate(f, [BEAM2_0, BEAM2_1], [0, 1], { ...CLAMP, easing: EASE.swift });
  const beam2On = f >= BEAM2_0 - 1 && f <= BEAM2_1 + 1;
  const beamTrail = interpolate(f, [BEAM2_1, BEAM2_1 + 16], [0.42, 0], CLAMP);
  const bw = CARD.w + 6;
  const bh = CARD.h + 6;

  // Header & same-camera 3D NoteCam floating annotation (rises with card, reseats synchronously!)
  const headIn = ramp(f, 2, 14, EASE.snappy);
  const noteIn = ramp(f, RISE1 + 4, 14, EASE.snappy);
  const noteSettle = interpolate(f, [RESEAT0 - 4, LAND], [0, 1], { ...CLAMP, easing: RESEAT_EASE });
  const noteZ = 4 + (58 + Math.sin(((f - (RISE1 + 4)) / 44) * Math.PI * 2) * 2.5) * (1 - noteSettle);
  const hl = ramp(f, RISE1 + 16, 14, EASE.swift);

  // Volumetric spotlight cone geometry
  const px = (spotX / 100) * 1080;
  const py = (spotY / 100) * 1920;
  const sx = px + 260;
  const sy = -360;
  const coneW = poolRx * 0.62;
  const cone = `${sx - 24}px ${sy}px, ${sx + 24}px ${sy}px, ${px + coneW}px ${py}px, ${px - coneW}px ${py}px`;
  const LAMP_RGB = '255,232,216';

  return (
    <AbsoluteFill style={{ background: '#0b0b0e', fontFamily: FONT.sans, overflow: 'hidden' }}>
      {/* Layout-level CSS zoom 3D Camera (Q2 crisp rasterization!) */}
      <AbsoluteFill style={{ overflow: 'hidden' }}>
        <div
          style={{
            position: 'absolute',
            inset: 0,
            perspective: `${(persp * zoom).toFixed(1)}px`,
            perspectiveOrigin: `${VIEW_CX}px ${VIEW_CY}px`,
          }}
        >
          <div
            style={{
              position: 'absolute',
              width: PAGE_W,
              height: PAGE_H,
              zoom,
              transformOrigin: `${cx}px ${cy}px`,
              transformStyle: 'preserve-3d',
              transform: `translate(${(VIEW_CX / zoom - cx).toFixed(2)}px, ${(VIEW_CY / zoom - cy).toFixed(2)}px) rotateY(${rotY.toFixed(3)}deg) rotateX(${rotX.toFixed(3)}deg) rotateZ(${rotZ.toFixed(3)}deg)`,
            }}
          >
            {/* Full real DualWave Desktop UI base layer (2x DPI) */}
            <div
              style={{
                position: 'absolute',
                inset: 0,
                borderRadius: 16,
                overflow: 'hidden',
                boxShadow: '0 32px 84px rgba(0,0,0,0.85), 0 0 0 1px rgba(255,255,255,0.08)',
              }}
            >
              <Img
                src={staticFile('textures/desktop-full.png')}
                style={{ width: PAGE_W, height: PAGE_H, display: 'block' }}
              />
            </div>

            {/* Page-space dark mask: dims surrounding desktop, leaves soft spotlight cutout around EQ card */}
            {cardLight > 0.001 && (
              <svg
                width={PAGE_W}
                height={PAGE_H}
                style={{
                  position: 'absolute',
                  left: 0,
                  top: 0,
                  transform: 'translateZ(1px)',
                  opacity: cardLight,
                  pointerEvents: 'none',
                }}
              >
                <defs>
                  <filter id="dw-shc-tight" x="-50%" y="-50%" width="200%" height="200%">
                    <feGaussianBlur stdDeviation="18" />
                  </filter>
                  <filter id="dw-shc-wide" x="-100%" y="-100%" width="300%" height="300%">
                    <feGaussianBlur stdDeviation="48" />
                  </filter>
                  <mask id="dw-shc-hole" maskUnits="userSpaceOnUse" x={0} y={0} width={PAGE_W} height={PAGE_H}>
                    <rect x={0} y={0} width={PAGE_W} height={PAGE_H} fill="white" />
                    <rect
                      x={CARD.x - 42}
                      y={CARD.y - 36}
                      width={CARD.w + 84}
                      height={CARD.h + 72}
                      rx={44}
                      fill="#262626"
                      filter="url(#dw-shc-wide)"
                    />
                    <rect
                      x={CARD.x - 10}
                      y={CARD.y - 10}
                      width={CARD.w + 20}
                      height={CARD.h + 20}
                      rx={RADIUS + 10}
                      fill="black"
                      filter="url(#dw-shc-tight)"
                    />
                  </mask>
                </defs>
                <rect
                  x={0}
                  y={0}
                  width={PAGE_W}
                  height={PAGE_H}
                  fill="rgb(10,10,14)"
                  fillOpacity={Math.min(0.98, 0.96 * holdBreath)}
                  mask="url(#dw-shc-hole)"
                />
              </svg>
            )}

            {/* Page-space left column blackout veil: eliminates clipped adjacent FX numbers (3.9/0.0/1.6/4.7) once spotlight locks! */}
            {cardLight > 0.01 && (
              <div
                style={{
                  position: 'absolute',
                  left: -30,
                  top: -20,
                  width: CARD.x + 18,
                  height: PAGE_H + 40,
                  background: 'linear-gradient(90deg, #0b0b0e 78%, rgba(11,11,14,0.92) 94%, rgba(11,11,14,0) 100%)',
                  transform: 'translateZ(1.2px)',
                  opacity: cardLight,
                  pointerEvents: 'none',
                }}
              />
            )}

            <div style={{ transformStyle: 'preserve-3d' }}>
              {/* Recessed socket patch & landing pulse */}
              {(slotVis > 0.02 || landPulse > 0.02) && (
                <div
                  style={{
                    position: 'absolute',
                    left: CARD.x - 2,
                    top: CARD.y - 2,
                    width: CARD.w + 4,
                    height: CARD.h + 4,
                    transform: 'translateZ(1.5px)',
                    background: slotVis > 0.02 ? '#121218' : 'transparent',
                    borderRadius: RADIUS,
                    boxShadow: `inset 0 0 24px ${alpha(p.accent, 0.25 * slotEdge)}`,
                    opacity: Math.max(slotVis, landPulse),
                  }}
                >
                  <div
                    style={{
                      position: 'absolute',
                      inset: 0,
                      borderRadius: RADIUS,
                      border: `1.5px solid ${p.accent}`,
                      opacity: slotEdge,
                      boxShadow: landPulse > 0.02 ? `0 0 ${(26 * landPulse).toFixed(1)}px ${alpha(p.accent, 0.85)}` : undefined,
                    }}
                  />
                </div>
              )}

              {/* Elevated Hero 10-Band EQ Card (real 4x cutout desktop-eq-card.png!) */}
              <div
                style={{
                  position: 'absolute',
                  left: CARD.x,
                  top: CARD.y,
                  width: CARD.w,
                  height: CARD.h,
                  transform: `translateZ(${(z + 2).toFixed(2)}px) scale(${press})`,
                  transformOrigin: 'center center',
                  transformStyle: 'preserve-3d',
                }}
              >
                <div
                  style={{
                    position: 'absolute',
                    inset: 0,
                    borderRadius: RADIUS,
                    overflow: 'hidden',
                    boxShadow: landed ? 'none' : shadow,
                  }}
                >
                  <Img
                    src={staticFile('textures/desktop-eq-card.png')}
                    style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', display: 'block' }}
                  />
                  {/* Directional studio key-light gradient while elevated */}
                  <div
                    style={{
                      position: 'absolute',
                      inset: 0,
                      background: `linear-gradient(200deg, rgba(${LAMP_RGB},0.18), rgba(${LAMP_RGB},0) 45%, rgba(0,0,0,0.14) 100%)`,
                      opacity: lift,
                      pointerEvents: 'none',
                    }}
                  />
                </div>

                {/* Crisp hairline rim light on elevated hero card */}
                <div
                  style={{
                    position: 'absolute',
                    inset: 0,
                    borderRadius: RADIUS,
                    boxShadow: `inset 0 0 0 1px rgba(255,255,255,${(0.32 * lift).toFixed(3)}), 0 0 0 1.5px ${alpha(DW.dspLight, 0.65 * cardLight)}, 0 0 42px ${alpha(p.accent, 0.24 * cardLight)}`,
                    pointerEvents: 'none',
                  }}
                />

                {/* SINGLE Rounded-Rect Outline Light Beam (2 laps: Crimson fast -> Cyan slow) */}
                {(beam1On || beam2On) && lift > 0.35 && (
                  <svg
                    width={bw}
                    height={bh}
                    viewBox={`0 0 ${bw} ${bh}`}
                    style={{
                      position: 'absolute',
                      left: -3,
                      top: -3,
                      overflow: 'visible',
                      pointerEvents: 'none',
                      opacity: beam1On ? 1 : 0.72,
                      filter: `drop-shadow(0 0 7px ${alpha(beam1On ? p.accent : p.accentLink, 0.92)}) drop-shadow(0 0 18px ${alpha(beam1On ? DW.dspLight : DW.linkLight, 0.55)})`,
                    }}
                  >
                    <rect
                      x={2}
                      y={2}
                      width={bw - 4}
                      height={bh - 4}
                      rx={RADIUS}
                      fill="none"
                      stroke={beam1On ? p.accent : p.accentLink}
                      strokeWidth={beam1On ? 5 : 3.6}
                      strokeLinecap="round"
                      pathLength={1}
                      strokeDasharray="0.18 1"
                      strokeDashoffset={-(beam1On ? beam1Prog : beam2Prog)}
                    />
                    <rect
                      x={2}
                      y={2}
                      width={bw - 4}
                      height={bh - 4}
                      rx={RADIUS}
                      fill="none"
                      stroke="rgba(255,250,252,0.96)"
                      strokeWidth={beam1On ? 2.4 : 1.7}
                      strokeLinecap="round"
                      pathLength={1}
                      strokeDasharray="0.18 1"
                      strokeDashoffset={-(beam1On ? beam1Prog : beam2Prog)}
                    />
                  </svg>
                )}
                {beamTrail > 0.01 && (
                  <div
                    style={{
                      position: 'absolute',
                      inset: -3,
                      borderRadius: RADIUS + 3,
                      border: `1.5px solid ${p.accentLink}`,
                      opacity: beamTrail,
                      pointerEvents: 'none',
                    }}
                  />
                )}
              </div>
            </div>
          </div>
        </div>
      </AbsoluteFill>

      {/* Clean left-edge dark feather mask so cropped adjacent desktop column never leaks at x=0..64 */}
      <div
        style={{
          position: 'absolute',
          left: 0,
          top: 520,
          width: 72,
          height: 760,
          background: 'linear-gradient(90deg, #0b0b0e 22%, rgba(11,11,14,0) 100%)',
          pointerEvents: 'none',
          opacity: cardLight,
        }}
      />

      {/* Screen-Space Theater Spotlight Pool (fades out cleanly as card-shaped page light takes over) */}
      <AbsoluteFill
        style={{
          background: `radial-gradient(${(poolRx * 1.35).toFixed(1)}px ${(poolRy * 1.35).toFixed(1)}px at ${spotX}% ${spotY}%, rgba(10,10,14,0) 0%, rgba(10,10,14,0) 26%, rgba(10,10,14,${(dark * 0.28).toFixed(3)}) 46%, rgba(10,10,14,${(dark * 0.68).toFixed(3)}) 66%, rgba(10,10,14,${dark.toFixed(3)}) 100%)`,
          mixBlendMode: 'multiply',
          pointerEvents: 'none',
          opacity: lamp * (1 - cardLight),
        }}
      />
      <AbsoluteFill
        style={{
          background: 'rgba(8,8,12,1)',
          mixBlendMode: 'multiply',
          opacity: 0.85 * (1 - lamp),
          pointerEvents: 'none',
        }}
      />

      {/* Volumetric Spotlight Cone + Subtle Deterministic Dust Motes */}
      <AbsoluteFill
        style={{
          mixBlendMode: 'screen',
          pointerEvents: 'none',
          opacity: lamp * (1 - 0.45 * ramp(f, PUSH0, 20, EASE.smooth)),
        }}
      >
        <div style={{ position: 'absolute', inset: 0, filter: 'blur(26px)' }}>
          <div
            style={{
              position: 'absolute',
              inset: 0,
              clipPath: `polygon(${cone})`,
              background: `linear-gradient(${((Math.atan2(py - sy, px - sx) * 180) / Math.PI - 90).toFixed(1)}deg, rgba(${LAMP_RGB},0.26) 0%, rgba(${LAMP_RGB},0.12) 60%, rgba(${LAMP_RGB},0.03) 100%)`,
            }}
          />
        </div>
        <svg
          width={1080}
          height={1920}
          style={{ position: 'absolute', inset: 0, clipPath: `polygon(${cone})`, opacity: 0.55 }}
        >
          {DUST_PARTICLES.map((d, idx) => (
            <circle
              key={idx}
              cx={(d.x + d.vx * f + 1080) % 1080}
              cy={(d.y + d.vy * f + 1500) % 1500}
              r={d.r}
              fill="#ffece0"
              opacity={d.op}
            />
          ))}
        </svg>
      </AbsoluteFill>

      {/* Self-Illuminated Safe-Zone Header (top 250..490, clear above spotlight stage) */}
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
          transform: `translateY(${((1 - headIn) * 24).toFixed(1)}px)`,
        }}
      >
        <div
          style={{
            alignSelf: 'flex-start',
            padding: '10px 22px',
            borderRadius: 999,
            background: alpha(p.accent, 0.2),
            border: `2px solid ${alpha(p.accent, 0.6)}`,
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
            lineHeight: 1.13,
            letterSpacing: '-0.025em',
            color: '#ffffff',
            whiteSpace: 'pre-line',
            textShadow: '0 8px 28px rgba(0,0,0,0.8)',
          }}
        >
          {p.headline}
        </div>
      </div>

      {/* True Same-Camera 3D NoteCam Layer (C3 + S3 exact fidelity: shares identical 3D perspective & reseats with EQ card!) */}
      {f >= RISE1 + 4 && (
        <AbsoluteFill style={{ overflow: 'hidden', pointerEvents: 'none' }}>
          <div
            style={{
              position: 'absolute',
              inset: 0,
              perspective: `${(persp * zoom).toFixed(1)}px`,
              perspectiveOrigin: `${VIEW_CX}px ${VIEW_CY}px`,
            }}
          >
            <div
              style={{
                position: 'absolute',
                width: PAGE_W,
                height: PAGE_H,
                zoom,
                transformOrigin: `${cx}px ${cy}px`,
                transformStyle: 'preserve-3d',
                transform: `translate(${(VIEW_CX / zoom - cx).toFixed(2)}px, ${(VIEW_CY / zoom - cy).toFixed(2)}px) rotateY(${rotY.toFixed(3)}deg) rotateX(${rotX.toFixed(3)}deg) rotateZ(${rotZ.toFixed(3)}deg)`,
              }}
            >
              {/* Soft floor shadow cast by elevated 3D note onto dark plane (shrinks on reseat) */}
              <div
                style={{
                  position: 'absolute',
                  left: CARD.x + 28,
                  top: CARD.y + CARD.h + 44,
                  width: CARD.w - 56,
                  height: 120,
                  borderRadius: 24,
                  background: 'rgba(0,0,0,0.68)',
                  filter: 'blur(22px)',
                  transform: 'translateZ(2px)',
                  opacity: 0.72 * noteIn * (1 - noteSettle),
                }}
              />
              {/* 3D Floating Page-Space Callout Card (descends synchronously from translateZ(62px) to 4px on reseat!) */}
              <div
                style={{
                  position: 'absolute',
                  left: CARD.x + 8,
                  top: CARD.y + CARD.h + 26,
                  width: CARD.w - 16,
                  padding: '22px 26px',
                  borderRadius: 20,
                  background: 'rgba(20, 20, 28, 0.94)',
                  border: `2px solid ${alpha(p.accent, 0.58)}`,
                  boxShadow: `0 18px 46px rgba(0,0,0,0.72), inset 0 1px 0 rgba(255,255,255,0.12)`,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 12,
                  boxSizing: 'border-box',
                  opacity: noteIn,
                  transform: `translateZ(${noteZ.toFixed(2)}px) translateY(${((1 - noteIn) * 24).toFixed(1)}px)`,
                }}
              >
                <div style={{ fontSize: 38, fontWeight: 900, color: '#ffffff', letterSpacing: '-0.015em' }}>
                  {p.noteTitle}
                </div>
                <div style={{ position: 'relative', display: 'inline-block', alignSelf: 'flex-start' }}>
                  <div
                    style={{
                      position: 'absolute',
                      left: -8,
                      top: '6%',
                      bottom: '4%',
                      width: `calc(${hl.toFixed(4)} * (100% + 16px))`,
                      background: `linear-gradient(90deg, ${p.accent} 0%, ${DW.dspLight} 100%)`,
                      borderRadius: 8,
                    }}
                  />
                  <div
                    style={{
                      position: 'relative',
                      fontSize: 36,
                      fontWeight: 800,
                      color: '#ffffff',
                      padding: '2px 4px',
                    }}
                  >
                    {p.noteHighlight}
                  </div>
                </div>
              </div>
            </div>
          </div>
        </AbsoluteFill>
      )}

      <StudioVignette strength={0.54} />
    </AbsoluteFill>
  );
};
