// Subtle acoustic beat-slam light pulse (used ONLY at the <=3 verified top-energy slam downbeats: B4, B24, B60)
import React from 'react';
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion';

export const FlashCut: React.FC<{ duration?: number; strength?: number }> = ({ duration = 8, strength = 0.28 }) => {
  const f = useCurrentFrame();
  const peak = Math.max(1, Math.min(2, Math.floor(duration * 0.25)));
  const op = interpolate(f, [0, peak, duration], [0, strength, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  if (op <= 0.002) return null;
  return (
    <AbsoluteFill
      style={{
        pointerEvents: 'none',
        mixBlendMode: 'screen',
        opacity: op,
        background:
          'radial-gradient(ellipse 64% 44% at 45% 43%, rgba(255,244,248,0.92) 0%, rgba(255,120,168,0.42) 38%, rgba(0,184,230,0.12) 64%, rgba(0,0,0,0) 78%)',
      }}
    />
  );
};
