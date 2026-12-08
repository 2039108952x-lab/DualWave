import React from 'react';
import { AbsoluteFill, Easing, interpolate } from 'remotion';

// DualWave Acoustic Studio dark design tokens (extracted directly from apps/desktop/ui/src/styles.css & DualWaveTheme.kt)
export const DW = {
  bg0: '#121215',
  bg1: '#18181c',
  bg2: '#0e0e11',
  elevated: '#23232a',
  border: '#2a2a33',
  borderStrong: '#3b3b47',
  ink: '#f4f4f7',
  ink2: '#a6abb8',
  ink3: '#747987',
  dsp: '#e63462',
  dspLight: '#ff5c8a',
  link: '#00b8e6',
  linkLight: '#56ddff',
  live: '#22c55e',
  liveLight: '#4ade80',
  warn: '#f59e0b',
} as const;

export const FONT = {
  sans: '"Microsoft YaHei UI", "Segoe UI Variable", "Segoe UI", "PingFang SC", "Noto Sans SC", system-ui, sans-serif',
  mono: '"Cascadia Code", "JetBrains Mono", Consolas, monospace',
} as const;

// Douyin 9:16 (1080x1920) strict UI Safe Zone:
// Top 12.5% (240px), Right 15.7% (170px), Bottom 24.5% (470px)
export const SAFE = {
  left: 64,
  right: 170,
  top: 250,
  bottom: 470,
  width: 1080 - 64 - 170, // 846px guaranteed unobstructed width
  centerX: 64 + (1080 - 64 - 170) / 2, // 487px (visually shifted slightly left of 540 to avoid right Douyin rail)
} as const;

export const EASE = {
  linear: (t: number) => t,
  out: Easing.out(Easing.cubic),
  in: Easing.in(Easing.cubic),
  snappy: Easing.bezier(0.16, 1, 0.3, 1),
  swift: Easing.bezier(0.22, 0.8, 0.36, 1),
  smooth: Easing.bezier(0.4, 0, 0.2, 1),
  exit: Easing.in(Easing.quad),
  overshoot: Easing.bezier(0.2, 1.25, 0.3, 1),
  zoom: Easing.bezier(0.5, 0, 0.05, 1),
  push: Easing.bezier(0.25, 1, 0.5, 1),
} as const;

export const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
export const ramp = (f: number, start: number, dur: number, ease: (x: number) => number = EASE.out) =>
  interpolate(f, [start, start + Math.max(1, dur)], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: ease,
  });

export const seg = (t: number, a: number, b: number, ease: (x: number) => number = EASE.linear) =>
  ease(clamp01((t - a) / Math.max(1e-6, b - a)));

export function alpha(hex: string, a: number): string {
  const clean = hex.replace('#', '');
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  return `rgba(${r},${g},${b},${clamp01(a).toFixed(3)})`;
}

export function mixColor(a: string, b: string, t: number): string {
  const parse = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const A = parse(a);
  const B = parse(b);
  const k = clamp01(t);
  return `rgb(${A.map((v, i) => Math.round(v + (B[i] - v) * k)).join(',')})`;
}

// Deterministic seeded PRNG (no Math.random allowed per deterministic render contract)
export const mulberry32 = (seed: number) => () => {
  let t = (seed += 0x6d2b79f5);
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

export const noiseAt = (x: number, seedOffset = 13): number => {
  const i = Math.floor(x);
  const fr = x - i;
  const a = mulberry32(i * 7919 + seedOffset)();
  const b = mulberry32((i + 1) * 7919 + seedOffset)();
  const s = fr * fr * (3 - 2 * fr);
  return a + (b - a) * s;
};

export const StudioVignette: React.FC<{ strength?: number }> = ({ strength = 0.52 }) => (
  <AbsoluteFill
    style={{
      pointerEvents: 'none',
      background: `radial-gradient(ellipse 72% 68% at 48% 46%, rgba(0,0,0,0) 46%, rgba(6,6,10,${strength}) 100%)`,
    }}
  />
);

export const StudioDotGrid: React.FC<{ opacity?: number }> = ({ opacity = 0.14 }) => (
  <AbsoluteFill
    style={{
      pointerEvents: 'none',
      opacity,
      backgroundImage: 'radial-gradient(rgba(255,255,255,0.65) 1px, transparent 1px)',
      backgroundSize: '34px 34px',
    }}
  />
);

// Official DualWave Plan A ("声学双波环") brand vector mark
export const DualWaveMarkSvg: React.FC<{ size?: number; style?: React.CSSProperties }> = ({
  size = 96,
  style,
}) => (
  <svg width={size} height={size} viewBox="0 0 108 108" style={style}>
    <defs>
      <radialGradient id="dwm-bg" cx="50%" cy="35%" r="72%">
        <stop offset="0%" stopColor="#282835" />
        <stop offset="58%" stopColor="#17171e" />
        <stop offset="100%" stopColor="#0e0e12" />
      </radialGradient>
      <linearGradient id="dwm-red" x1="10%" y1="15%" x2="90%" y2="85%">
        <stop offset="0%" stopColor="#ff5282" />
        <stop offset="100%" stopColor="#d91b4c" />
      </linearGradient>
      <linearGradient id="dwm-cyan" x1="10%" y1="15%" x2="90%" y2="85%">
        <stop offset="0%" stopColor="#38deff" />
        <stop offset="100%" stopColor="#0095d9" />
      </linearGradient>
    </defs>
    <circle cx={54} cy={54} r={51} fill="url(#dwm-bg)" stroke="rgba(255,255,255,0.14)" strokeWidth={1.6} />
    <circle cx={54} cy={54} r={39} fill="none" stroke="rgba(255,255,255,0.07)" strokeWidth={1.2} />
    <path d="M29.98,42.80 A26.5,26.5 0 0,1 78.02,42.80" fill="none" stroke="url(#dwm-red)" strokeWidth={7.8} strokeLinecap="round" />
    <path d="M39.16,44.73 A17.5,17.5 0 0,1 68.84,44.73" fill="none" stroke="#ff6b93" strokeOpacity={0.52} strokeWidth={3.3} strokeLinecap="round" />
    <path d="M75.19,65.27 A24.0,24.0 0 0,1 32.81,65.27" fill="none" stroke="url(#dwm-cyan)" strokeWidth={7.5} strokeLinecap="round" />
    <path d="M66.45,62.72 A15.2,15.2 0 0,1 41.55,62.72" fill="none" stroke="#6ce5ff" strokeOpacity={0.52} strokeWidth={3.1} strokeLinecap="round" />
    <circle cx={54} cy={54} r={7.6} fill="#f7f7fa" />
    <circle cx={54} cy={54} r={3.1} fill="#17171e" />
  </svg>
);
