// Single source of truth for DualWave Douyin 9:16 beat-synced timeline, SFX cues, and slam accents.
// Imported by BOTH Main.tsx and workbench.ts so rendering and workbench editing share 100% identical timing.

export const FPS = 30;
export const WIDTH = 1080;
export const HEIGHT = 1920;

// Verified OLS bar downbeat grid from analysis/beat_data.json (tonight-hiphop.mp3, Mixkit Free License)
// Match = 100.0% across 18 bars, mean_abs_err = 3.07ms, max_abs_err = 7.66ms.
export const SOURCE_BPM = 104.992;
export const SOURCE_BEAT0 = 1.46360; // Audit truth — never mutate with render offset!
export const BEAT_INT = 0.571472;    // 60 / 104.992 sec per beat

// Pipeline render audio priming offset (Remotion 4.0.484 + AAC 48kHz mp4).
// Measured via probe render xcorr (r=0.9766): +42.31ms (+1.269f @ 30fps).
export const OUTPUT_AUDIO_OFFSET_SEC = 0.042313;

export const beatT = (n: number) => SOURCE_BEAT0 + OUTPUT_AUDIO_OFFSET_SEC + n * BEAT_INT;
export const beatF = (n: number) => Math.round(beatT(n) * FPS);

const f0 = 0;
const fB8 = beatF(8);   // 182f (6.07s)
const fB16 = beatF(16); // 319f (10.63s)
const fB24 = beatF(24); // 457f (15.23s)
const fB34 = beatF(34); // 628f (20.93s)
const fB46 = beatF(46); // 834f (27.80s)
const fB56 = beatF(56); // 1005f (33.50s)
const fB68 = beatF(68); // 1211f (40.37s)

export const SHOTS = {
  s1_hook:     { from: f0,   to: fB8,  duration: fB8 - f0 },
  s2_dualmode: { from: fB8,  to: fB16, duration: fB16 - fB8 },
  s3_ducking:  { from: fB16, to: fB24, duration: fB24 - fB16 },
  s4_mobile:   { from: fB24, to: fB34, duration: fB34 - fB24 },
  s5_fxsound:  { from: fB34, to: fB46, duration: fB46 - fB34 },
  s6_trio:     { from: fB46, to: fB56, duration: fB56 - fB46 },
  s7_outro:    { from: fB56, to: fB68, duration: fB68 - fB56 },
} as const;

export const TOTAL_FRAMES = fB68; // 1211f (~40.37s, calibrated with +42.31ms AAC priming offset)

// Strictly <= 3 full-frame beat slams (aesthetic-rules R4), aligned to top-3 verified energy/kick beats
// B4 (k=1.00, 3.75s) -> +20 beats -> B24 (k=0.99, 15.18s) -> +36 beats -> B60 (peak RMS 0.64, 35.75s)
export const SLAM_BEATS = [4, 24, 60] as const;
export const FLASH_CUTS = SLAM_BEATS.map((b) => beatF(b));

// Exact measured 10ms RMS peak times (seconds) from public/audio/sfx/audio-manifest.json
export const SFX_PEAK_SEC: Record<string, number> = {
  'sfx/fs-878248.mp3': 0.035, // UI Hover Micro Swish (-6.0 dBFS)
  'sfx/fs-449645.mp3': 0.125, // Transition soft whoosh (-0.33 dBFS)
  'sfx/fs-879272.mp3': 0.015, // Low Thud 49Hz (-2.1 dBFS)
  'sfx/fs-558238.mp3': 0.145, // Distorted Impact Short (-0.25 dBFS)
  'sfx/fs-278205.mp3': 0.035, // Switch Flip #1 (-0.89 dBFS)
  'sfx/fs-830459.mp3': 0.015, // Flashlight Click On (-7.0 dBFS)
  'sfx/fs-859482.mp3': 2.285, // Cinematic Riser #3 subtle (-2.0 dBFS, active 0.33..2.35s)
  'sfx/fs-878247.mp3': 0.005, // UI Hover Glass Ping (-8.15 dBFS)
  'sfx/fs-388958.mp3': 0.085, // Soft Two-Finger Snap (-13.8 dBFS)
};

export interface SfxCue {
  id: string;
  label: string;
  from: number;
  durationInFrames: number;
  src: string; // relative to public/audio/
  volume: number;
  startFrom?: number;
}

const sfxFrom = (targetPeakFrame: number, src: string) => {
  const peakF = (SFX_PEAK_SEC[src] ?? 0) * FPS;
  const outOffF = OUTPUT_AUDIO_OFFSET_SEC * FPS;
  return Math.max(0, Math.round(targetPeakFrame - peakF - outOffF));
};

// Declarative SFX cues strictly derived from beatF() / SHOTS (no naked frame literals)
export const SFX_CUES: SfxCue[] = [
  // S1 Opening: subtle riser into B4 Slam #1 ("DualWave 普通耳机变双模")
  {
    id: 's1-riser',
    label: 'S1 开场铺垫 riser -> B4',
    from: sfxFrom(beatF(4), 'sfx/fs-859482.mp3'),
    durationInFrames: 72,
    src: 'sfx/fs-859482.mp3',
    volume: 0.42,
  },
  {
    id: 's1-slam1',
    label: 'S1 B4 方案破题落地重击',
    from: sfxFrom(beatF(4), 'sfx/fs-879272.mp3'),
    durationInFrames: 24,
    src: 'sfx/fs-879272.mp3',
    volume: 0.48,
  },
  // S2 Segmented Thumb Hero: physical switch click + airy swish right on B12
  {
    id: 's2-enter-swish',
    label: 'S2 控件浮入轻扫',
    from: sfxFrom(SHOTS.s2_dualmode.from + 4, 'sfx/fs-878248.mp3'),
    durationInFrames: 12,
    src: 'sfx/fs-878248.mp3',
    volume: 1.35,
  },
  {
    id: 's2-switch-click',
    label: 'S2 B12 物理开关按下',
    from: sfxFrom(beatF(12), 'sfx/fs-278205.mp3'),
    durationInFrames: 18,
    src: 'sfx/fs-278205.mp3',
    volume: 0.72,
  },
  {
    id: 's2-thumb-whoosh',
    label: 'S2 滑杆推切到位',
    from: sfxFrom(beatF(12) + 5, 'sfx/fs-878248.mp3'),
    durationInFrames: 12,
    src: 'sfx/fs-878248.mp3',
    volume: 1.35,
  },
  // S3 Auto-Ducking: delicate glass ping + subtle fader slide when phone voice triggers PC volume duck at B20
  {
    id: 's3-duck-trigger',
    label: 'S3 B20 手机语音触发智能闪避',
    from: sfxFrom(beatF(20), 'sfx/fs-878247.mp3'),
    durationInFrames: 16,
    src: 'sfx/fs-878247.mp3',
    volume: 1.65,
  },
  {
    id: 's3-fader-slide',
    label: 'S3 推子滑降压低音效',
    from: sfxFrom(beatF(20) + 5, 'sfx/fs-878248.mp3'),
    durationInFrames: 12,
    src: 'sfx/fs-878248.mp3',
    volume: 1.2,
  },
  // S4 Mobile + Low Latency: B24 Slam #2 + 3-step alternating chip pop (anti-machine-gun decay, boosted per A6!)
  {
    id: 's4-slam2',
    label: 'S4 B24 低延迟移动联动重拍',
    from: sfxFrom(beatF(24), 'sfx/fs-879272.mp3'),
    durationInFrames: 24,
    src: 'sfx/fs-879272.mp3',
    volume: 0.62,
  },
  {
    id: 's4-chip1',
    label: 'S4 晶片1弹出 (5ms低延迟)',
    from: sfxFrom(beatF(26), 'sfx/fs-388958.mp3'),
    durationInFrames: 10,
    src: 'sfx/fs-388958.mp3',
    volume: 2.35,
  },
  {
    id: 's4-chip2',
    label: 'S4 晶片2弹出 (24-bit无损)',
    from: sfxFrom(beatF(28), 'sfx/fs-830459.mp3'),
    durationInFrames: 14,
    src: 'sfx/fs-830459.mp3',
    volume: 1.35,
  },
  {
    id: 's4-chip3',
    label: 'S4 晶片3弹出 (Wi-Fi/USB直连)',
    from: sfxFrom(beatF(30), 'sfx/fs-388958.mp3'),
    durationInFrames: 10,
    src: 'sfx/fs-388958.mp3',
    volume: 1.85,
  },
  // S5 Spotlight Hero Card: physical light switch clunk -> zoom whoosh -> single outline beam shimmer -> reseat click
  {
    id: 's5-light-clunk',
    label: 'S5 暗场开灯推闸',
    from: sfxFrom(SHOTS.s5_fxsound.from + 4, 'sfx/fs-278205.mp3'),
    durationInFrames: 16,
    src: 'sfx/fs-278205.mp3',
    volume: 0.62,
  },
  {
    id: 's5-zoom-whoosh',
    label: 'S5 聚光锁定推进加速段 whoosh',
    from: sfxFrom(beatF(36) + 14, 'sfx/fs-449645.mp3'),
    durationInFrames: 32,
    src: 'sfx/fs-449645.mp3',
    volume: 0.78,
  },
  {
    id: 's5-beam-shimmer',
    label: 'S5 EQ 轮廓光束扫过',
    from: sfxFrom(beatF(39), 'sfx/fs-878247.mp3'),
    durationInFrames: 18,
    src: 'sfx/fs-878247.mp3',
    volume: 1.8,
  },
  {
    id: 's5-reseat',
    label: 'S5 EQ 卡片归位',
    from: sfxFrom(beatF(44), 'sfx/fs-830459.mp3'),
    durationInFrames: 14,
    src: 'sfx/fs-830459.mp3',
    volume: 1.4,
  },
  // S6 Card Flock Tumble -> S7 Outro: cinematic riser -> B60 Slam #3 -> glass tail
  {
    id: 's6-flock-whoosh',
    label: 'S6 三端卡片 3D 翻飞',
    from: sfxFrom(SHOTS.s6_trio.from + 12, 'sfx/fs-449645.mp3'),
    durationInFrames: 34,
    src: 'sfx/fs-449645.mp3',
    volume: 0.82,
  },
  {
    id: 's6-collapse-thud',
    label: 'S6 B52 卡片收束烟雾环',
    from: sfxFrom(beatF(52), 'sfx/fs-879272.mp3'),
    durationInFrames: 24,
    src: 'sfx/fs-879272.mp3',
    volume: 0.56,
  },
  {
    id: 's7-finale-riser',
    label: 'S7 终局品牌收束 riser -> B60',
    from: sfxFrom(beatF(60), 'sfx/fs-859482.mp3'),
    durationInFrames: 72,
    src: 'sfx/fs-859482.mp3',
    volume: 0.44,
  },
  {
    id: 's7-slam3',
    label: 'S7 B60 双波环定妆终局重击',
    from: sfxFrom(beatF(60), 'sfx/fs-558238.mp3'),
    durationInFrames: 68,
    src: 'sfx/fs-558238.mp3',
    volume: 0.34,
  },
  {
    id: 's7-sparkle',
    label: 'S7 字标亮出余韵',
    from: sfxFrom(beatF(62), 'sfx/fs-878247.mp3'),
    durationInFrames: 18,
    src: 'sfx/fs-878247.mp3',
    volume: 1.85,
  },
];
