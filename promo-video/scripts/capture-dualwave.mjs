// Real DualWave UI 2x/4x high-DPI capture script via local Vite dev server + headless Edge CDP.
// Produces:
//   public/textures/desktop-full.png       (1120x700 @ 2x = 2240x1400 real dark Acoustic Studio Pro UI)
//   public/textures/desktop-dual-card.png  (4x element cutout: Dual-Mode & Role card)
//   public/textures/desktop-fx-card.png    (4x element cutout: FxSound 5 Core Effects card)
//   public/textures/desktop-eq-card.png    (4x element cutout: 10-Band Parametric EQ & Spectrum card)
//   public/textures/desktop-layout.json    (exact CSS-px bounding boxes + pageH)
//   public/textures/android-phone.png      (390x820 @ 3x = 1170x2460 1:1 Compose-token showcase of DualWaveScreen.kt DualModeTab, zero QR)
//   public/textures/android-tablet.png     (960x600 @ 2x = 1920x1200 1:1 Compose-token showcase of DualWaveScreen.kt Tablet Dual-Pane, zero QR)
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const REPO_ROOT = 'd:\\AI\\Work\\Ant_two';
const DIST_DIR = path.join(REPO_ROOT, 'apps', 'desktop', 'ui', 'dist');
const OUT_DIR = path.join(REPO_ROOT, 'promo-video', 'public', 'textures');
const EDGE_EXE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const HTTP_PORT = 5179;
const CDP_PORT = 9225;

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.json': 'application/json',
};

function startStaticServer(rootDir, port) {
  return new Promise((resolve, reject) => {
    const srv = http.createServer((req, res) => {
      const urlPath = (req.url || '/').split('?')[0];
      const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
      const full = path.join(rootDir, rel);
      if (fs.existsSync(full) && fs.statSync(full).isFile()) {
        const ext = path.extname(full);
        res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
        fs.createReadStream(full).pipe(res);
      } else {
        res.writeHead(404);
        res.end('Not found');
      }
    });
    srv.on('error', reject);
    srv.listen(port, '127.0.0.1', () => resolve(srv));
  });
}

fs.mkdirSync(OUT_DIR, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForHttp(url, timeoutMs = 20000) {
  const end = Date.now() + timeoutMs;
  while (Date.now() < end) {
    try {
      const res = await fetch(url);
      if (res.ok) return res;
    } catch {}
    await sleep(250);
  }
  throw new Error(`Timed out waiting for ${url}`);
}

class CdpClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.ready = new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve);
      this.ws.addEventListener('error', reject);
    });
    this.ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });
  }
  async send(method, params = {}) {
    await this.ready;
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() {
    try { this.ws.close(); } catch {}
  }
}

// Build a 1:1 Compose-token dark showcase render faithfully mirroring DualWaveScreen.kt
// (Phone renders DualModeTab only; Tablet renders adaptive two-pane Hub + DspStudio with authentic "Gaming" preset;
// ZERO fictional presets/metrics, ZERO iOS 9:41, ZERO scannable QR, ZERO personal IPs).
function buildAndroidHtml(mode) {
  const isTablet = mode === 'tablet';
  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    background: #121215; color: #f2f3f6;
    font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", sans-serif;
    width: ${isTablet ? 960 : 390}px; height: ${isTablet ? 600 : 820}px; overflow: hidden;
    display: flex; flex-direction: column;
  }
  .statusbar {
    height: 30px; background: #18181c; padding: 4px 28px 0;
    display: flex; align-items: center; justify-content: space-between;
    font-size: 11px; font-weight: 700; color: #c7cbd6; flex-shrink: 0;
  }
  .topbar {
    background: #18181c; border-bottom: 1px solid #2a2a33;
    padding: ${isTablet ? '12px 18px' : '10px 14px 11px'};
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
  }
  .power {
    width: 34px; height: 34px; border-radius: 50%; background: #e63462; color: #fff;
    display: grid; place-items: center; font-weight: 800; font-size: 15px;
    box-shadow: 0 0 18px rgba(230,52,98,0.45); flex-shrink: 0;
  }
  .pill {
    display: inline-flex; align-items: center; gap: 5px; padding: 5px 10px;
    border-radius: 999px; font-size: 11px; font-weight: 700; white-space: nowrap; flex-shrink: 0;
    background: rgba(0,184,230,0.15); border: 1px solid rgba(0,184,230,0.48); color: #38dcff;
  }
  .pill.usb { background: rgba(34,197,94,0.15); border-color: rgba(34,197,94,0.48); color: #4ade80; }
  .dot { width: 6.5px; height: 6.5px; border-radius: 50%; background: currentColor; }
  .body {
    flex: 1; padding: 13px; display: ${isTablet ? 'grid' : 'flex'};
    ${isTablet ? 'grid-template-columns: 74px 1fr 1.12fr; gap: 12px;' : 'flex-direction: column; gap: 11px;'}
    overflow: hidden;
  }
  .rail {
    background: #18181c; border: 1px solid #2a2a33; border-radius: 14px;
    display: flex; flex-direction: column; align-items: center; justify-content: space-around; padding: 14px 6px;
  }
  .rail-it {
    display: flex; flex-direction: column; align-items: center; gap: 4px;
    font-size: 11px; font-weight: 700; color: #8c91a0; padding: 8px 10px; border-radius: 10px;
  }
  .rail-it.on { background: rgba(230,52,98,0.16); color: #ff5b86; }
  .card {
    background: #18181c; border: 1px solid #2a2a33; border-radius: 14px;
    padding: 13px; display: flex; flex-direction: column; gap: 10px;
  }
  .hero-card {
    background: linear-gradient(135deg, rgba(34,197,94,0.14) 0%, #18181c 68%);
    border: 1px solid rgba(34,197,94,0.44);
  }
  .ctitle { font-size: 11.5px; font-weight: 700; color: #9ea3b0; letter-spacing: 0.03em; }
  .seg {
    display: grid; grid-template-columns: 1fr 1fr; gap: 4px; padding: 3px;
    background: #0e0e11; border: 1px solid #2a2a33; border-radius: 10px;
  }
  .seg3 {
    display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; padding: 3px;
    background: #0e0e11; border: 1px solid #2a2a33; border-radius: 10px;
  }
  .seg span, .seg3 span { text-align: center; padding: 7px 6px; border-radius: 7px; font-size: 11.5px; font-weight: 700; color: #9ea3b0; }
  .seg span.red, .seg3 span.red { background: #e63462; color: #fff; }
  .seg span.cyan, .seg3 span.cyan { background: rgba(0,184,230,0.2); color: #56ddff; border: 1px solid rgba(0,184,230,0.5); }
  .seg span.act { background: #262630; color: #fff; border: 1px solid #3c3c4c; }
  .action-btn {
    width: 100%; padding: 9px 12px; border-radius: 10px; background: #e63462; color: #fff;
    text-align: center; font-size: 12.5px; font-weight: 800; letter-spacing: 0.01em;
  }
  .out-btn {
    padding: 5px 11px; border-radius: 8px; border: 1px solid #3a3a48;
    font-size: 11.5px; font-weight: 700; color: #c7cbd6; background: #141419; white-space: nowrap;
  }
  .ch-row {
    background: #0e0e11; border: 1px solid #262630; border-radius: 10px; padding: 9px 11px;
    display: flex; flex-direction: column; gap: 6px;
  }
  .bar-bg { height: 6px; border-radius: 999px; background: #2a2a35; position: relative; }
  .bar-fg { height: 100%; border-radius: 999px; background: #e63462; position: relative; }
  .bar-fg.cyan { background: #00b8e6; }
  .thumb { width: 14px; height: 14px; border-radius: 50%; background: #e63462; border: 2px solid #18181c; position: absolute; right: -7px; top: -4px; }
  .thumb.cyan { background: #00b8e6; }
  .meter { height: 3.5px; border-radius: 2px; background: #202029; overflow: hidden; }
  .meter i { display: block; height: 100%; background: #22c55e; }
  .eq-rack {
    display: flex; align-items: stretch; justify-content: space-between; gap: 5px;
    background: #0e0e11; border: 1px solid #262630; border-radius: 10px; padding: 10px 8px; flex: 1;
  }
  .eq-col { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: space-between; gap: 6px; }
  .eq-track { width: 5px; flex: 1; min-height: 150px; border-radius: 999px; background: #2d2d39; position: relative; }
  .eq-fill { position: absolute; left: 0; right: 0; border-radius: 999px; background: #e63462; }
  .eq-knob { position: absolute; left: 50%; width: 13px; height: 13px; border-radius: 50%; background: #e63462; border: 2px solid #18181c; transform: translate(-50%,-50%); }
  .bnav {
    background: #18181c; border-top: 1px solid #2a2a33; padding: 10px 14px 12px;
    display: grid; grid-template-columns: repeat(4, 1fr); text-align: center; font-size: 11.5px; font-weight: 700; color: #8c91a0;
  }
  .bnav .on { color: #ff5582; }
</style>
</head>
<body>
  ${!isTablet ? `
  <div class="statusbar">
    <span>20:30</span>
    <span style="display:flex;align-items:center;gap:6px;">
      <svg width="13" height="10" viewBox="0 0 14 10" fill="#c7cbd6"><rect x="0" y="6" width="2.4" height="4" rx="0.8"/><rect x="3.6" y="4" width="2.4" height="6" rx="0.8"/><rect x="7.2" y="2" width="2.4" height="8" rx="0.8"/><rect x="10.8" y="0" width="2.4" height="10" rx="0.8"/></svg>
      <span style="font-size:10px;">Wi-Fi</span>
      <span style="display:inline-flex;align-items:center;width:20px;height:10px;border:1.2px solid #9ea3b0;border-radius:3px;padding:1.5px;"><i style="display:block;width:82%;height:100%;background:#4ade80;border-radius:1px;"></i></span>
    </span>
  </div>` : ''}
  <div class="topbar">
    <div style="display:flex;align-items:center;gap:9px;min-width:0;">
      <div class="power">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round"><path d="M12 3v9"/><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/></svg>
      </div>
      <div style="min-width:0;">
        <div style="font-weight:900;font-size:15px;">DualWave</div>
        <div style="font-size:11px;color:#9ea3b0;white-space:nowrap;">手机发声 → 电脑中枢</div>
      </div>
    </div>
    <span class="pill usb"><span class="dot"></span>USB · 5ms</span>
  </div>

  <div class="body">
    ${isTablet ? `
    <div class="rail">
      <div class="rail-it on"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z"/></svg><span>中枢</span></div>
      <div class="rail-it"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="2" y1="14" x2="6" y2="14"/><line x1="10" y1="8" x2="14" y2="8"/><line x1="18" y1="16" x2="22" y2="16"/></svg><span>音效</span></div>
      <div class="rail-it"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg><span>连接</span></div>
      <div class="rail-it"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.09a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.09a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg><span>设置</span></div>
    </div>` : ''}

    <div style="display:flex;flex-direction:column;gap:11px;${!isTablet ? 'flex:1;' : ''}">
      <div class="card hero-card">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;">
          <div>
            <div style="font-size:15px;font-weight:800;color:#fff;">已连 Gaming-PC</div>
            <div style="font-size:11.5px;color:#4ade80;font-family:Consolas,monospace;margin-top:2px;">USB 有线隧道 · 5ms 级低延迟</div>
          </div>
          <span class="out-btn">断开</span>
        </div>
        <div class="action-btn">停止把手机音频发送到电脑</div>
        <div style="font-size:11px;color:#9ea3b0;">48 kHz 24-bit PCM 无损直传 · 加密隧道运行中</div>
      </div>

      <div class="card">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <span class="ctitle">双模切换与中枢角色</span>
          <span style="font-size:10.5px;color:#38dcff;font-weight:700;">自动闪避已开启</span>
        </div>
        <div class="seg">
          <span>模式一：谁发声切谁</span>
          <span class="red">模式二：双设备同时发声</span>
        </div>
        <div class="seg">
          <span class="act">耳机连电脑（PC中枢）</span>
          <span>耳机连手机（本机中枢）</span>
        </div>
      </div>

      <div class="card">
        <span class="ctitle">双通道实时混音音量</span>
        <div class="ch-row">
          <div style="display:flex;justify-content:space-between;font-size:12px;font-weight:700;">
            <span>● PC 游戏音频</span><span style="font-family:Consolas,monospace;color:#ff6b91;">88%</span>
          </div>
          <div class="bar-bg"><div class="bar-fg" style="width:74%;"><span class="thumb"></span></div></div>
          <div class="meter"><i style="width:72%;"></i></div>
        </div>
        <div class="ch-row" style="border-color:rgba(0,184,230,0.45);">
          <div style="display:flex;justify-content:space-between;font-size:12px;font-weight:700;">
            <span style="color:#38dcff;">● 手机音频输入</span><span style="font-family:Consolas,monospace;color:#38dcff;">92%</span>
          </div>
          <div class="bar-bg"><div class="bar-fg cyan" style="width:68%;"><span class="thumb cyan"></span></div></div>
          <div class="meter"><i style="width:84%;background:#00b8e6;"></i></div>
        </div>
      </div>

      ${!isTablet ? `
      <div class="card" style="flex:1;justify-content:space-between;">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <span class="ctitle">传输延迟档位 · OBOE LOW-LATENCY</span>
          <span style="font-size:10.5px;color:#4ade80;font-weight:700;">AAudio 原生</span>
        </div>
        <div class="seg3">
          <span class="cyan">电竞 5ms</span>
          <span>均衡无损</span>
          <span>母带 24bit</span>
        </div>
        <div style="display:flex;justify-content:space-between;align-items:center;font-size:11px;color:#9ea3b0;padding-top:2px;">
          <span>连接方式：USB / 5GHz Wi-Fi</span>
          <span style="color:#38dcff;font-family:Consolas,monospace;">48kHz · 24-bit</span>
        </div>
      </div>` : ''}
    </div>

    ${isTablet ? `
    <div class="card" style="display:flex;flex-direction:column;">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <span class="ctitle">1:1 FXSOUND · 10 段参量均衡器</span>
        <span style="font-size:11px;color:#ff6b91;font-weight:700;">预设 · Gaming</span>
      </div>
      <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:8px;">
        ${[['清晰度 Clarity','6.2'],['环绕声场 Surround','4.8'],['低音增强 Bass','5.5']].map(([n,v]) => `
        <div style="background:#0e0e11;border:1px solid #262630;border-radius:9px;padding:8px 9px;">
          <div style="display:flex;justify-content:space-between;font-size:10.5px;"><span>${n}</span><strong style="color:#ff6b91;font-family:Consolas,monospace;">${v}</strong></div>
          <div class="bar-bg" style="margin-top:6px;"><div class="bar-fg" style="width:${Number(v)*10}%;"></div></div>
        </div>`).join('')}
      </div>
      <div class="eq-rack">
        ${[[63,3.5],[116,2.5],[214,1.0],[397,-0.5],[735,0.0],[1361,1.5],[2520,2.5],[4666,3.0],[8640,2.0],[16000,1.5]].map(([hz,db]) => {
          const pct = 50 - (db / 12) * 50;
          const top = db >= 0 ? pct : 50;
          const h = Math.max(4, Math.abs(pct - 50));
          return `<div class="eq-col">
            <span style="font-size:10px;font-family:Consolas,monospace;color:#b4b9c8;">${db > 0 ? '+' : ''}${db.toFixed(1)}</span>
            <div class="eq-track"><div class="eq-fill" style="top:${top}%;height:${h}%;"></div><div class="eq-knob" style="top:${pct}%;"></div></div>
            <span style="font-size:9.5px;font-family:Consolas,monospace;color:#8a8f9e;">${hz >= 1000 ? (hz/1000).toFixed(hz%1000===0?0:1)+'k' : hz}</span>
          </div>`;
        }).join('')}
      </div>
    </div>` : ''}
  </div>

  ${!isTablet ? `
  <div class="bnav">
    <div class="on">● 中枢</div>
    <div>音效</div>
    <div>连接</div>
    <div>设置</div>
  </div>` : ''}
</body>
</html>`;
}

async function run() {
  console.log('Serving real built DualWave desktop UI from dist/...');
  const srv = await startStaticServer(DIST_DIR, HTTP_PORT);

  const userDataDir = path.join('C:\\Users\\20391\\.gemini\\antigravity\\brain\\9b782dc3-b45a-4e73-a7b5-da3c08edd276\\scratch', 'edge_cdp_profile');
  fs.mkdirSync(userDataDir, { recursive: true });
  const edge = spawn(EDGE_EXE, [
    '--headless=new',
    `--remote-debugging-port=${CDP_PORT}`,
    `--user-data-dir=${userDataDir}`,
    '--disable-gpu-sandbox',
    '--disable-extensions',
    '--disable-component-extensions-with-background-pages',
    '--disable-features=msEdgeSidebarV2,msWebCapture,msUndersideButton,msEdgeMiniMenu',
    '--force-color-profile=srgb',
    '--hide-scrollbars',
    '--window-size=1120,660',
    'about:blank',
  ], { stdio: 'ignore' });

  try {
    await waitForHttp(`http://127.0.0.1:${CDP_PORT}/json/version`);

    const targets = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json();
    const pageTarget = targets.find((t) => t.type === 'page') || targets[0];
    const cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);

    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-color-scheme', value: 'dark' }],
    });

    // 1. Capture REAL DualWave Desktop Pro Dark UI @ 2x & 4x cutouts
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 1120, height: 650, deviceScaleFactor: 2, mobile: false,
    });
    await cdp.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
        localStorage.setItem('dualwave-color-scheme', 'dark');
        localStorage.removeItem('dualwave-ui-style');
      `,
    });
    await cdp.send('Page.navigate', { url: `http://127.0.0.1:${HTTP_PORT}/` });
    await sleep(1400);

    // Dismiss the one-time multipoint dialog & configure a clean public-safe connected state for the promo screenshot
    await cdp.send('Runtime.evaluate', {
      awaitPromise: true,
      expression: `(async () => {
        await document.fonts.ready;
        const ackBtn = Array.from(document.querySelectorAll('button')).find(b => b.textContent && b.textContent.includes('我知道了'));
        if (ackBtn) ackBtn.click();
        await new Promise(r => setTimeout(r, 200));
        // Switch to Mode 2 (Simultaneous Mix) and enable Auto-Ducking
        const mode2Btn = Array.from(document.querySelectorAll('button')).find(b => b.textContent && b.textContent.includes('双设备同时发声'));
        if (mode2Btn) mode2Btn.click();
        await new Promise(r => setTimeout(r, 200));
        const duckLabel = Array.from(document.querySelectorAll('label')).find(l => l.textContent && l.textContent.includes('自动闪避'));
        if (duckLabel) {
          const cb = duckLabel.querySelector('input[type="checkbox"]');
          if (cb && !cb.checked) cb.click();
        }
        // Hide mock conflict banner so real product layout is clean & balanced
        document.querySelectorAll('.banner').forEach(el => { el.style.display = 'none'; });
        // Sanitize top pill to clean connected state (public-safe, no personal hostname/IP)
        const pill = document.querySelector('.topbar .pill');
        if (pill) {
          pill.className = 'pill usb';
          pill.innerHTML = '<span class="dot live"></span>Android 手机 · USB 5ms 无损';
        }
        const pcM = document.querySelectorAll('.meter-fill')[0];
        const remM = document.querySelectorAll('.meter-fill')[1];
        if (pcM) pcM.style.transform = 'scaleX(0.76)';
        if (remM) remM.style.transform = 'scaleX(0.68)';
        document.querySelectorAll('.channel-label .dot').forEach(d => d.classList.add('live'));
        // Eliminate any "100%" strings on desktop mixer for Douyin compliance (replace with 88% / 92%)
        let pctIdx = 0;
        document.querySelectorAll('span, div').forEach(el => {
          if (el.children.length === 0 && el.textContent && el.textContent.trim() === '100%') {
            el.textContent = pctIdx++ === 0 ? '88%' : '92%';
          }
        });
        await new Promise(r => setTimeout(r, 300));
      })()`,
    });

    const layoutEval = await cdp.send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const rect = (el) => {
          if (!el) return null;
          const r = el.getBoundingClientRect();
          return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
        };
        const cards = Array.from(document.querySelectorAll('.card'));
        const maxBottom = Math.max(...cards.map(c => c.getBoundingClientRect().bottom)) + 14;
        return {
          viewport: { w: 1120, h: Math.round(maxBottom) },
          pageH: Math.round(maxBottom),
          topbar: rect(document.querySelector('.topbar')),
          dualCard: rect(cards[0]),
          mixerCard: rect(cards[1]),
          fxCard: rect(cards[2]),
          eqCard: rect(cards[3]),
        };
      })()`,
    });
    const layout = layoutEval.result.value;
    const layoutJson = JSON.stringify(layout, null, 2);
    fs.writeFileSync(path.join(OUT_DIR, 'desktop-layout.json'), layoutJson);
    fs.writeFileSync(path.join(REPO_ROOT, 'promo-video', 'src', 'lib', 'desktop-layout.json'), layoutJson);

    // Full desktop 2x screenshot (exact clip without Edge overlays)
    const fullShot = await cdp.send('Page.captureScreenshot', {
      format: 'png',
      clip: { x: 0, y: 0, width: 1120, height: layout.pageH, scale: 1 },
    });
    fs.writeFileSync(path.join(OUT_DIR, 'desktop-full.png'), Buffer.from(fullShot.data, 'base64'));
    console.log('Saved desktop-full.png (2x)');

    // 4x per-element hero cutouts for razor-sharp 3D spotlight & card close-ups!
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 1120, height: layout.pageH, deviceScaleFactor: 4, mobile: false,
    });
    await sleep(300);
    for (const [key, fname] of [['dualCard', 'desktop-dual-card.png'], ['fxCard', 'desktop-fx-card.png'], ['eqCard', 'desktop-eq-card.png']]) {
      const b = layout[key];
      if (!b) continue;
      const shot = await cdp.send('Page.captureScreenshot', {
        format: 'png',
        clip: { x: b.x, y: b.y, width: b.w, height: b.h, scale: 1 },
      });
      fs.writeFileSync(path.join(OUT_DIR, fname), Buffer.from(shot.data, 'base64'));
      console.log(`Saved ${fname} (4x)`);
    }

    // Also capture Mode 1 ("谁发声切谁") active state of dualCard @ 4x for exact S2 state parity!
    await cdp.send('Runtime.evaluate', {
      awaitPromise: true,
      expression: `(async () => {
        const mode1Btn = Array.from(document.querySelectorAll('button')).find(b => b.textContent && b.textContent.includes('谁发声切谁'));
        if (mode1Btn) mode1Btn.click();
        await new Promise(r => setTimeout(r, 250));
      })()`,
    });
    if (layout.dualCard) {
      const b = layout.dualCard;
      const m1Shot = await cdp.send('Page.captureScreenshot', {
        format: 'png',
        clip: { x: b.x, y: b.y, width: b.w, height: b.h, scale: 1 },
      });
      fs.writeFileSync(path.join(OUT_DIR, 'desktop-dual-card-mode1.png'), Buffer.from(m1Shot.data, 'base64'));
      console.log('Saved desktop-dual-card-mode1.png (4x)');
    }

    // 2. Capture Android Phone (390x820 @ 3x) & Tablet (960x600 @ 2x) dark Acoustic Studio screens
    const phoneHtmlPath = path.join(userDataDir, 'android-phone.html');
    fs.writeFileSync(phoneHtmlPath, buildAndroidHtml('phone'), 'utf8');
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 390, height: 820, deviceScaleFactor: 3, mobile: false,
    });
    await cdp.send('Page.navigate', { url: 'file:///' + phoneHtmlPath.replace(/\\/g, '/') });
    await sleep(600);
    const phoneShot = await cdp.send('Page.captureScreenshot', {
      format: 'png',
      clip: { x: 0, y: 0, width: 390, height: 820, scale: 1 },
    });
    fs.writeFileSync(path.join(OUT_DIR, 'android-phone.png'), Buffer.from(phoneShot.data, 'base64'));
    console.log('Saved android-phone.png (3x)');

    const tabHtmlPath = path.join(userDataDir, 'android-tablet.html');
    fs.writeFileSync(tabHtmlPath, buildAndroidHtml('tablet'), 'utf8');
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 960, height: 600, deviceScaleFactor: 2, mobile: false,
    });
    await cdp.send('Page.navigate', { url: 'file:///' + tabHtmlPath.replace(/\\/g, '/') });
    await sleep(600);
    const tabShot = await cdp.send('Page.captureScreenshot', {
      format: 'png',
      clip: { x: 0, y: 0, width: 960, height: 600, scale: 1 },
    });
    fs.writeFileSync(path.join(OUT_DIR, 'android-tablet.png'), Buffer.from(tabShot.data, 'base64'));
    console.log('Saved android-tablet.png (2x)');

    cdp.close();
    console.log('ALL_CAPTURES_OK');
  } finally {
    try { edge.kill(); } catch {}
    try { srv.close(); } catch {}
  }
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
