// Workbench manifest for video-shotcraft browser multi-track editor (`http://localhost:5198`)
// Imports SHOTS, SFX_CUES, FLASH_CUTS, TOTAL_FRAMES directly from timeline.ts — 100% single source of truth.
import { createElement, type FC } from 'react';
import { DW } from './lib/tokens';
import { FLASH_CUTS, FPS, HEIGHT, SFX_CUES, SHOTS, TOTAL_FRAMES, WIDTH } from './timeline';
import { BGM_VOLUME, DualWaveMain } from './Main';
import { FlashCut } from './FlashCut';
import { S1HookScene, S1_HOOK_DEFAULTS } from './scenes/S1HookScene';
import { S2DualModeScene, S2_DUALMODE_DEFAULTS } from './scenes/S2DualModeScene';
import { S3AutoDuckingScene, S3_DUCKING_DEFAULTS } from './scenes/S3AutoDuckingScene';
import { S4MobileLowLatencyScene, S4_MOBILE_DEFAULTS } from './scenes/S4MobileLowLatencyScene';
import { S5FxSoundSpotlightScene, S5_FXSOUND_DEFAULTS } from './scenes/S5FxSoundSpotlightScene';
import { S6TrioTumbleScene, S6_TRIO_DEFAULTS } from './scenes/S6TrioTumbleScene';
import { S7BrandOutroScene, S7_OUTRO_DEFAULTS } from './scenes/S7BrandOutroScene';

type Field = Record<string, unknown> & { type: string; key: string; label: string; default: unknown };
const text = (key: string, label: string, def: string): Field => ({ type: 'text', key, label, default: def });
const textarea = (key: string, label: string, def: string): Field => ({ type: 'textarea', key, label, default: def });
const color = (key: string, label: string, def: string): Field => ({ type: 'color', key, label, default: def });
const num = (key: string, label: string, def: number, min: number, max: number, unit = '%'): Field => ({
  type: 'slider',
  key,
  label,
  default: def,
  min,
  max,
  step: 5,
  unit,
});

export const FlashUnit: FC<{ duration?: number }> = ({ duration = 8 }) => createElement(FlashCut, { duration });
FlashUnit.displayName = 'FlashCut';

type ShotKey = keyof typeof SHOTS;
const scene = <T extends Record<string, unknown>>(
  key: ShotKey,
  label: string,
  component: FC<Partial<T> & { duration?: number }>,
  defaults: T,
  schema: Field[],
) => ({
  id: key,
  label,
  from: SHOTS[key].from,
  duration: SHOTS[key].duration,
  component: component as FC<Record<string, unknown>>,
  props: { ...defaults },
  schema,
  durationProp: 'duration',
});

export const WORKBENCH = {
  name: 'DualWave · 抖音 9:16 开源宣传片',
  fps: FPS,
  width: WIDTH,
  height: HEIGHT,
  total: TOTAL_FRAMES,
  background: DW.bg0,
  shots: [
    scene('s1_hook', 'S1 痛点开场与双模破题', S1HookScene, S1_HOOK_DEFAULTS, [
      text('kicker', '眉题标签', S1_HOOK_DEFAULTS.kicker),
      text('leadWord', '首屏冲击词', S1_HOOK_DEFAULTS.leadWord),
      text('painLine1', '痛点第一行', S1_HOOK_DEFAULTS.painLine1),
      text('painPrefix', '痛点前缀词', S1_HOOK_DEFAULTS.painPrefix),
      text('solutionTitle', '破题主标题', S1_HOOK_DEFAULTS.solutionTitle),
      text('solutionSub', '破题副标题', S1_HOOK_DEFAULTS.solutionSub),
      text('solutionTags', '卖点摘要条', S1_HOOK_DEFAULTS.solutionTags),
      color('accent', '主强调色（绯红）', S1_HOOK_DEFAULTS.accent),
      color('accentLink', '辅强调色（青蓝）', S1_HOOK_DEFAULTS.accentLink),
    ]),
    scene('s2_dualmode', 'S2 双模切换英雄控件', S2DualModeScene, S2_DUALMODE_DEFAULTS, [
      text('kicker', '眉题标签', S2_DUALMODE_DEFAULTS.kicker),
      textarea('headline', '主标题', S2_DUALMODE_DEFAULTS.headline),
      text('leftLabel', '模式一文案', S2_DUALMODE_DEFAULTS.leftLabel),
      text('rightLabel', '模式二文案', S2_DUALMODE_DEFAULTS.rightLabel),
      text('caption', '底部说明', S2_DUALMODE_DEFAULTS.caption),
      color('accent', '滑块高亮色', S2_DUALMODE_DEFAULTS.accent),
    ]),
    scene('s3_ducking', 'S3 智能闪避实时双波形', S3AutoDuckingScene, S3_DUCKING_DEFAULTS, [
      text('kicker', '眉题标签', S3_DUCKING_DEFAULTS.kicker),
      text('headline', '主标题', S3_DUCKING_DEFAULTS.headline),
      text('subline', '副标题', S3_DUCKING_DEFAULTS.subline),
      text('pcLabel', '电脑通道名', S3_DUCKING_DEFAULTS.pcLabel),
      text('phoneLabel', '手机通道名', S3_DUCKING_DEFAULTS.phoneLabel),
      num('duckTargetPct', '闪避压低目标音量', S3_DUCKING_DEFAULTS.duckTargetPct, 10, 60),
    ]),
    scene('s4_mobile', 'S4 手机5ms低延迟与晶片', S4MobileLowLatencyScene, S4_MOBILE_DEFAULTS, [
      text('kicker', '眉题标签', S4_MOBILE_DEFAULTS.kicker),
      textarea('headline', '主标题', S4_MOBILE_DEFAULTS.headline),
      text('chip1Title', '晶片① 标题', S4_MOBILE_DEFAULTS.chip1Title),
      text('chip1Sub', '晶片① 副标', S4_MOBILE_DEFAULTS.chip1Sub),
      text('chip2Title', '晶片② 标题', S4_MOBILE_DEFAULTS.chip2Title),
      text('chip2Sub', '晶片② 副标', S4_MOBILE_DEFAULTS.chip2Sub),
      text('chip3Title', '晶片③ 标题', S4_MOBILE_DEFAULTS.chip3Title),
      text('chip3Sub', '晶片③ 副标', S4_MOBILE_DEFAULTS.chip3Sub),
    ]),
    scene('s5_fxsound', 'S5 FxSound十段EQ聚光特写', S5FxSoundSpotlightScene, S5_FXSOUND_DEFAULTS, [
      text('kicker', '眉题标签', S5_FXSOUND_DEFAULTS.kicker),
      textarea('headline', '主标题', S5_FXSOUND_DEFAULTS.headline),
      text('noteTitle', '卡片注记标题', S5_FXSOUND_DEFAULTS.noteTitle),
      text('noteHighlight', '高亮标签内容', S5_FXSOUND_DEFAULTS.noteHighlight),
      color('accent', '聚光光束主色', S5_FXSOUND_DEFAULTS.accent),
      color('accentLink', '二圈光束辅色', S5_FXSOUND_DEFAULTS.accentLink),
    ]),
    scene('s6_trio', 'S6 全平台三端翻飞高潮', S6TrioTumbleScene, S6_TRIO_DEFAULTS, [
      text('eyebrow', '眉题文案', S6_TRIO_DEFAULTS.eyebrow),
      text('headlineLine1', '高潮大字①', S6_TRIO_DEFAULTS.headlineLine1),
      text('headlineLine2', '高潮大字②', S6_TRIO_DEFAULTS.headlineLine2),
      text('subtitle', '底部副标', S6_TRIO_DEFAULTS.subtitle),
      color('accent', '主强调色', S6_TRIO_DEFAULTS.accent),
      color('accentLink', '辅强调色', S6_TRIO_DEFAULTS.accentLink),
    ]),
    scene('s7_outro', 'S7 双波环品牌收束落版', S7BrandOutroScene, S7_OUTRO_DEFAULTS, [
      text('wordmark', '品牌字标', S7_OUTRO_DEFAULTS.wordmark),
      text('tagline', '品牌定位语', S7_OUTRO_DEFAULTS.tagline),
      text('platforms', '支持平台行', S7_OUTRO_DEFAULTS.platforms),
      text('projectBadge', '开源标识胶囊', S7_OUTRO_DEFAULTS.projectBadge),
      color('accent', '绯红环色', S7_OUTRO_DEFAULTS.accent),
      color('accentLink', '青蓝环色', S7_OUTRO_DEFAULTS.accentLink),
    ]),
  ],
  transitions: FLASH_CUTS.map((cut, i) => ({
    id: `flash-${i + 1}`,
    label: `重拍闪光 #${i + 1} (@${cut}f)`,
    from: Math.max(0, cut - 2),
    duration: 8,
    component: FlashUnit as FC<Record<string, unknown>>,
    durationProp: 'duration',
    cardId: 'flash-cut',
    cardName: '声学重拍闪光',
  })),
  sfx: SFX_CUES.map((s) => ({
    from: s.from,
    duration: Math.min(s.durationInFrames, Math.max(1, TOTAL_FRAMES - s.from)),
    src: `audio/${s.src}`,
    volume: s.volume,
  })),
  bgm: [{ from: 0, duration: TOTAL_FRAMES, src: 'audio/tonight-hiphop.mp3', volume: BGM_VOLUME }],
  order: ['transitions', 'captions', 'overlays'] as const,
  original: DualWaveMain as FC<Record<string, unknown>>,
};
