// Compares Rust `dsp-engine` (golden_runner) sample-for-sample against FxSound's official
// bit-exact JavaScript DSP engine across all 23 official scenarios + 48 kHz DualWave tests.
//
// Usage: node crates/dsp-engine/tests/golden_compare.mjs <path-to-fxsound-js-dsp-dir> <path-to-golden_runner.exe>
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const jsDir = path.resolve(
  process.argv[2] || "E:\\Downloads\\fxsound-app\\web\\dsp-tutorial\\js\\dsp"
);
const runner = path.resolve(
  process.argv[3] || "target\\release\\golden_runner.exe"
);
const workDir = path.resolve("crates\\dsp-engine\\tests\\work");
fs.mkdirSync(workDir, { recursive: true });

for (const name of ["controls", "sos", "aural", "lex", "wide", "maximizer", "play", "pipeline"]) {
  require(path.join(jsDir, `${name}.js`));
}
const { pipeline } = globalThis.FxDsp;

function rng(seed) {
  return function () {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function signalA(fsHz) {
  const n = 4 * fsHz;
  const buf = new Float32Array(n * 2);
  const r = rng(12345);
  const tones = [
    { f: 110, l: 0.3, r: 0.2 },
    { f: 220, l: 0.15, r: 0.25 },
    { f: 440, l: 0.2, r: 0.2 },
    { f: 1760, l: 0.06, r: 0.03 },
    { f: 5000, l: 0.02, r: 0.04 },
  ];
  for (let i = 0; i < n; i++) {
    const t = i / fsHz;
    const env = Math.exp(-(t % 1.0) * 2.0) * (t >= 2.5 && t < 3.0 ? 1.8 : 1.0);
    let L = 0;
    let R = 0;
    for (const k of tones) {
      const s = Math.sin(2 * Math.PI * k.f * t);
      L += k.l * s;
      R += k.r * s;
    }
    const noise = (r() * 2 - 1) * 0.01;
    buf[2 * i] = (L + noise) * env * 0.8;
    buf[2 * i + 1] = (R - noise) * env * 0.8;
  }
  return buf;
}

function signalB(fsHz) {
  const n = 16 * fsHz;
  const buf = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) {
    const t = i / fsHz;
    const amp = t < 12 ? 0.015 : 0.25;
    const s = Math.sin(2 * Math.PI * 330 * t) + 0.5 * Math.sin(2 * Math.PI * 990 * t);
    buf[2 * i] = amp * s;
    buf[2 * i + 1] = amp * s * 0.9;
  }
  return buf;
}

const signals = {
  A44: { fs: 44100, block: 441, data: signalA(44100) },
  B44: { fs: 44100, block: 441, data: signalB(44100) },
  A48: { fs: 48000, block: 480, data: signalA(48000) },
};
for (const [k, v] of Object.entries(signals)) {
  fs.writeFileSync(path.join(workDir, `in_${k}.f32`), Buffer.from(v.data.buffer));
}

const EQ = [0, -12, 0, 0, 0, 12, 0, 0, 6, 0];
const scenarios = [
  ["neutral", "A44", {}],
  ["eq_gains", "A44", { gains: EQ }],
  ["eq_gains_q3", "A44", { gains: EQ, qMultiplier: 3 }],
  ["mg_bal_a", "A44", { masterGainDb: 6, balanceDb: -10 }],
  ["mg_bal_b", "A44", { masterGainDb: -10, balanceDb: 12 }],
  ["fid5", "A44", { fidelity: 5 }],
  ["fid10", "A44", { fidelity: 10 }],
  ["amb2", "A44", { ambience: 2 }],
  ["amb5", "A44", { ambience: 5 }],
  ["amb10", "A44", { ambience: 10 }],
  ["sur5", "A44", { surround: 5 }],
  ["sur10", "A44", { surround: 10 }],
  ["dyn0_hot", "A44", { masterGainDb: 12 }],
  ["dyn3", "A44", { dynamicBoost: 3 }],
  ["dyn5", "A44", { dynamicBoost: 5 }],
  ["dyn10", "A44", { dynamicBoost: 10 }],
  ["bass5", "A44", { bass: 5 }],
  ["bass10", "A44", { bass: 10 }],
  [
    "all_44k",
    "A44",
    {
      gains: EQ,
      masterGainDb: -4,
      balanceDb: 4,
      fidelity: 5,
      ambience: 5,
      surround: 5,
      dynamicBoost: 5,
      bass: 5,
      volumeLeveling: 2,
    },
  ],
  ["eq_off", "A44", { eq: false, masterGainDb: 6, fidelity: 5 }],
  ["power_off", "A44", { power: false, masterGainDb: 6, fidelity: 5, volumeLeveling: 2 }],
  ["vl2", "B44", { volumeLeveling: 2 }],
  ["vl4", "B44", { volumeLeveling: 4 }],
  [
    "all_48k",
    "A48",
    {
      gains: EQ,
      masterGainDb: -2,
      balanceDb: -3,
      fidelity: 6,
      ambience: 4,
      surround: 5,
      dynamicBoost: 5,
      bass: 6,
      volumeLeveling: 2,
    },
  ],
];

const TOL = 1e-5;
let failures = 0;

for (const [name, sigKey, settings] of scenarios) {
  const sig = signals[sigKey];
  const inFile = path.join(workDir, `in_${sigKey}.f32`);
  const outFile = path.join(workDir, `out_${name}.f32`);

  const ref = pipeline.render(sig.data, settings, {}, { sampleRate: sig.fs, bufferFrames: sig.block }).output;

  const t0 = performance.now();
  execFileSync(runner, [inFile, outFile, String(sig.fs), String(sig.block), JSON.stringify(settings)]);
  const elapsedMs = performance.now() - t0;

  const rustBuf = fs.readFileSync(outFile);
  const rustOut = new Float32Array(rustBuf.buffer, rustBuf.byteOffset, rustBuf.byteLength / 4);
  if (rustOut.length !== ref.length) {
    console.error(`FAIL  ${name.padEnd(14)} length mismatch ${rustOut.length} vs ${ref.length}`);
    failures++;
    continue;
  }

  let maxErr = 0;
  let maxIdx = 0;
  for (let i = 0; i < ref.length; i++) {
    const err = Math.abs(rustOut[i] - ref[i]);
    if (err > maxErr) {
      maxErr = err;
      maxIdx = i;
    }
  }
  const ok = maxErr <= TOL;
  if (!ok) failures++;
  console.log(
    `${ok ? "PASS" : "FAIL"}  ${name.padEnd(14)} max|err|=${maxErr.toExponential(3)} (at ${maxIdx})  time=${elapsedMs.toFixed(1)}ms`
  );
}

console.log(
  failures === 0
    ? `\nALL ${scenarios.length} GOLDEN SCENARIOS PASSED (tol=${TOL})`
    : `\n${failures}/${scenarios.length} SCENARIOS FAILED`
);
process.exit(failures === 0 ? 0 : 1);
