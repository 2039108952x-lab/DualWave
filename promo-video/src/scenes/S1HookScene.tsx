// S1: Opening Pain-Point + Instant Solution Hook (0 -> B8 = 182f, 6.07s)
// Adapted faithfully from demos/typography/lead-word-zoom-assemble/LeadWordZoomAssemble.tsx:
// - Lead word ("摘耳机？") starts centered cleanly inside safe zone at 1.72x -> gentle push to 1.82x (ZERO left clipping!)
// - Recedes smoothly on single EASE.zoom curve into inline assembled sentence ("打游戏来语音 / 来回摘耳机？") with NO hard text swap
// - On B4 (SLAM #1, k=1.00), Phase B surges immediately on frame fB4 (pre-rolled spring -> ZERO blank frame!) & holds ~2.2s
// - Douyin Compliance: ZERO competitor brand names ("微信"), ZERO banned words, strictly inside 9:16 safe margins.
import React from 'react';
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from 'remotion';
import { DW, DualWaveMarkSvg, EASE, FONT, SAFE, StudioDotGrid, StudioVignette, alpha, mix, ramp } from '../lib/tokens';
import { beatF } from '../timeline';

export const S1_HOOK_DEFAULTS = {
  kicker: '游戏 / 办公真实痛点',
  leadWord: '摘耳机？',
  painLine1: '打游戏来语音',
  painPrefix: '来回',
  solutionTitle: '普通耳机 秒变双模',
  solutionSub: '免费开源 · 电脑 + 手机同时出声',
  solutionTags: '谁发声切谁 · 双设备混音 · 5ms 级低延迟',
  accent: DW.dsp,
  accentLink: DW.link,
};

export type S1HookProps = Partial<typeof S1_HOOK_DEFAULTS> & { duration?: number };

export const S1HookScene: React.FC<S1HookProps> = (rawProps) => {
  const p = { ...S1_HOOK_DEFAULTS, ...rawProps };
  const f = useCurrentFrame();
  const { fps } = useVideoConfig();

  const fB0 = beatF(0); // ~45f (1.50s) — pain sentence fully assembled on B0
  const fB4 = beatF(4); // ~114f (3.80s) — SLAM #1 solution reveal beat

  // Phase A (0..fB4): True LeadWordZoomAssemble grammar
  // 1) f 0..16: "摘耳机？" centered cleanly inside safe zone (width 352*1.82=640px <= 828px -> zero edge clip!), gentle +6% push
  // 2) f 16..36: single EASE.zoom curve smoothly recedes lead word to 1.0x and slides into exact inline slot beside "来回"
  const pushScale = interpolate(f, [0, 16], [1.72, 1.82], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: EASE.push,
  });
  const zoomBack = interpolate(f, [16, 36], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: EASE.zoom,
  });
  const leadScale = mix(pushScale, 1.0, zoomBack);
  // Rest slot center of "摘耳机？" is ~424px; +63px centers optically dead-on SAFE.centerX=487px (X≈[167..807] @ 1.82x!)
  const leadShiftX = mix(63, 0, zoomBack);
  const leadShiftY = mix(-36, 0, zoomBack);
  const leadInOp = ramp(f, 0, 5, EASE.out);
  // Subtle velocity-coupled motion blur strictly during fast zoom-out mid-flight (0px at rest)
  const leadVelBlur = interpolate(f, [0, 5, 16, 24, 34], [4, 0, 0, 3.2, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  // Companion words assemble smoothly around the receding lead word (no text swap!)
  const kickerIn = ramp(f, 22, 12, EASE.out);
  const line1In = ramp(f, 24, 14, EASE.swift);
  const prefixIn = ramp(f, 27, 13, EASE.swift);
  const painSubIn = ramp(f, fB0 - 8, 12, EASE.out);

  // Brief brisk zoom-out right into B4 slam
  const phaseAOut = ramp(f, fB4 - 6, 6, EASE.exit);

  // Phase B (fB4..end): Pre-rolled spring (+3f) guarantees f===fB4 is already bold & visible (ZERO blank frame on SLAM #1!)
  const solSpring =
    f >= fB4
      ? spring({ frame: f - fB4 + 3, fps, config: { damping: 14, stiffness: 185, mass: 0.8 } })
      : 0;
  const solSubIn = ramp(f, fB4 - 1, 10, EASE.snappy);
  const tagsIn = ramp(f, fB4 + 14, 12, EASE.out);

  const isPhaseB = f >= fB4;

  return (
    <AbsoluteFill style={{ background: DW.bg0, fontFamily: FONT.sans, overflow: 'hidden' }}>
      <AbsoluteFill
        style={{
          background: isPhaseB
            ? `radial-gradient(62% 46% at 46% 36%, ${alpha(p.accent, 0.25)} 0%, transparent 66%), radial-gradient(56% 42% at 54% 58%, ${alpha(p.accentLink, 0.18)} 0%, transparent 64%), linear-gradient(180deg, #17171f 0%, #101014 100%)`
            : `radial-gradient(58% 42% at 48% 42%, ${alpha(p.accent, 0.18)} 0%, transparent 65%), linear-gradient(180deg, #16161c 0%, #0f0f13 100%)`,
        }}
      />
      <StudioDotGrid opacity={0.14} />

      {/* Phase A: Opening Pain Point (0..B4) */}
      {!isPhaseB && (
        <div
          style={{
            position: 'absolute',
            left: SAFE.left,
            right: SAFE.right + 18,
            top: SAFE.top,
            bottom: SAFE.bottom,
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'center',
            gap: 24,
            transform: `scale(${(1 + phaseAOut * 0.14).toFixed(4)})`,
            opacity: 1 - phaseAOut * 0.9,
            filter: phaseAOut > 0.02 ? `blur(${(phaseAOut * 6).toFixed(1)}px)` : undefined,
          }}
        >
          {/* Kicker pill */}
          <div
            style={{
              alignSelf: 'flex-start',
              padding: '10px 22px',
              borderRadius: 999,
              background: alpha(p.accent, 0.18),
              border: `2px solid ${alpha(p.accent, 0.55)}`,
              color: DW.dspLight,
              fontSize: 34,
              fontWeight: 700,
              opacity: kickerIn,
              transform: `translateY(${((1 - kickerIn) * 16).toFixed(1)}px)`,
            }}
          >
            {p.kicker}
          </div>

          {/* Assembled Kinetic Headline — "摘耳机？" zooms cleanly from center into inline slot! */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <div
              style={{
                fontSize: 86,
                fontWeight: 900,
                lineHeight: 1.15,
                letterSpacing: '-0.02em',
                color: DW.ink,
                opacity: line1In,
                transform: `translateX(${((1 - line1In) * 44).toFixed(1)}px)`,
              }}
            >
              {p.painLine1}
            </div>

            <div style={{ display: 'flex', alignItems: 'baseline', gap: 8 }}>
              <span
                style={{
                  fontSize: 88,
                  fontWeight: 900,
                  lineHeight: 1.12,
                  letterSpacing: '-0.02em',
                  color: DW.ink,
                  opacity: prefixIn,
                  transform: `translateX(${((1 - prefixIn) * -36).toFixed(1)}px)`,
                }}
              >
                {p.painPrefix}
              </span>
              <span
                style={{
                  display: 'inline-block',
                  fontSize: 88,
                  fontWeight: 900,
                  lineHeight: 1.12,
                  letterSpacing: '-0.025em',
                  color: p.accent,
                  transformOrigin: 'center center',
                  transform: `translate(${leadShiftX.toFixed(1)}px, ${leadShiftY.toFixed(1)}px) scale(${leadScale.toFixed(4)})`,
                  opacity: leadInOp,
                  filter: leadVelBlur > 0.15 ? `blur(${leadVelBlur.toFixed(1)}px)` : undefined,
                  textShadow: `0 12px 36px ${alpha(p.accent, 0.35)}`,
                }}
              >
                {p.leadWord}
              </span>
            </div>
          </div>

          {/* Crisp studio vector icon strip (Douyin-safe neutral terms, ZERO competitor brand names) */}
          <div
            style={{
              marginTop: 12,
              display: 'flex',
              gap: 16,
              opacity: painSubIn,
              transform: `translateY(${((1 - painSubIn) * 20).toFixed(1)}px)`,
            }}
          >
            {[
              { label: 'PC 游戏声音', kind: 'pc' as const, color: DW.dspLight, border: p.accent },
              { label: '手机语音通话', kind: 'phone' as const, color: DW.linkLight, border: p.accentLink },
            ].map((item, i) => (
              <div
                key={i}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 12,
                  padding: '14px 22px',
                  borderRadius: 16,
                  background: DW.bg1,
                  border: `1.5px solid ${alpha(item.border, 0.52)}`,
                  fontSize: 34,
                  fontWeight: 700,
                  color: i === 0 ? DW.ink : DW.linkLight,
                }}
              >
                <svg
                  width={32}
                  height={32}
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke={item.color}
                  strokeWidth={2.2}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  style={{ flexShrink: 0 }}
                >
                  {item.kind === 'pc' ? (
                    <>
                      <rect x={2} y={6} width={20} height={12} rx={6} />
                      <path d="M6 12 H10 M8 10 V14" />
                      <circle cx={15.5} cy={11} r={1} fill={item.color} />
                      <circle cx={17.5} cy={13} r={1} fill={item.color} />
                    </>
                  ) : (
                    <>
                      <rect x={6} y={2.5} width={12} height={19} rx={2.5} />
                      <path d="M10 18.5 H14" />
                    </>
                  )}
                </svg>
                <span>{item.label}</span>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Phase B: SLAM #1 Solution Reveal (B4..B8, immediately punchy on f===fB4!) */}
      {isPhaseB && (
        <div
          style={{
            position: 'absolute',
            left: SAFE.left,
            right: SAFE.right + 18,
            top: SAFE.top,
            bottom: SAFE.bottom,
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'center',
            gap: 28,
          }}
        >
          {/* Brand hero pill */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 22,
              padding: '22px 26px',
              borderRadius: 26,
              background: `linear-gradient(135deg, ${alpha(p.accent, 0.18)} 0%, ${DW.bg1} 58%, ${alpha(p.accentLink, 0.14)} 100%)`,
              border: `2px solid ${alpha(p.accent, 0.55)}`,
              boxShadow: `0 24px 64px rgba(0,0,0,0.52), 0 0 42px ${alpha(p.accent, 0.22)}`,
              transform: `scale(${mix(0.88, 1, solSpring).toFixed(4)}) translateY(${mix(20, 0, solSpring).toFixed(1)}px)`,
              opacity: Math.min(1, 0.72 + solSpring * 0.4),
            }}
          >
            <DualWaveMarkSvg size={102} style={{ flexShrink: 0 }} />
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 64, fontWeight: 900, letterSpacing: '-0.02em', color: '#fff', lineHeight: 1.05 }}>
                DualWave
              </div>
              <div style={{ fontSize: 34, fontWeight: 700, color: DW.linkLight }}>
                虚拟双模耳机音频中枢
              </div>
            </div>
          </div>

          {/* Big readable headline (84px effective height, Q11 >= 56px) */}
          <div
            style={{
              fontSize: 84,
              fontWeight: 900,
              lineHeight: 1.15,
              letterSpacing: '-0.025em',
              color: '#fff',
              transform: `translateY(${((1 - solSubIn) * 20).toFixed(1)}px)`,
              opacity: Math.max(0.7, solSubIn),
            }}
          >
            {p.solutionTitle}
          </div>

          <div
            style={{
              fontSize: 44,
              fontWeight: 700,
              color: DW.liveLight,
              lineHeight: 1.3,
              opacity: Math.max(0.55, solSubIn),
              transform: `translateY(${((1 - solSubIn) * 16).toFixed(1)}px)`,
            }}
          >
            {p.solutionSub}
          </div>

          <div
            style={{
              padding: '16px 22px',
              borderRadius: 16,
              background: DW.bg1,
              border: `1.5px solid ${DW.borderStrong}`,
              fontSize: 34,
              fontWeight: 600,
              color: DW.ink2,
              opacity: tagsIn,
              transform: `translateY(${((1 - tagsIn) * 16).toFixed(1)}px)`,
            }}
          >
            {p.solutionTags}
          </div>
        </div>
      )}

      <StudioVignette strength={0.5} />
    </AbsoluteFill>
  );
};
