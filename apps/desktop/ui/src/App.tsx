import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { CloseConfirmDialog } from "./components/CloseConfirmDialog";
import { MultipointNoticeDialog } from "./components/MultipointNoticeDialog";
import { PairingDialog } from "./components/PairingDialog";
import { FreqInput, NumericBadge, PrecisionSlider } from "./components/PrecisionControls";
import { SettingsDialog } from "./components/SettingsDialog";
import { SpectrumCanvas } from "./components/SpectrumCanvas";
import type {
  AppPreferences,
  AppSnapshot,
  ArbitrationPolicy,
  CloseAction,
  ColorSchemePref,
  DspSettings,
  EqBandCount,
  LatencyTier,
  TelemetryTick,
  UiStylePref,
} from "./types";

const BAND_FREQS_MAP: Record<EqBandCount, number[]> = {
  Bands5: [62.5, 250, 1000, 4000, 16000],
  Bands10: [62.5, 115.734, 214.311, 396.85, 734.867, 1360.79, 2519.84, 4666.12, 8640.48, 16000],
  Bands15: [25, 40, 63, 100, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300, 10000, 16000],
  Bands20: [
    20, 31.5, 40, 63, 80, 125, 160, 250, 315, 500, 630, 1000, 1250, 2000, 2500, 4000, 5000, 8000,
    10000, 16000,
  ],
  Bands31: [
    20, 25, 31.5, 40, 50, 63, 80, 100, 125, 160, 200, 250, 315, 400, 500, 630, 800, 1000, 1250,
    1600, 2000, 2500, 3150, 4000, 5000, 6300, 8000, 10000, 12500, 16000, 20000,
  ],
};

function dbToMeterScale(db: number): number {
  if (db <= -70) return 0;
  return Math.max(0, Math.min(1, (db + 70) / 70));
}

function formatFreq(hz: number): string {
  return hz >= 1000 ? `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 1)}k` : `${Math.round(hz)}`;
}

function applyAppearanceDom(colorScheme: ColorSchemePref, uiStyle: UiStylePref) {
  const metaContent = colorScheme === "system" ? "light dark" : colorScheme;
  const meta = document.querySelector('meta[name="color-scheme"]');
  if (meta) meta.setAttribute("content", metaContent);
  if (uiStyle === "acoustic_studio") {
    delete document.documentElement.dataset.uiStyle;
  } else {
    document.documentElement.dataset.uiStyle = uiStyle;
  }
  try {
    if (colorScheme === "system") localStorage.removeItem("dualwave-color-scheme");
    else localStorage.setItem("dualwave-color-scheme", colorScheme);

    if (uiStyle === "acoustic_studio") localStorage.removeItem("dualwave-ui-style");
    else localStorage.setItem("dualwave-ui-style", uiStyle);
  } catch {}
}

export function App() {
  const [snap, setSnap] = useState<AppSnapshot | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [liteView, setLiteView] = useState<boolean>(false);
  const [flipEqControls, setFlipEqControls] = useState<boolean>(false);
  const [pairOpen, setPairOpen] = useState<boolean>(false);
  const [settingsOpen, setSettingsOpen] = useState<boolean>(false);
  const [closeConfirmOpen, setCloseConfirmOpen] = useState<boolean>(false);
  const [installingVirtual, setInstallingVirtual] = useState<boolean>(false);
  const initializedViewRef = useRef<boolean>(false);

  const bandsRef = useRef<number[]>(new Array(10).fill(0));
  const pcMeterRef = useRef<HTMLDivElement | null>(null);
  const remoteMeterRef = useRef<HTMLDivElement | null>(null);
  const pcDotRef = useRef<HTMLSpanElement | null>(null);
  const remoteDotRef = useRef<HTMLSpanElement | null>(null);
  const lastDiscreteRef = useRef<string>("");
  const lastRemoteSyncRevRef = useRef<number>(-1);
  const remoteSyncPendingRef = useRef<boolean>(false);
  const lastPeerIdRef = useRef<number | null>(null);
  const volDraggingRef = useRef<boolean>(false);
  const arbDraggingRef = useRef<boolean>(false);
  const [modeSyncFlash, setModeSyncFlash] = useState<boolean>(false);
  const [volSyncFlash, setVolSyncFlash] = useState<boolean>(false);
  const modeFlashTimerRef = useRef<number | null>(null);
  const volFlashTimerRef = useRef<number | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetryTick | null>(null);

  // Trailing 28ms throttlers for ultra-fast zero-COM-enumeration live IPC during slider drags
  const dspPendingRef = useRef<DspSettings | null>(null);
  const dspTimerRef = useRef<number | null>(null);
  const volPendingRef = useRef<{ isLocal: boolean; gain: number; muted: boolean } | null>(null);
  const volTimerRef = useRef<number | null>(null);
  const arbPendingRef = useRef<AppSnapshot["arbiter"] | null>(null);
  const arbTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (dspTimerRef.current !== null) window.clearTimeout(dspTimerRef.current);
      if (volTimerRef.current !== null) window.clearTimeout(volTimerRef.current);
      if (arbTimerRef.current !== null) window.clearTimeout(arbTimerRef.current);
      if (modeFlashTimerRef.current !== null) window.clearTimeout(modeFlashTimerRef.current);
      if (volFlashTimerRef.current !== null) window.clearTimeout(volFlashTimerRef.current);
    };
  }, []);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  }, []);

  const refreshSnapshot = useCallback(async () => {
    try {
      const s = await api.getSnapshot();
      setSnap(s);
      bandsRef.current = s.spectrum;
      applyAppearanceDom(s.preferences.color_scheme, s.preferences.ui_style);
      if (!initializedViewRef.current) {
        initializedViewRef.current = true;
        if (s.preferences.default_lite_view) {
          setLiteView(true);
          api.setViewMode(true).catch(() => {});
        }
      }
      setError(null);
    } catch (err) {
      setError(`初始化音频引擎失败：${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refreshSnapshot();
  }, [refreshSnapshot]);

  // Listen for native window close request when "remember_close_choice" is false
  useEffect(() => {
    let unlistenClose: (() => void) | null = null;
    let unlistenDriver: (() => void) | null = null;
    api
      .onCloseRequested(() => {
        setCloseConfirmOpen(true);
      })
      .then((fn) => {
        unlistenClose = fn;
      })
      .catch(() => {});
    api
      .onDriverNotice((msg) => {
        if (msg) showToast(msg);
        refreshSnapshot();
      })
      .then((fn) => {
        unlistenDriver = fn;
      })
      .catch(() => {});
    return () => {
      if (unlistenClose) unlistenClose();
      if (unlistenDriver) unlistenDriver();
    };
  }, [refreshSnapshot, showToast]);

  // 25fps lightweight telemetry loop: updates spectrum canvas & RMS meter bars directly via refs
  // (0 React re-renders during steady playback/dragging; only triggers state update on discrete changes!)
  useEffect(() => {
    const timer = window.setInterval(async () => {
      try {
        const tick = await api.getTelemetry();
        bandsRef.current = tick.spectrum;

        if (pcMeterRef.current) {
          pcMeterRef.current.style.transform = `scaleX(${dbToMeterScale(tick.local_rms_db)})`;
        }
        if (remoteMeterRef.current) {
          remoteMeterRef.current.style.transform = `scaleX(${dbToMeterScale(tick.remote_rms_db)})`;
        }
        if (pcDotRef.current) {
          pcDotRef.current.classList.toggle("live", tick.local_rms_db > -48);
        }
        if (remoteDotRef.current) {
          remoteDotRef.current.classList.toggle("live", tick.remote_rms_db > -48);
        }

        const discreteKey = `${tick.active_exclusive_device ?? ""}|${tick.active_peer?.peer_device_id ?? ""}|${tick.active_peer?.transport ?? ""}|${tick.fxsound_conflict}|${tick.track}|${tick.virtual_locked}|${tick.virtual_device_name ?? ""}|${tick.mode}|${tick.role}|${tick.dsp_power}|${tick.latency_tier}`;
        const prevPeerId = lastPeerIdRef.current;
        const curPeerId = tick.active_peer?.peer_device_id ?? null;
        if (lastDiscreteRef.current !== "" && prevPeerId === null && curPeerId !== null) {
          showToast(`已连接 ${tick.active_peer?.peer_name ?? "手机"}，已下发电脑端配置基准`);
        }
        lastPeerIdRef.current = curPeerId;

        if (lastRemoteSyncRevRef.current !== -1 && tick.remote_sync_rev !== lastRemoteSyncRevRef.current) {
          remoteSyncPendingRef.current = true;
          const kind = tick.last_sync_kind ?? "";
          if (kind === "volume") {
            setVolSyncFlash(true);
            if (volFlashTimerRef.current !== null) window.clearTimeout(volFlashTimerRef.current);
            volFlashTimerRef.current = window.setTimeout(() => setVolSyncFlash(false), 880);
          } else {
            setModeSyncFlash(true);
            if (modeFlashTimerRef.current !== null) window.clearTimeout(modeFlashTimerRef.current);
            modeFlashTimerRef.current = window.setTimeout(() => setModeSyncFlash(false), 880);
          }
          if (tick.last_sync_note) {
            showToast(tick.last_sync_note);
          }
        }
        lastRemoteSyncRevRef.current = tick.remote_sync_rev;

        // Flush full snapshot ONLY when a remote update occurred and user is not mid-drag
        // (avoids redundant COM device enumeration during local desktop slider drags).
        if (remoteSyncPendingRef.current && !volDraggingRef.current && !arbDraggingRef.current) {
          remoteSyncPendingRef.current = false;
          api
            .getSnapshot()
            .then((fresh) => {
              setSnap((cur) => {
                if (!cur) return fresh;
                return {
                  ...fresh,
                  pc_volume: volDraggingRef.current ? cur.pc_volume : fresh.pc_volume,
                  pc_muted: volDraggingRef.current ? cur.pc_muted : fresh.pc_muted,
                  remote_volume: volDraggingRef.current ? cur.remote_volume : fresh.remote_volume,
                  remote_muted: volDraggingRef.current ? cur.remote_muted : fresh.remote_muted,
                  arbiter: arbDraggingRef.current ? cur.arbiter : fresh.arbiter,
                };
              });
            })
            .catch(() => {});
        }

        if (discreteKey !== lastDiscreteRef.current) {
          const prevKey = lastDiscreteRef.current;
          lastDiscreteRef.current = discreteKey;
          setTelemetry(tick);
          // Sync discrete backend mutations (tray menu, global hotkeys, mobile control sync, virtual lock)
          if (prevKey !== "") {
            setSnap((prev) => {
              if (!prev) return prev;
              const peerChanged =
                prev.active_peer?.peer_device_id !== tick.active_peer?.peer_device_id ||
                prev.active_peer?.transport !== tick.active_peer?.transport;
              const needUpdate =
                peerChanged ||
                prev.arbiter.mode !== tick.mode ||
                prev.audio_status.role !== tick.role ||
                prev.dsp.power !== tick.dsp_power ||
                prev.audio_status.latency_tier !== tick.latency_tier ||
                prev.audio_status.track !== tick.track ||
                prev.audio_status.virtual_locked !== tick.virtual_locked;
              if (!needUpdate) return prev;
              return {
                ...prev,
                active_peer: tick.active_peer,
                arbiter: { ...prev.arbiter, mode: tick.mode },
                dsp: { ...prev.dsp, power: tick.dsp_power },
                audio_status: {
                  ...prev.audio_status,
                  role: tick.role,
                  latency_tier: tick.latency_tier,
                  track: tick.track,
                  virtual_locked: tick.virtual_locked,
                  fxsound_conflict: tick.fxsound_conflict,
                },
              };
            });
          }
        }
      } catch {}
    }, 40);
    return () => window.clearInterval(timer);
  }, [showToast]);

  // Periodic peer & device refresh when pairing dialog is open
  useEffect(() => {
    if (!pairOpen) return;
    const t = window.setInterval(() => refreshSnapshot(), 1500);
    return () => window.clearInterval(t);
  }, [pairOpen, refreshSnapshot]);

  const handleUpdatePreferences = async (next: AppPreferences) => {
    applyAppearanceDom(next.color_scheme, next.ui_style);
    const updated = await api.updatePreferences(next);
    setSnap(updated);
  };

  const handleConfirmClose = async (action: CloseAction, remember: boolean) => {
    setCloseConfirmOpen(false);
    await api.confirmCloseAction(action, remember);
    if (action === "minimize_to_tray") {
      await refreshSnapshot();
    }
  };

  const toggleView = async () => {
    const next = !liteView;
    setLiteView(next);
    await api.setViewMode(next);
  };

  const flushDspLive = useCallback((next: DspSettings, immediate: boolean) => {
    dspPendingRef.current = next;
    if (immediate) {
      if (dspTimerRef.current !== null) {
        window.clearTimeout(dspTimerRef.current);
        dspTimerRef.current = null;
      }
      const payload = dspPendingRef.current;
      dspPendingRef.current = null;
      if (payload) api.setDspSettingsLive(payload).catch(() => {});
      return;
    }
    if (dspTimerRef.current === null) {
      dspTimerRef.current = window.setTimeout(() => {
        dspTimerRef.current = null;
        const payload = dspPendingRef.current;
        dspPendingRef.current = null;
        if (payload) api.setDspSettingsLive(payload).catch(() => {});
      }, 28);
    }
  }, []);

  const updateDspLive = useCallback(
    (patch: Partial<DspSettings> | ((prev: DspSettings) => DspSettings), immediate = false) => {
      setSnap((prev) => {
        if (!prev) return prev;
        const nextDsp = typeof patch === "function" ? patch(prev.dsp) : { ...prev.dsp, ...patch };
        flushDspLive(nextDsp, immediate);
        return { ...prev, dsp: nextDsp };
      });
    },
    [flushDspLive]
  );

  const updateVolumeLive = useCallback(
    (isLocal: boolean, gain: number, muted: boolean, immediate = false) => {
      volDraggingRef.current = !immediate;
      const clamped = Math.max(0, Math.min(1.5, gain));
      setSnap((prev) => {
        if (!prev) return prev;
        return isLocal
          ? { ...prev, pc_volume: clamped, pc_muted: muted }
          : { ...prev, remote_volume: clamped, remote_muted: muted };
      });
      volPendingRef.current = { isLocal, gain: clamped, muted };
      if (immediate) {
        if (volTimerRef.current !== null) {
          window.clearTimeout(volTimerRef.current);
          volTimerRef.current = null;
        }
        const p = volPendingRef.current;
        volPendingRef.current = null;
        if (p) api.setChannelVolumeLive(p.isLocal, p.gain, p.muted).catch(() => {});
        return;
      }
      if (volTimerRef.current === null) {
        volTimerRef.current = window.setTimeout(() => {
          volTimerRef.current = null;
          const p = volPendingRef.current;
          volPendingRef.current = null;
          if (p) api.setChannelVolumeLive(p.isLocal, p.gain, p.muted).catch(() => {});
        }, 28);
      }
    },
    []
  );

  const updateArbiterLive = useCallback(
    (updater: (prev: AppSnapshot["arbiter"]) => AppSnapshot["arbiter"], immediate = false) => {
      arbDraggingRef.current = !immediate;
      setSnap((prev) => {
        if (!prev) return prev;
        const nextArb = updater(prev.arbiter);
        arbPendingRef.current = nextArb;
        if (immediate) {
          if (arbTimerRef.current !== null) {
            window.clearTimeout(arbTimerRef.current);
            arbTimerRef.current = null;
          }
          const payload = arbPendingRef.current;
          arbPendingRef.current = null;
          if (payload) api.setArbiterConfigLive(payload).catch(() => {});
        } else if (arbTimerRef.current === null) {
          arbTimerRef.current = window.setTimeout(() => {
            arbTimerRef.current = null;
            const payload = arbPendingRef.current;
            arbPendingRef.current = null;
            if (payload) api.setArbiterConfigLive(payload).catch(() => {});
          }, 28);
        }
        return { ...prev, arbiter: nextArb };
      });
    },
    []
  );

  const handleBandCountChange = (nextCount: EqBandCount) => {
    updateDspLive((prevDsp) => {
      const freqs = [...BAND_FREQS_MAP[nextCount]];
      const oldGains = prevDsp.band_gains_db;
      const newGains = freqs.map((_, i) => {
        if (oldGains.length === 0) return 0;
        const idx = Math.round((i * (oldGains.length - 1)) / Math.max(1, freqs.length - 1));
        return oldGains[idx] ?? 0;
      });
      return {
        ...prevDsp,
        num_bands: nextCount,
        band_freqs_hz: freqs,
        band_gains_db: newGains,
      };
    }, true);
  };

  const handlePolicySelect = async (value: string) => {
    if (!snap) return;
    let policy: ArbitrationPolicy = "last_active_wins";
    if (value === "first_hold") policy = "first_hold";
    else if (value === "primary_pc") policy = { primary_priority: snap.local_device_id };
    else if (value === "primary_remote" && snap.active_peer) {
      policy = { primary_priority: snap.active_peer.peer_device_id };
    }
    const updated = await api.setArbiterConfig({ ...snap.arbiter, policy });
    setSnap(updated);
  };

  const handleSavePreset = async () => {
    const name = window.prompt("保存当前调音为自定义预设，请输入名称：");
    if (!name || !name.trim()) return;
    try {
      const updated = await api.saveCustomPreset(name.trim());
      setSnap(updated);
      showToast(`已保存预设「${name.trim()}」`);
    } catch (e) {
      showToast(`保存失败：${String(e)}`);
    }
  };

  const handleImportFxSound = async () => {
    try {
      const res = await api.importInstalledFxSoundPresets();
      setSnap(res.snapshot);
      showToast(
        res.count > 0
          ? `已从本机 FxSound 导入 ${res.count} 套 .fac 官方预设`
          : "未在本机目录发现新的 .fac 预设"
      );
    } catch (e) {
      showToast(`导入失败：${String(e)}`);
    }
  };

  const handleInstallVirtualSpeaker = async () => {
    if (installingVirtual) return;
    setInstallingVirtual(true);
    showToast("正在自动新增内置 WHQL「DualWave 虚拟扬声器」，请在系统弹窗点「是」…");
    try {
      const res = await api.installVirtualSpeaker();
      setSnap(res.snapshot);
      showToast(res.message);
    } catch (err) {
      showToast(String(err));
    } finally {
      setInstallingVirtual(false);
    }
  };

  const handleUninstallVirtualSpeaker = async () => {
    if (installingVirtual) return;
    setInstallingVirtual(true);
    try {
      const res = await api.uninstallVirtualSpeaker();
      setSnap(res.snapshot);
      showToast(res.message);
    } catch (err) {
      showToast(String(err));
    } finally {
      setInstallingVirtual(false);
    }
  };

  if (loading) {
    return (
      <div className="app-shell">
        <div className="card">正在初始化 DualWave 音频中枢与 1:1 FxSound DSP 引擎…</div>
      </div>
    );
  }

  if (!snap) {
    return (
      <div className="app-shell">
        <div className="banner error">
          <span>{error ?? "无法读取后端状态"}</span>
          <button type="button" className="btn" onClick={refreshSnapshot}>
            重试
          </button>
        </div>
      </div>
    );
  }

  const localRms = telemetry?.local_rms_db ?? snap.audio_status.local_rms_db;
  const remoteRms = telemetry?.remote_rms_db ?? snap.audio_status.remote_rms_db;
  const activeDev = telemetry?.active_exclusive_device ?? snap.audio_status.active_exclusive_device;
  const activePeer = telemetry?.active_peer ?? snap.active_peer;
  const fxsoundConflict = telemetry?.fxsound_conflict ?? snap.audio_status.fxsound_conflict;
  const track = telemetry?.track ?? snap.audio_status.track;
  const virtualLocked = telemetry?.virtual_locked ?? snap.audio_status.virtual_locked;
  const lockedVirtualName =
    telemetry?.virtual_device_name ?? snap.audio_status.virtual_device?.friendly_name ?? null;
  const hasBuiltInVirtual = snap.devices.some((d) => d.virtual_kind !== null);
  const shortVirtualName = lockedVirtualName
    ? lockedVirtualName
        .replace(/^DualWave 虚拟扬声器.*$/, "DualWave 虚拟扬声器")
        .replace(/^FxSound Speakers.*$/i, "DualWave 虚拟扬声器")
    : "DualWave 虚拟扬声器";

  const realDevices = snap.devices.filter((d) => d.virtual_kind === null);
  const policyValue =
    snap.arbiter.policy === "last_active_wins"
      ? "last_active_wins"
      : snap.arbiter.policy === "first_hold"
        ? "first_hold"
        : snap.arbiter.policy.primary_priority === snap.local_device_id
          ? "primary_pc"
          : "primary_remote";

  const currentRealId = snap.audio_status.target_real_device?.id ?? "";
  const boundPreset = currentRealId ? snap.headphone_bindings[currentRealId] : undefined;

  return (
    <div className={`app-shell ${liteView ? "lite" : ""}`}>
      {/* Top Bar */}
      <header className="topbar">
        <div className="brand-group">
          <button
            type="button"
            className={`power-btn ${snap.dsp.power ? "on" : ""}`}
            aria-pressed={snap.dsp.power}
            title={snap.dsp.power ? "关闭 DSP 音效" : "开启 DSP 音效"}
            onClick={async () => setSnap(await api.setPower(!snap.dsp.power))}
          >
            ⏻
          </button>
          <div className="brand-title">
            <span className="brand-name">DualWave</span>
            <span className="brand-sub">
              {virtualLocked
                ? snap.audio_status.role === "source"
                  ? "虚拟扬声器已自动锁定 · 电脑物理外放静音，仅无损发往手机耳机"
                  : "虚拟扬声器已自动锁定（PC+安卓全局 1:1 FxSound DSP · 退出自动恢复）"
                : "免驱会话控音模式（开启虚拟扬声器锁定可防电脑外放漏音）"}
            </span>
          </div>
        </div>

        <div className="topbar-actions">
          <span
            className={`pill ${virtualLocked ? "usb" : ""}`}
            title={
              virtualLocked
                ? `已自动锁定 Windows 默认输出至：${lockedVirtualName}（退出软件自动恢复原扬声器）`
                : "当前未锁定虚拟扬声器"
            }
          >
            {virtualLocked ? `🔒 ${shortVirtualName}` : "🔓 未锁定虚拟扬声器"}
          </span>

          <span
            className={`pill ${
              activePeer ? (activePeer.transport === "usb_wired" ? "usb" : "connected") : ""
            }`}
          >
            <span
              className={`dot ${
                activePeer ? (activePeer.transport === "usb_wired" ? "live" : "link") : ""
              }`}
            />
            {activePeer
              ? `${activePeer.peer_name} · ${
                  activePeer.transport === "usb_wired" ? "USB 有线" : "Wi-Fi LAN"
                }`
              : "未连接手机"}
          </span>

          <button type="button" className="btn primary" onClick={() => setPairOpen(true)}>
            {activePeer ? "连接管理" : "配对 / USB"}
          </button>

          <button type="button" className="btn" onClick={toggleView}>
            {liteView ? "展开 Pro 调音室" : "收起 Lite"}
          </button>

          <button type="button" className="btn" onClick={() => setSettingsOpen(true)}>
            ⚙ 设置
          </button>
        </div>
      </header>

      {/* Alerts / Toasts */}
      {toast && <div className="banner">{toast}</div>}
      {snap.audio_status.last_error && (
        <div className="banner error">音频通道提醒：{snap.audio_status.last_error}</div>
      )}
      {fxsoundConflict && track !== "virtual_full" && snap.audio_status.role === "hub" && (
        <div className="banner">
          <span>
            检测到原版 <strong>FxSound.exe</strong> 正在运行，当前自动使用免驱模式避免冲突；退出原版 FxSound 后即可一键接管虚拟声卡启用完整全局 DSP。
          </span>
          <button
            type="button"
            className="btn"
            onClick={async () => setSnap(await api.setPreferVirtual(true))}
          >
            重新检测
          </button>
        </div>
      )}

      {/* Dual-Mode & Device Routing Deck */}
      <section className="dual-deck">
        {/* Card 1: Dual Mode & Role */}
        <div className={`card${modeSyncFlash ? " sync-flash" : ""}`}>
          <div className="card-header">
            <div className="card-title-group">
              <span className="card-title">双模切换与中枢角色</span>
              <span
                className={`sync-pill${activePeer ? " synced" : ""}`}
                title={
                  activePeer
                    ? "已与手机端实时双向同步（建连时以电脑端为准对齐）"
                    : "未连接手机，当前修改仅保存在本机"
                }
              >
                <span className="sync-dot" />
                {activePeer ? "已同步" : "本地"}
              </span>
            </div>
            <select
              aria-label="延迟档位"
              className="field tier-select"
              value={snap.audio_status.latency_tier}
              onChange={async (e) =>
                setSnap(await api.setLatencyTier(e.target.value as LatencyTier))
              }
            >
              <option value="esports_low_latency">电竞 5ms · 16-bit 无损</option>
              <option value="balanced">均衡 5ms · 无损抗抖动</option>
              <option value="hi_fi">母带 4ms · 24-bit 无损</option>
            </select>
          </div>

          <div className="segmented" role="group" aria-label="双模模式">
            <button
              type="button"
              className={snap.arbiter.mode === "exclusive" ? "selected dsp-accent" : ""}
              onClick={async () => setSnap(await api.setMode("exclusive"))}
            >
              模式一：谁发声切谁（独占）
            </button>
            <button
              type="button"
              className={snap.arbiter.mode === "simultaneous_mix" ? "selected dsp-accent" : ""}
              onClick={async () => setSnap(await api.setMode("simultaneous_mix"))}
            >
              模式二：双设备同时发声
            </button>
          </div>

          <div className="segmented" role="group" aria-label="音频中枢角色">
            <button
              type="button"
              className={snap.audio_status.role === "hub" ? "selected" : ""}
              onClick={async () => setSnap(await api.setRole("hub"))}
            >
              耳机连电脑（PC 做中枢）
            </button>
            <button
              type="button"
              className={snap.audio_status.role === "source" ? "selected" : ""}
              onClick={async () => setSnap(await api.setRole("source"))}
            >
              耳机连手机（PC 发往安卓）
            </button>
          </div>

          {snap.arbiter.mode === "exclusive" ? (
            <div className="row" style={{ flexWrap: "wrap" }}>
              <select
                aria-label="独占抢占策略"
                className="field"
                value={policyValue}
                onChange={(e) => handlePolicySelect(e.target.value)}
              >
                <option value="last_active_wins">后发声抢占 + 防抖（默认）</option>
                <option value="first_hold">先占先得（类 Sony/Bose）</option>
                <option value="primary_pc">电脑主设备优先</option>
                <option value="primary_remote" disabled={!activePeer}>
                  手机主设备优先
                </option>
              </select>

              <div className="row muted" style={{ whiteSpace: "nowrap", gap: 4 }}>
                <span>防抖</span>
                <NumericBadge
                  ariaLabel="防抖时间毫秒"
                  value={snap.arbiter.debounce_ms}
                  min={0}
                  max={2000}
                  step={50}
                  decimals={0}
                  suffix=" ms"
                  onCommit={(ms) =>
                    updateArbiterLive((a) => ({ ...a, debounce_ms: Math.round(ms) }), true)
                  }
                />
              </div>

              <label className="row muted" style={{ cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={snap.arbiter.auto_pause_displaced}
                  onChange={(e) =>
                    updateArbiterLive(
                      (a) => ({ ...a, auto_pause_displaced: e.target.checked }),
                      true
                    )
                  }
                />
                切走时自动暂停原设备
              </label>
            </div>
          ) : (
            <div className="row-between" style={{ flexWrap: "wrap", gap: 6 }}>
              <label className="row muted" style={{ cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={snap.arbiter.ducking.enabled}
                  onChange={(e) =>
                    updateArbiterLive(
                      (a) => ({
                        ...a,
                        ducking: {
                          ...a.ducking,
                          enabled: e.target.checked,
                          trigger_device_id: activePeer?.peer_device_id ?? null,
                        },
                      }),
                      true
                    )
                  }
                />
                手机发声时自动闪避压低 PC 音量
              </label>
              <div className="row" style={{ gap: 6 }}>
                <div style={{ width: 76 }}>
                  <PrecisionSlider
                    ariaLabel="自动闪避目标音量比例"
                    min={10}
                    max={80}
                    step={1}
                    defaultValue={30}
                    value={Math.round(snap.arbiter.ducking.duck_gain * 100)}
                    onChange={(pct) =>
                      updateArbiterLive(
                        (a) => ({
                          ...a,
                          ducking: { ...a.ducking, duck_gain: pct / 100 },
                        }),
                        false
                      )
                    }
                    onCommit={(pct) =>
                      updateArbiterLive(
                        (a) => ({
                          ...a,
                          ducking: { ...a.ducking, duck_gain: pct / 100 },
                        }),
                        true
                      )
                    }
                  />
                </div>
                <span className="muted" style={{ fontSize: 11 }}>
                  闪避至
                </span>
                <NumericBadge
                  ariaLabel="闪避比例百分比"
                  value={Math.round(snap.arbiter.ducking.duck_gain * 100)}
                  min={10}
                  max={80}
                  step={1}
                  decimals={0}
                  suffix="%"
                  onCommit={(pct) =>
                    updateArbiterLive(
                      (a) => ({
                        ...a,
                        ducking: { ...a.ducking, duck_gain: pct / 100 },
                      }),
                      true
                    )
                  }
                />
              </div>
            </div>
          )}
        </div>

        {/* Card 2: Channel Mixers & Real Headphone Output */}
        <div className={`card${volSyncFlash ? " sync-flash" : ""}`}>
          <div className="card-header">
            <div className="card-title-group">
              <span className="card-title">双通道音量与目标耳机</span>
              <span
                className={`sync-pill${activePeer ? " synced" : ""}`}
                title={
                  activePeer
                    ? "双通道音量与静音状态已与手机端实时双向同步"
                    : "未连接手机，当前音量仅保存在本机"
                }
              >
                <span className="sync-dot" />
                {activePeer ? "已同步" : "本地"}
              </span>
            </div>
            <label
              className="row muted"
              style={{ cursor: "pointer", fontSize: 11.5 }}
              title="打开软件自动将 Windows 默认输出锁定到虚拟扬声器，退出软件自动恢复"
            >
              <input
                type="checkbox"
                checked={snap.prefer_virtual}
                onChange={async (e) => setSnap(await api.setPreferVirtual(e.target.checked))}
              />
              自动锁定虚拟扬声器
            </label>
          </div>

          <div
            className={`channel-strip ${
              snap.arbiter.mode === "exclusive" && activeDev === snap.local_device_id
                ? "active-src"
                : ""
            }`}
          >
            <div className="channel-label" title={snap.local_device_name}>
              <span ref={pcDotRef} className={`dot ${localRms > -48 ? "live" : ""}`} />
              PC 本机
            </div>
            <div>
              <PrecisionSlider
                ariaLabel="PC 音量"
                min={0}
                max={150}
                step={1}
                defaultValue={100}
                value={Math.round(snap.pc_volume * 100)}
                onChange={(pct) => updateVolumeLive(true, pct / 100, snap.pc_muted, false)}
                onCommit={(pct) => updateVolumeLive(true, pct / 100, snap.pc_muted, true)}
              />
              <div className="meter-bar">
                <div
                  ref={pcMeterRef}
                  className="meter-fill"
                  style={{ transform: `scaleX(${dbToMeterScale(localRms)})` }}
                />
              </div>
            </div>
            <NumericBadge
              ariaLabel="PC 音量百分比"
              value={Math.round(snap.pc_volume * 100)}
              min={0}
              max={150}
              step={1}
              decimals={0}
              suffix="%"
              onCommit={(pct) => updateVolumeLive(true, pct / 100, snap.pc_muted, true)}
            />
            <div className="row" style={{ gap: 4 }}>
              <button
                type="button"
                className={`btn ${snap.pc_muted ? "active" : ""}`}
                onClick={() => updateVolumeLive(true, snap.pc_volume, !snap.pc_muted, true)}
              >
                {snap.pc_muted ? "已静" : "静音"}
              </button>
              {snap.arbiter.mode === "exclusive" && (
                <button
                  type="button"
                  className="btn"
                  onClick={async () => setSnap(await api.forceActiveDevice(true))}
                >
                  切到此
                </button>
              )}
            </div>
          </div>

          <div
            className={`channel-strip ${
              snap.arbiter.mode === "exclusive" &&
              activePeer &&
              activeDev === activePeer.peer_device_id
                ? "active-src"
                : ""
            }`}
          >
            <div className="channel-label" title={activePeer?.peer_name ?? "安卓设备"}>
              <span ref={remoteDotRef} className={`dot ${remoteRms > -48 ? "live" : ""}`} />
              {activePeer ? activePeer.peer_name : "安卓端"}
            </div>
            <div>
              <PrecisionSlider
                ariaLabel="安卓音量"
                min={0}
                max={150}
                step={1}
                defaultValue={100}
                value={Math.round(snap.remote_volume * 100)}
                onChange={(pct) => updateVolumeLive(false, pct / 100, snap.remote_muted, false)}
                onCommit={(pct) => updateVolumeLive(false, pct / 100, snap.remote_muted, true)}
              />
              <div className="meter-bar">
                <div
                  ref={remoteMeterRef}
                  className="meter-fill"
                  style={{ transform: `scaleX(${dbToMeterScale(remoteRms)})` }}
                />
              </div>
            </div>
            <NumericBadge
              ariaLabel="安卓音量百分比"
              value={Math.round(snap.remote_volume * 100)}
              min={0}
              max={150}
              step={1}
              decimals={0}
              suffix="%"
              onCommit={(pct) => updateVolumeLive(false, pct / 100, snap.remote_muted, true)}
            />
            <div className="row" style={{ gap: 4 }}>
              <button
                type="button"
                className={`btn ${snap.remote_muted ? "active" : ""}`}
                onClick={() => updateVolumeLive(false, snap.remote_volume, !snap.remote_muted, true)}
              >
                {snap.remote_muted ? "已静" : "静音"}
              </button>
              {snap.arbiter.mode === "exclusive" && (
                <button
                  type="button"
                  className="btn"
                  disabled={!activePeer}
                  onClick={async () => setSnap(await api.forceActiveDevice(false))}
                >
                  切到此
                </button>
              )}
            </div>
          </div>

          {snap.audio_status.role === "hub" ? (
            <div className="row">
              <select
                aria-label="目标输出耳机"
                className="field"
                value={currentRealId}
                onChange={async (e) => setSnap(await api.setTargetRealDevice(e.target.value))}
              >
                {realDevices.length === 0 && <option value="">未检测到物理输出设备</option>}
                {realDevices.map((d) => (
                  <option key={d.id} value={d.id}>
                    🎧 {d.friendly_name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="btn"
                title="将当前预设绑定到这副耳机，下次插入自动恢复"
                disabled={!currentRealId}
                onClick={async () => {
                  setSnap(await api.bindPresetToCurrentHeadphone(snap.selected_preset));
                  showToast(`已为当前耳机绑定预设「${snap.selected_preset}」`);
                }}
              >
                {boundPreset === snap.selected_preset ? "已绑耳机" : "绑到耳机"}
              </button>
            </div>
          ) : null}

          <div className={`vs-status-bar ${virtualLocked ? "ok" : "warn"}`}>
            <span className="vs-status-text">
              {virtualLocked ? (
                snap.audio_status.role === "source" ? (
                  <>
                    <strong>🔇 电脑外放已静音</strong> · 已锁定 {shortVirtualName} 专供发往手机
                  </>
                ) : (
                  <>
                    <strong>🔒 已锁定 {shortVirtualName}</strong> · 全局调度与 1:1 DSP 已接管
                  </>
                )
              ) : snap.prefer_virtual ? (
                <>⚠ 尚未新增内置虚拟扬声器，传手机时电脑扬声器也会同时出声</>
              ) : (
                <>⚠ 已关闭虚拟扬声器锁定，传手机时电脑扬声器会同时发声</>
              )}
            </span>
            {!hasBuiltInVirtual ? (
              <button
                type="button"
                className="btn primary"
                style={{ padding: "4px 9px", fontSize: 11.5 }}
                disabled={installingVirtual}
                onClick={handleInstallVirtualSpeaker}
              >
                {installingVirtual ? "新增中…" : "自动新增虚拟扬声器"}
              </button>
            ) : (
              <span className="vs-whql-tag">内置 WHQL</span>
            )}
          </div>
        </div>
      </section>

      {/* Pro Studio Stage: 1:1 FxSound DSP + Spectrum + Multi-Band Parametric EQ */}
      {!liteView && (
        <section className="studio-grid">
          {/* Left Panel: 5 FxSound Effects <-> Flip <-> EQ Controls */}
          <div className="card">
            <div className="card-header">
              <span className="card-title">
                {flipEqControls ? "EQ 进阶控制" : "FxSound 核心音效"}
              </span>
              <button
                type="button"
                className="btn card-header-btn"
                onClick={() => setFlipEqControls((v) => !v)}
              >
                ⇄ {flipEqControls ? "切回音效" : "EQ 控制"}
              </button>
            </div>

            {!flipEqControls ? (
              <>
                {(
                  [
                    ["clarity", "清晰度 Clarity"],
                    ["ambience", "环境空间 Ambience"],
                    ["surround", "环绕声场 Surround"],
                    ["dynamic_boost", "动态增强 Dynamic Boost"],
                    ["bass_boost", "低音增强 Bass Boost"],
                  ] as const
                ).map(([key, label]) => (
                  <div key={key} className="slider-row">
                    <div className="row-between">
                      <span>{label}</span>
                      <NumericBadge
                        ariaLabel={label}
                        value={snap.dsp[key]}
                        min={0}
                        max={10}
                        step={0.1}
                        decimals={1}
                        onCommit={(val) => updateDspLive({ [key]: val }, true)}
                      />
                    </div>
                    <PrecisionSlider
                      ariaLabel={label}
                      min={0}
                      max={10}
                      step={0.1}
                      defaultValue={0}
                      value={snap.dsp[key]}
                      onChange={(val) => updateDspLive({ [key]: val }, false)}
                      onCommit={(val) => updateDspLive({ [key]: val }, true)}
                    />
                  </div>
                ))}
              </>
            ) : (
              <>
                <div className="row-between">
                  <span>EQ 段数</span>
                  <select
                    className="field"
                    style={{ maxWidth: 110 }}
                    value={snap.dsp.num_bands}
                    onChange={(e) => handleBandCountChange(e.target.value as EqBandCount)}
                  >
                    <option value="Bands5">5 段</option>
                    <option value="Bands10">10 段 (默认)</option>
                    <option value="Bands15">15 段 (ISO)</option>
                    <option value="Bands20">20 段 (ISO)</option>
                    <option value="Bands31">31 段 (ISO)</option>
                  </select>
                </div>

                <div className="slider-row">
                  <div className="row-between">
                    <span>主增益 Master Gain</span>
                    <NumericBadge
                      ariaLabel="主增益 dB"
                      value={snap.dsp.master_gain_db}
                      min={-20}
                      max={20}
                      step={0.5}
                      decimals={1}
                      suffix=" dB"
                      signed
                      onCommit={(val) => updateDspLive({ master_gain_db: val }, true)}
                    />
                  </div>
                  <PrecisionSlider
                    ariaLabel="主增益 Master Gain"
                    min={-20}
                    max={20}
                    step={0.5}
                    defaultValue={0}
                    bipolar
                    value={snap.dsp.master_gain_db}
                    onChange={(val) => updateDspLive({ master_gain_db: val }, false)}
                    onCommit={(val) => updateDspLive({ master_gain_db: val }, true)}
                  />
                </div>

                <div className="slider-row">
                  <div className="row-between">
                    <span>自适应音量均衡 Leveling</span>
                    <NumericBadge
                      ariaLabel="自适应音量均衡"
                      value={snap.dsp.volume_leveling}
                      min={0}
                      max={4}
                      step={0.5}
                      decimals={1}
                      onCommit={(val) => updateDspLive({ volume_leveling: val }, true)}
                    />
                  </div>
                  <PrecisionSlider
                    ariaLabel="自适应音量均衡 Leveling"
                    min={0}
                    max={4}
                    step={0.5}
                    defaultValue={0}
                    value={snap.dsp.volume_leveling}
                    onChange={(val) => updateDspLive({ volume_leveling: val }, false)}
                    onCommit={(val) => updateDspLive({ volume_leveling: val }, true)}
                  />
                </div>

                <div className="slider-row">
                  <div className="row-between">
                    <span>滤波器锐度 Filter Q</span>
                    <NumericBadge
                      ariaLabel="滤波器锐度 Filter Q"
                      value={snap.dsp.filter_q}
                      min={1}
                      max={3}
                      step={0.1}
                      decimals={1}
                      suffix="x"
                      onCommit={(val) => updateDspLive({ filter_q: val }, true)}
                    />
                  </div>
                  <PrecisionSlider
                    ariaLabel="滤波器锐度 Filter Q"
                    min={1}
                    max={3}
                    step={0.1}
                    defaultValue={1.0}
                    value={snap.dsp.filter_q}
                    onChange={(val) => updateDspLive({ filter_q: val }, false)}
                    onCommit={(val) => updateDspLive({ filter_q: val }, true)}
                  />
                </div>

                <div className="slider-row">
                  <div className="row-between">
                    <span>声道平衡 Balance</span>
                    <NumericBadge
                      ariaLabel="声道平衡 dB"
                      value={snap.dsp.balance_db}
                      min={-12}
                      max={12}
                      step={0.5}
                      decimals={1}
                      suffix=" dB"
                      signed
                      onCommit={(val) => updateDspLive({ balance_db: val }, true)}
                    />
                  </div>
                  <PrecisionSlider
                    ariaLabel="声道平衡 Balance"
                    min={-12}
                    max={12}
                    step={0.5}
                    defaultValue={0}
                    bipolar
                    value={snap.dsp.balance_db}
                    onChange={(val) => updateDspLive({ balance_db: val }, false)}
                    onCommit={(val) => updateDspLive({ balance_db: val }, true)}
                  />
                </div>

                <label className="row muted" style={{ cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={snap.dsp.true_bypass_when_off}
                    onChange={(e) => updateDspLive({ true_bypass_when_off: e.target.checked }, true)}
                  />
                  关闭电源时 0 延迟纯真 Bypass
                </label>
              </>
            )}
          </div>

          {/* Right Panel: Presets + Spectrum Visualizer + Vertical Parametric EQ */}
          <div className="card">
            <div className="row" style={{ flexWrap: "wrap" }}>
              <select
                aria-label="选择音效预设"
                className="field"
                value={snap.selected_preset}
                onChange={async (e) => setSnap(await api.selectPreset(e.target.value))}
              >
                {snap.presets.map((p) => (
                  <option key={p} value={p}>
                    {p}
                  </option>
                ))}
              </select>
              <button type="button" className="btn" onClick={handleSavePreset}>
                保存预设
              </button>
              <button type="button" className="btn" onClick={handleImportFxSound}>
                导入 FxSound .fac
              </button>
              <button
                type="button"
                className="btn"
                onClick={async () => setSnap(await api.selectPreset("Default"))}
              >
                复位平直
              </button>
            </div>

            <SpectrumCanvas bandsRef={bandsRef} active={snap.dsp.power} />

            <div className="eq-rack" role="group" aria-label="多段参量均衡器">
              {snap.dsp.band_gains_db.map((gain, idx) => {
                const freq = snap.dsp.band_freqs_hz[idx] ?? 1000;
                return (
                  <div key={idx} className="eq-band">
                    <NumericBadge
                      ariaLabel={`Band ${idx + 1} 增益 dB`}
                      value={gain}
                      min={-12}
                      max={12}
                      step={0.5}
                      decimals={1}
                      signed
                      compact
                      onCommit={(val) =>
                        updateDspLive((prevDsp) => {
                          const nextGains = [...prevDsp.band_gains_db];
                          nextGains[idx] = val;
                          return { ...prevDsp, band_gains_db: nextGains };
                        }, true)
                      }
                    />
                    <PrecisionSlider
                      ariaLabel={`Band ${idx + 1} (${formatFreq(freq)} Hz) 增益`}
                      orientation="vertical"
                      min={-12}
                      max={12}
                      step={0.5}
                      defaultValue={0}
                      value={gain}
                      onChange={(val) =>
                        updateDspLive((prevDsp) => {
                          const nextGains = [...prevDsp.band_gains_db];
                          nextGains[idx] = val;
                          return { ...prevDsp, band_gains_db: nextGains };
                        }, false)
                      }
                      onCommit={(val) =>
                        updateDspLive((prevDsp) => {
                          const nextGains = [...prevDsp.band_gains_db];
                          nextGains[idx] = val;
                          return { ...prevDsp, band_gains_db: nextGains };
                        }, true)
                      }
                    />
                    <FreqInput
                      ariaLabel={`Band ${idx + 1} 中心频率 Hz`}
                      value={freq}
                      onCommit={(hz) =>
                        updateDspLive((prevDsp) => {
                          const nextFreqs = [...prevDsp.band_freqs_hz];
                          nextFreqs[idx] = hz;
                          return { ...prevDsp, band_freqs_hz: nextFreqs };
                        }, true)
                      }
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </section>
      )}

      <PairingDialog
        open={pairOpen}
        snapshot={snap}
        onClose={() => setPairOpen(false)}
        onRotatePin={async () => setSnap(await api.rotatePairingPin())}
        onPairLan={async (ip, port, pk, pin) => {
          setSnap(await api.pairWithPeer(ip, port, pk, pin));
          showToast("局域网加密配对成功！");
        }}
        onConnectUsb={async (serial) => {
          setSnap(await api.connectUsbTunnel(serial));
          showToast(`已建立 USB 有线隧道 (${serial})`);
        }}
        onDisconnect={async () => {
          setSnap(await api.disconnectPeer());
          showToast("已断开设备连接");
        }}
      />

      <SettingsDialog
        open={settingsOpen}
        snapshot={snap}
        installingVirtual={installingVirtual}
        onClose={() => setSettingsOpen(false)}
        onUpdatePreferences={handleUpdatePreferences}
        onTogglePreferVirtual={async (prefer) => setSnap(await api.setPreferVirtual(prefer))}
        onSelectVirtualDevice={async (deviceId) =>
          setSnap(await api.setPreferredVirtualDevice(deviceId))
        }
        onInstallVirtualSpeaker={handleInstallVirtualSpeaker}
        onUninstallVirtualSpeaker={handleUninstallVirtualSpeaker}
        onRescanAudioDevices={async () => {
          setSnap(await api.rescanAudioDevices());
          showToast("已重新扫描 Windows 音频输出设备");
        }}
        onToggleTrueBypass={async (bypass) => updateDspLive({ true_bypass_when_off: bypass }, true)}
      />

      <CloseConfirmDialog
        open={closeConfirmOpen}
        defaultAction={snap.preferences.close_action}
        onCancel={() => setCloseConfirmOpen(false)}
        onConfirm={handleConfirmClose}
      />

      <MultipointNoticeDialog
        open={!snap.preferences.dismissed_multipoint_notice && !closeConfirmOpen}
        onAcknowledge={async () => {
          await handleUpdatePreferences({
            ...snap.preferences,
            dismissed_multipoint_notice: true,
          });
        }}
      />
    </div>
  );
}
