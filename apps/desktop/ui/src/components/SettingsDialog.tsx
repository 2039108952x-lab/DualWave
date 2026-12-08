import { useEffect, useRef, useState } from "react";
import type {
  AppPreferences,
  AppSnapshot,
  CloseAction,
  ColorSchemePref,
  UiStylePref,
} from "../types";

type SettingsTab = "general" | "appearance" | "audio" | "extensions";

interface SettingsDialogProps {
  open: boolean;
  snapshot: AppSnapshot;
  installingVirtual: boolean;
  onClose: () => void;
  onUpdatePreferences: (next: AppPreferences) => Promise<void>;
  onTogglePreferVirtual: (prefer: boolean) => Promise<void>;
  onSelectVirtualDevice: (deviceId: string | null) => Promise<void>;
  onInstallVirtualSpeaker: () => Promise<void>;
  onUninstallVirtualSpeaker: () => Promise<void>;
  onRescanAudioDevices: () => Promise<void>;
  onToggleTrueBypass: (bypass: boolean) => Promise<void>;
}

export function SettingsDialog({
  open,
  snapshot,
  installingVirtual,
  onClose,
  onUpdatePreferences,
  onTogglePreferVirtual,
  onSelectVirtualDevice,
  onInstallVirtualSpeaker,
  onUninstallVirtualSpeaker,
  onRescanAudioDevices,
  onToggleTrueBypass,
}: SettingsDialogProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [tab, setTab] = useState<SettingsTab>("general");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (open && !dlg.open) {
      dlg.showModal();
    } else if (!open && dlg.open) {
      dlg.close();
    }
  }, [open]);

  // Light-dismiss fallback when <dialog closedby="any"> is absent
  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg || "closedBy" in HTMLDialogElement.prototype) return;
    let pressedOutside = false;
    const isOutside = (e: PointerEvent) => {
      const r = dlg.getBoundingClientRect();
      return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    };
    const onDown = (e: PointerEvent) => {
      pressedOutside = isOutside(e);
    };
    const onUp = (e: PointerEvent) => {
      if (pressedOutside && isOutside(e)) dlg.close();
    };
    dlg.addEventListener("pointerdown", onDown);
    dlg.addEventListener("pointerup", onUp);
    return () => {
      dlg.removeEventListener("pointerdown", onDown);
      dlg.removeEventListener("pointerup", onUp);
    };
  }, []);

  const prefs = snapshot.preferences;

  const patchPrefs = async (patch: Partial<AppPreferences>) => {
    setErrorMsg(null);
    try {
      await onUpdatePreferences({ ...prefs, ...patch });
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="dw-dialog settings-dialog"
      aria-labelledby="settings-dialog-title"
      {...({ closedby: "any" } as Record<string, string>)}
      onClose={onClose}
    >
      <div className="dialog-body">
        <div className="row-between">
          <h1 id="settings-dialog-title" style={{ margin: 0, fontSize: 16 }}>
            设置
          </h1>
          <form method="dialog">
            <button type="submit" className="btn" autoFocus>
              完成
            </button>
          </form>
        </div>

        {errorMsg && <div className="banner error">{errorMsg}</div>}

        <div className="settings-layout">
          <nav className="settings-nav" aria-label="设置分类">
            <button
              type="button"
              className={tab === "general" ? "active" : ""}
              onClick={() => setTab("general")}
            >
              常规与启动
            </button>
            <button
              type="button"
              className={tab === "appearance" ? "active" : ""}
              onClick={() => setTab("appearance")}
            >
              外观与 UI 风格
            </button>
            <button
              type="button"
              className={tab === "audio" ? "active" : ""}
              onClick={() => setTab("audio")}
            >
              音频与快捷键
            </button>
            <button
              type="button"
              className={tab === "extensions" ? "active" : ""}
              onClick={() => setTab("extensions")}
            >
              更多与扩展（预留）
            </button>
          </nav>

          <div className="settings-pane">
            {tab === "general" && (
              <>
                <div className="setting-group">
                  <div className="card-title">启动行为</div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>开机自动启动 DualWave</strong>
                      <span className="muted">
                        写入当前用户 Windows 启动项（HKCU\...\Run），无需管理员权限
                      </span>
                    </div>
                    <input
                      type="checkbox"
                      aria-label="开机自动启动 DualWave"
                      checked={prefs.autostart_enabled}
                      onChange={(e) => patchPrefs({ autostart_enabled: e.target.checked })}
                    />
                  </div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>开机自启时静默最小化到托盘</strong>
                      <span className="muted">
                        随系统启动时不弹出主窗口，直接在后台接管双模音频
                      </span>
                    </div>
                    <input
                      type="checkbox"
                      aria-label="开机自启时静默最小化到托盘"
                      checked={prefs.start_minimized}
                      onChange={(e) => patchPrefs({ start_minimized: e.target.checked })}
                    />
                  </div>
                </div>

                <div className="setting-group">
                  <div
                    className="card-title"
                    style={{
                      fontSize: 14,
                      color: "var(--text-primary)",
                      textTransform: "none",
                      letterSpacing: 0,
                    }}
                  >
                    点击关闭按钮后：
                  </div>
                  <div className="radio-row" role="radiogroup" aria-label="点击关闭按钮后">
                    <label className="radio-option">
                      <input
                        type="radio"
                        name="pref-close-action"
                        value="minimize_to_tray"
                        checked={prefs.close_action === "minimize_to_tray"}
                        onChange={() =>
                          patchPrefs({ close_action: "minimize_to_tray" as CloseAction })
                        }
                      />
                      <span>最小化到系统托盘</span>
                    </label>
                    <label className="radio-option">
                      <input
                        type="radio"
                        name="pref-close-action"
                        value="exit_app"
                        checked={prefs.close_action === "exit_app"}
                        onChange={() => patchPrefs({ close_action: "exit_app" as CloseAction })}
                      />
                      <span>退出应用</span>
                    </label>
                  </div>
                  <label className="check-option muted" style={{ marginTop: 2 }}>
                    <input
                      type="checkbox"
                      checked={prefs.remember_close_choice}
                      onChange={(e) => patchPrefs({ remember_close_choice: e.target.checked })}
                    />
                    <span>记住我的选择（不勾选时，每次点右上角 × 都会弹窗询问）</span>
                  </label>
                </div>
              </>
            )}

            {tab === "appearance" && (
              <>
                <div className="setting-group">
                  <div className="card-title">颜色主题</div>
                  <div
                    className="segmented"
                    style={{ gridTemplateColumns: "repeat(3, 1fr)" }}
                    role="group"
                    aria-label="颜色主题"
                  >
                    {(
                      [
                        ["system", "跟随系统"],
                        ["dark", "深色模式"],
                        ["light", "浅色模式"],
                      ] as [ColorSchemePref, string][]
                    ).map(([val, label]) => (
                      <button
                        key={val}
                        type="button"
                        className={prefs.color_scheme === val ? "selected dsp-accent" : ""}
                        onClick={() => patchPrefs({ color_scheme: val })}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="setting-group">
                  <div className="card-title">UI 风格预设（默认保持当前「声学工作室」不变）</div>
                  <div className="style-cards">
                    {(
                      [
                        [
                          "acoustic_studio",
                          "声学工作室（默认）",
                          "当前经典深邃炭灰 + 绯红精密仪器风",
                          ["#18181c", "#e63462", "#00b8e6"],
                        ],
                        [
                          "minimal_glass",
                          "极简柔雾",
                          "温和圆角 + 冷静钢蓝/青绿低疲劳配色",
                          ["#1a1f28", "#3b82f6", "#2dd4bf"],
                        ],
                        [
                          "cyber_console",
                          "硬核控制台",
                          "紧凑锐角 + 翡翠绿/琥珀示波器质感",
                          ["#111513", "#10b981", "#f59e0b"],
                        ],
                      ] as [UiStylePref, string, string, string[]][]
                    ).map(([id, title, desc, swatches]) => (
                      <button
                        key={id}
                        type="button"
                        className={`style-card ${prefs.ui_style === id ? "selected" : ""}`}
                        onClick={() => patchPrefs({ ui_style: id })}
                      >
                        <div className="style-swatches">
                          {swatches.map((hex) => (
                            <span key={hex} className="swatch" style={{ background: hex }} />
                          ))}
                        </div>
                        <strong>{title}</strong>
                        <span className="muted">{desc}</span>
                      </button>
                    ))}
                  </div>
                </div>

                <div className="setting-group">
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>默认以 Lite 紧凑条启动</strong>
                      <span className="muted">打开主窗口时默认收起下方 Pro 调音室，保持小窗常驻</span>
                    </div>
                    <input
                      type="checkbox"
                      aria-label="默认以 Lite 紧凑条启动"
                      checked={prefs.default_lite_view}
                      onChange={(e) => patchPrefs({ default_lite_view: e.target.checked })}
                    />
                  </div>
                </div>
              </>
            )}

            {tab === "audio" && (
              <>
                <div className="setting-group">
                  <div className="card-title">全局快捷键</div>
                  <div className="row-between">
                    <span>切换模式一（独占）⇄ 模式二（同时发声）</span>
                    <span className="tabular muted">Ctrl + Alt + M</span>
                  </div>
                  <div className="row-between">
                    <span>快速开关 FxSound 内置 DSP 音效</span>
                    <span className="tabular muted">Ctrl + Alt + E</span>
                  </div>
                  <div className="row-between">
                    <span>模式一下强制切换当前独占设备</span>
                    <span className="tabular muted">Ctrl + Alt + S</span>
                  </div>
                </div>

                <div className="setting-group">
                  <div className="row-between">
                    <div className="card-title">虚拟扬声器调度（类 FxSound 自动锁定）</div>
                    <span className={`pill ${snapshot.audio_status.virtual_locked ? "usb" : ""}`}>
                      {snapshot.audio_status.virtual_locked ? "🔒 已自动锁定" : "未锁定"}
                    </span>
                  </div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>打开软件自动锁定虚拟扬声器</strong>
                      <span className="muted">
                        启动后自动将 Windows 默认输出锁到虚拟扬声器（传手机时电脑物理外放 0 dB 静音），退出软件自动恢复原扬声器
                      </span>
                    </div>
                    <input
                      type="checkbox"
                      aria-label="打开软件自动锁定虚拟扬声器"
                      checked={snapshot.prefer_virtual}
                      onChange={(e) => onTogglePreferVirtual(e.target.checked)}
                    />
                  </div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>优先锁定的虚拟扬声器</strong>
                      <span className="muted">
                        默认自动锁定内置 DualWave 虚拟扬声器（完全独立，不依赖也不占用 Steam / Sunshine）
                      </span>
                    </div>
                    <select
                      aria-label="优先锁定的虚拟扬声器"
                      className="field"
                      style={{ maxWidth: 220 }}
                      value={snapshot.preferred_virtual_device_id ?? ""}
                      onChange={(e) => onSelectVirtualDevice(e.target.value || null)}
                    >
                      <option value="">自动选择最优（推荐）</option>
                      {snapshot.devices
                        .filter((d) => d.virtual_kind !== null)
                        .map((d) => (
                          <option key={d.id} value={d.id}>
                            {d.friendly_name}
                          </option>
                        ))}
                    </select>
                  </div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>内置 DualWave 虚拟扬声器驱动（WHQL 正式签名 · 免联网免重启）</strong>
                      <span className="muted">
                        首次打开已自动为您新增并锁定；如需重装或彻底移除可在此一键操作，100% 兼容 Win11 安全启动
                      </span>
                    </div>
                    <div className="row" style={{ gap: 6, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="btn"
                        disabled={installingVirtual}
                        onClick={onRescanAudioDevices}
                      >
                        刷新
                      </button>
                      <button
                        type="button"
                        className="btn"
                        disabled={installingVirtual}
                        onClick={onUninstallVirtualSpeaker}
                      >
                        卸载
                      </button>
                      <button
                        type="button"
                        className="btn primary"
                        disabled={installingVirtual}
                        onClick={onInstallVirtualSpeaker}
                      >
                        {installingVirtual ? "处理中…" : "安装 / 修复"}
                      </button>
                    </div>
                  </div>
                  <div className="setting-row">
                    <div className="setting-label">
                      <strong>关闭 DSP 电源时 0 延迟纯真 Bypass</strong>
                      <span className="muted">
                        彻底跳过 Maximizer，消除 −0.3 dB / 0.75 ms 延迟
                      </span>
                    </div>
                    <input
                      type="checkbox"
                      aria-label="关闭 DSP 电源时 0 延迟纯真 Bypass"
                      checked={snapshot.dsp.true_bypass_when_off}
                      onChange={(e) => onToggleTrueBypass(e.target.checked)}
                    />
                  </div>
                </div>
              </>
            )}

            {tab === "extensions" && (
              <>
                <div className="setting-group">
                  <div className="card-title">版本信息</div>
                  <div className="row-between">
                    <strong>DualWave · 虚拟双模耳机中枢</strong>
                    <span className="tabular muted">v1.2.0 · 终版 (AGPL-3.0)</span>
                  </div>
                  <span className="muted">
                    内置 1:1 FxSound DSP 引擎 · X25519 + ChaCha20-Poly1305 局域网/USB 加密无损音频通道
                  </span>
                </div>
                <div className="reserved-slot">
                  <strong>可扩展选项预留区</strong>
                  <span className="muted">
                    配置文件已内置 <code>preferences.json → extensions</code>{" "}
                    键值扩展槽与模块化设置框架，后续可直接无痛加入：
                  </span>
                  <ul
                    className="muted"
                    style={{ margin: "4px 0 0 18px", padding: 0, lineHeight: 1.7 }}
                  >
                    <li>启动后自动静默重连上次已信任的手机 / USB 设备</li>
                    <li>自定义全局快捷键录制（覆盖默认 Ctrl+Alt+M/E/S）</li>
                    <li>应用级排除列表 / 游戏全屏自动切入电竞 5ms 档位</li>
                    <li>二期跨设备麦克风（手机耳机给 PC 当虚拟麦）开关与降噪</li>
                    <li>网络端口自定义与自动更新通道</li>
                  </ul>
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </dialog>
  );
}
