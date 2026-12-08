// DualWave Douyin 9:16 Promotional Video — Main Composition
// Renders BOTH BGM master (bgm=true) and No-BGM SFX-only master (bgm=false via props-nobgm.json) from the exact same timeline!
import React from 'react';
import { AbsoluteFill, Audio, Sequence, interpolate, staticFile } from 'remotion';
import { DW } from './lib/tokens';
import { FLASH_CUTS, SFX_CUES, SHOTS, TOTAL_FRAMES } from './timeline';
import { FlashCut } from './FlashCut';
import { S1HookScene } from './scenes/S1HookScene';
import { S2DualModeScene } from './scenes/S2DualModeScene';
import { S3AutoDuckingScene } from './scenes/S3AutoDuckingScene';
import { S4MobileLowLatencyScene } from './scenes/S4MobileLowLatencyScene';
import { S5FxSoundSpotlightScene } from './scenes/S5FxSoundSpotlightScene';
import { S6TrioTumbleScene } from './scenes/S6TrioTumbleScene';
import { S7BrandOutroScene } from './scenes/S7BrandOutroScene';

export type DualWavePromoProps = {
  bgm?: boolean;
};

export const BGM_VOLUME = 0.29;

export const DualWaveMain: React.FC<DualWavePromoProps> = ({ bgm = true }) => {
  return (
    <AbsoluteFill style={{ background: DW.bg0 }}>
      {/* 7 Beat-Synced Product Story Shots */}
      <Sequence from={SHOTS.s1_hook.from} durationInFrames={SHOTS.s1_hook.duration} name="S1 痛点破题与方案落地">
        <S1HookScene duration={SHOTS.s1_hook.duration} />
      </Sequence>

      <Sequence from={SHOTS.s2_dualmode.from} durationInFrames={SHOTS.s2_dualmode.duration} name="S2 双模切换英雄控件">
        <S2DualModeScene duration={SHOTS.s2_dualmode.duration} />
      </Sequence>

      <Sequence from={SHOTS.s3_ducking.from} durationInFrames={SHOTS.s3_ducking.duration} name="S3 智能闪避实时双波形">
        <S3AutoDuckingScene duration={SHOTS.s3_ducking.duration} />
      </Sequence>

      <Sequence from={SHOTS.s4_mobile.from} durationInFrames={SHOTS.s4_mobile.duration} name="S4 手机5ms低延迟与无损晶片">
        <S4MobileLowLatencyScene duration={SHOTS.s4_mobile.duration} />
      </Sequence>

      <Sequence from={SHOTS.s5_fxsound.from} durationInFrames={SHOTS.s5_fxsound.duration} name="S5 FxSound十段EQ聚光特写">
        <S5FxSoundSpotlightScene duration={SHOTS.s5_fxsound.duration} />
      </Sequence>

      <Sequence from={SHOTS.s6_trio.from} durationInFrames={SHOTS.s6_trio.duration} name="S6 全平台三端翻飞高潮">
        <S6TrioTumbleScene duration={SHOTS.s6_trio.duration} />
      </Sequence>

      <Sequence from={SHOTS.s7_outro.from} durationInFrames={SHOTS.s7_outro.duration} name="S7 双波环品牌收束落版">
        <S7BrandOutroScene duration={SHOTS.s7_outro.duration} />
      </Sequence>

      {/* 3 Verified Beat-Slam Light Accents (B4, B24, B60 — strictly <= 3 per R4; focused glow prevents dark-scene wash) */}
      {FLASH_CUTS.map((cut, idx) => (
        <Sequence key={`flash-${idx}`} from={Math.max(0, cut - 2)} durationInFrames={8} name={`重拍闪光 #${idx + 1}`}>
          <FlashCut duration={8} strength={idx === 2 ? 0.22 : 0.28} />
        </Sequence>
      ))}

      {/* Central Beat-Locked CC0 Freesound SFX Track (present in both bgm & nobgm masters) */}
      {SFX_CUES.map((cue) => (
        <Sequence
          key={cue.id}
          from={cue.from}
          durationInFrames={Math.min(cue.durationInFrames, Math.max(1, TOTAL_FRAMES - cue.from))}
          name={cue.label}
        >
          <Audio
            src={staticFile(`audio/${cue.src}`)}
            startFrom={cue.startFrom ?? 0}
            volume={(localFrame) => {
              const tail = Math.max(2, cue.durationInFrames - 3);
              const env = interpolate(localFrame, [tail, cue.durationInFrames], [1, 0], {
                extrapolateLeft: 'clamp',
                extrapolateRight: 'clamp',
              });
              return cue.volume * env;
            }}
          />
        </Sequence>
      ))}

      {/* Mixkit Commercial-Free BGM Track (toggled via inputProp `bgm` for dual masters) */}
      {bgm && (
        <Audio
          src={staticFile('audio/tonight-hiphop.mp3')}
          volume={(frame) => {
            const fadeIn = interpolate(frame, [0, 12], [0, 1], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            });
            const fadeOut = interpolate(frame, [TOTAL_FRAMES - 44, TOTAL_FRAMES], [1, 0], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            });
            return BGM_VOLUME * fadeIn * fadeOut;
          }}
        />
      )}
    </AbsoluteFill>
  );
};
