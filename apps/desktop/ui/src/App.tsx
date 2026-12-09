import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { CloseConfirmDialog } from "./components/CloseConfirmDialog";
import {
  AlertIcon,
  CloseIcon,
  EditIcon,
  HeadphonesIcon,
  LinkIcon,
  LockIcon,
  PlatformIcon,
  PowerIcon,
  QrIcon,
  SettingsIcon,
  SwapIcon,
  UnlockIcon,
  UsbIcon,
  VolumeMuteIcon,
} from "./components/Icons";
import { MultipointNoticeDialog } from "./components/MultipointNoticeDialog";
import { PairingDialog, type PairingTab } from "./components/PairingDialog";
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
  const [pairTab, setPairTab] = useState<PairingTab>("show");
  const [settingsOpen, setSettingsOpen] = useState<boolean>(false);
  const [closeConfirmOpen, setCloseConfirmOpen] = useState<boolean>(false);
  const [installingVirtual, setInstallingVirtual] = useState<boolean>(false);
  const initializedViewRef = useRef<boolean>(false);

  const bandsRef = useRef<number[]>(new Array(10).fill(0));
  const memberMeterRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const memberDotRefs = useRef<Record<number, HTMLSpanElement | null>>({});
  const lastDiscreteRef = useRef<string>("");
  const lastRemoteSyncRevRef = useRef<number>(-1);
  const remoteSyncPendingRef = useRef<boolean>(false);
  const volDraggingRef = useRef<boolean>(false);
  const arbDraggingRef = useRef<boolean>(false);
  const [modeSyncFlash, setModeSyncFlash] = useState<boolean>(false);
  const [volSyncFlash, setVolSyncFlash] = useState<boolean>(false);
  const modeFlashTimerRef = useRef<number | null>(null);
  const volFlashTimerRef = useRef<number | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetryTick | null>(null);

  // Trailing 28ms throttlers for zero-lag live IPC during slider drags
  const dspPendingRef = useRef<DspSettings | null>(null);
  const dspTimerRef = useRef<number | null>(null);
  const volPendingRef = useRef<{ deviceId: number; gain: number; muted: boolean } | null>(null);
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

  const openPairing = useCallback((tab: PairingTab) => {
    setPairTab(tab);
    setPairOpen(true);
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

  // Listen for native window close request & driver notices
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

  // 25fps lightweight telemetry loop: updates spectrum & per-member RMS meter refs directly (0 React re-renders!)
  useEffect(() => {
    const timer = window.setInterval(async () => {
      try {
        const tick = await api.getTelemetry();
        bandsRef.current = tick.spectrum;

        // Direct DOM meter update for every room member
        const rmsMap = tick.member_rms_db ?? {};
        for (const [idStr, el] of Object.entries(memberMeterRefs.current)) {
          if (!el) continue;
          const db = rmsMap[idStr] ?? -100;
          el.style.transform = `scaleX(${dbToMeterScale(db)})`;
        }
        for (const [idStr, dot] of Object.entries(memberDotRefs.current)) {
          if (!dot) continue;
          const db = rmsMap[idStr] ?? -100;
          dot.classList.toggle("live", db > -48);
        }

        const discreteKey = `${tick.active_exclusive_device ?? ""}|${tick.connected_count}|${tick.hub_device_id}|${tick.hub_offline}|${tick.hub_reconnect_sec}|${tick.fxsound_conflict}|${tick.track}|${tick.virtual_locked}|${tick.virtual_device_name ?? ""}|${tick.mode}|${tick.role}|${tick.dsp_power}|${tick.latency_tier}`;

        if (
          lastRemoteSyncRevRef.current !== -1 &&
          tick.remote_sync_rev !== lastRemoteSyncRevRef.current
        ) {
          remoteSyncPendingRef.current = true;
          const kind = tick.last_sync_kind ?? "";
          if (kind === "volume") {
            setVolSyncFlash(true);
            if (volFlashTimerRef.current !== null) window.clearTimeout(volFlashTimerRef.current);
            volFlashTimerRef.current = window.setTimeout(() => setVolSyncFlash(false), 820);
          } else if (kind !== "standby") {
            setModeSyncFlash(true);
            if (modeFlashTimerRef.current !== null) window.clearTimeout(modeFlashTimerRef.current);
            modeFlashTimerRef.current = window.setTimeout(() => setModeSyncFlash(false), 820);
          }
          if (tick.last_sync_note) {
            showToast(tick.last_sync_note);
          }
        }
        lastRemoteSyncRevRef.current = tick.remote_sync_rev;

        if (remoteSyncPendingRef.current && !volDraggingRef.current && !arbDraggingRef.current) {
          remoteSyncPendingRef.current = false;
          api
            .getSnapshot()
            .then((fresh) => {
              setSnap((cur) => {
                if (!cur) return fresh;
                return {
                  ...fresh,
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
          if (prevKey !== "") {
            setSnap((prev) => {
              if (!prev) return prev;
              const topologyChanged =
                prev.connected_count !== tick.connected_count ||
                prev.hub_device_id !== tick.hub_device_id ||
                prev.hub_offline !== tick.hub_offline;
              if (topologyChanged) {
                remoteSyncPendingRef.current = true;
              }
              return {
                ...prev,
                active_peer: tick.active_peer,
                hub_device_id: tick.hub_device_id,
                connected_count: tick.connected_count,
                hub_offline: tick.hub_offline,
                hub_reconnect_sec: tick.hub_reconnect_sec,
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

  // Refresh LAN discovered peers while in standby or when pairing dialog is open
  const isStandby = snap ? snap.connected_count === 0 && !snap.hub_offline : true;
  useEffect(() => {
    if (!pairOpen && !isStandby) return;
    const t = window.setInterval(() => refreshSnapshot(), pairOpen ? 1500 : 3000);
    return () => window.clearInterval(t);
  }, [pairOpen, isStandby, refreshSnapshot]);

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

  const updateMemberVolumeLive = useCallback(
    (deviceId: number, gain: number, muted: boolean, commit = false) => {
      volDraggingRef.current = !commit;
      const clamped = Math.max(0, Math.min(1.5, gain));
      setSnap((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          room_members: prev.room_members.map((m) =>
            m.device_id === deviceId ? { ...m, volume: clamped, muted } : m
          ),
        };
      });
      volPendingRef.current = { deviceId, gain: clamped, muted };
      if (commit) {
        if (volTimerRef.current !== null) {
          window.clearTimeout(volTimerRef.current);
          volTimerRef.current = null;
        }
        const p = volPendingRef.current;
        volPendingRef.current = null;
        if (p) {
          api
            .setMemberVolume(p.deviceId, p.gain, p.muted)
            .then(setSnap)
            .catch(() => {});
        }
        return;
      }
      if (volTimerRef.current === null) {
        volTimerRef.current = window.setTimeout(() => {
          volTimerRef.current = null;
          const p = volPendingRef.current;
          volPendingRef.current = null;
          if (p) api.setMemberVolumeLive(p.deviceId, p.gain, p.muted).catch(() => {});
        }, 28);
      }
    },
    []
  );

  const updateArbiterLive = useCallback(
    (updater: (prev: AppSnapshot["arbiter"]) => AppSnapshot["arbiter"], commit = false) => {
      arbDraggingRef.current = !commit;
      setSnap((prev) => {
        if (!prev) return prev;
        const nextArb = updater(prev.arbiter);
        arbPendingRef.current = nextArb;
        if (commit) {
          if (arbTimerRef.current !== null) {
            window.clearTimeout(arbTimerRef.current);
            arbTimerRef.current = null;
          }
          const payload = arbPendingRef.current;
          arbPendingRef.current = null;
          if (payload) {
            api
              .setArbiterConfig(payload)
              .then(setSnap)
              .catch(() => {});
          }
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
    if (value === "first_hold") {
      policy = "first_hold";
    } else if (value.startsWith("priority:")) {
      const id = Number(value.slice("priority:".length));
      if (Number.isFinite(id)) policy = { primary_priority: id };
    }
    const updated = await api.setArbiterConfig({ ...snap.arbiter, policy });
    setSnap(updated);
  };

  const handleRenameMember = async (deviceId: number, currentName: string) => {
    const next = window.prompt("修改设备在房间中的显示名称：", currentName);
    if (!next || !next.trim() || next.trim() === currentName) return;
    try {
      setSnap(await api.renameDevice(deviceId, next.trim()));
      showToast(`已将设备更名为「${next.trim()}」`);
    } catch (e) {
      showToast(String(e));
    }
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
        <div className="card">正在初始化 DualWave 音频引擎与 1:1 FxSound DSP…</div>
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

  const activeDev = telemetry?.active_exclusive_device ?? snap.audio_status.active_exclusive_device;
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

  const isConnected = snap.connected_count > 0;
  const showRoomDeck = isConnected || snap.hub_offline;
  const isLocalHub = snap.hub_device_id === snap.local_device_id;
  const activeHubMember = snap.room_members.find((m) => m.device_id === snap.hub_device_id);
  const activeHubName = activeHubMember?.device_name ?? snap.local_device_name;
  const memberCount = snap.room_members.length;
  const rmsMap = telemetry?.member_rms_db ?? {};

  const realDevices = snap.devices.filter((d) => d.virtual_kind === null);
  const currentRealId = snap.audio_status.target_real_device?.id ?? "";
  const boundPreset = currentRealId ? snap.headphone_bindings[currentRealId] : undefined;

  const policyValue =
    snap.arbiter.policy === "last_active_wins"
      ? "last_active_wins"
      : snap.arbiter.policy === "first_hold"
        ? "first_hold"
        : `priority:${snap.arbiter.policy.primary_priority}`;

  const duckTriggerValue =
    snap.arbiter.ducking.trigger_device_id === null
      ? "any_remote"
      : `dev:${snap.arbiter.ducking.trigger_device_id}`;

  const renderVirtualSpeakerBar = () => (
    <div className={`vs-status-bar ${virtualLocked ? "ok" : "warn"}`}>
      <span className="vs-status-text">
        {virtualLocked ? (
          isConnected && !isLocalHub ? (
            <>
              <VolumeMuteIcon size={13} className="inline-ico" />
              <strong>电脑物理外放已静音</strong> · 已锁定 {shortVirtualName} 专供无损发往{" "}
              {activeHubName}
            </>
          ) : (
            <>
              <LockIcon size={13} className="inline-ico" />
              <strong>已锁定 {shortVirtualName}</strong> · 全局音频调度与 1:1 DSP 已接管
            </>
          )
        ) : snap.prefer_virtual ? (
          <>
            <AlertIcon size={13} className="inline-ico" />
            尚未新增内置虚拟扬声器，传往其他设备时本机外放会同时出声
          </>
        ) : (
          <>
            <AlertIcon size={13} className="inline-ico" />
            已关闭虚拟扬声器锁定，传往其他设备时本机外放会同时发声
          </>
        )}
      </span>
      {!hasBuiltInVirtual ? (
        <button
          type="button"
          className="btn primary"
          style={{ padding: "4px 10px", fontSize: 12 }}
          disabled={installingVirtual}
          onClick={handleInstallVirtualSpeaker}
        >
          {installingVirtual ? "新增中…" : "自动新增虚拟扬声器"}
        </button>
      ) : (
        <span className="vs-whql-tag">内置 WHQL</span>
      )}
    </div>
  );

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
            <PowerIcon size={16} />
          </button>
          <div className="brand-title">
            <span className="brand-name">DualWave</span>
            <span className="brand-sub">
              {isConnected
                ? isLocalHub
                  ? `当前中枢：${snap.local_device_name} · ${memberCount} 台设备同房同步`
                  : `已加入房间 · 音频正无损发往中枢 ${activeHubName}`
                : virtualLocked
                  ? `${snap.local_device_name} · 本地 1:1 FxSound DSP 就绪（连接任意设备后展开多设备调度）`
                  : `${snap.local_device_name} · 免驱模式（建议开启虚拟扬声器锁定）`}
            </span>
          </div>
        </div>

        <div className="topbar-actions">
          <span
            className={`pill ${virtualLocked ? "usb" : ""}`}
            title={
              virtualLocked
                ? `已自动锁定 Windows 默认输出至：${lockedVirtualName}（退出自动恢复）`
                : "当前未锁定虚拟扬声器"
            }
          >
            {virtualLocked ? <LockIcon size={12} /> : <UnlockIcon size={12} />}
            {virtualLocked ? shortVirtualName : "未锁定虚拟扬声器"}
          </span>

          <span
            className={`pill ${
              snap.hub_offline ? "warn" : isConnected ? "connected" : ""
            }`}
          >
            <span
              className={`dot ${
                snap.hub_offline ? "warn" : isConnected ? "live" : ""
              }`}
            />
            {snap.hub_offline
              ? `中枢离线 · 重连中 (${snap.hub_reconnect_sec}s)`
              : isConnected
                ? `房间在线 ${memberCount} / ${snap.max_room_members}`
                : "待机 · 未连接设备"}
          </span>

          <button
            type="button"
            className="btn primary"
            onClick={() => openPairing("show")}
          >
            <span className="btn-inline">
              <QrIcon size={13} />
              {isConnected ? "连接 / 成员" : "配对 / 连接"}
            </span>
          </button>

          <button type="button" className="btn" onClick={toggleView}>
            {liteView ? "展开 Pro 调音室" : "收起 Lite"}
          </button>

          <button type="button" className="btn" onClick={() => setSettingsOpen(true)}>
            <span className="btn-inline">
              <SettingsIcon size={13} />
              设置
            </span>
          </button>
        </div>
      </header>

      {/* Alerts / Toasts */}
      {toast && <div className="banner">{toast}</div>}
      {snap.audio_status.last_error && (
        <div className="banner error">音频通道提醒：{snap.audio_status.last_error}</div>
      )}
      {fxsoundConflict && track !== "virtual_full" && isLocalHub && (
        <div className="banner">
          <span>
            检测到原版 <strong>FxSound.exe</strong>{" "}
            正在运行，当前自动使用免驱模式避免冲突；退出原版 FxSound 后即可接管虚拟扬声器。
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

      {/* Hub Offline Recovery Banner */}
      {snap.hub_offline && (
        <div className="banner hub-offline-banner">
          <div className="row" style={{ gap: 8 }}>
            <AlertIcon size={16} />
            <div>
              <strong>耳机中枢已意外离线</strong>
              <span className="muted" style={{ marginLeft: 8 }}>
                正在自动重连（剩余{" "}
                <span className="tabular">{snap.hub_reconnect_sec}s</span>），或由本机立即接管中枢
              </span>
            </div>
          </div>
          <div className="row" style={{ gap: 6, flexShrink: 0 }}>
            <button
              type="button"
              className="btn primary"
              onClick={async () => {
                setSnap(await api.takeoverAsHub());
                showToast("已由本机接管成为新的音频中枢");
              }}
            >
              改由本机接管中枢
            </button>
            <button
              type="button"
              className="btn"
              onClick={async () => {
                setSnap(await api.disconnectAll());
              }}
            >
              断开返回待机
            </button>
          </div>
        </div>
      )}

      {/* PROGRESSIVE DISCLOSURE:
          - Unconnected Standby (0 peers): clean Connect panel + Local Output Strip (zero multi-device clutter!)
          - Connected (2..6 devices) or Hub Offline: full Multi-Device Room Deck smoothly revealed */}
      {!showRoomDeck ? (
        <section className="standby-stack">
          <div className="card connect-empty">
            <div className="connect-copy">
              <h2>尚未连接其他设备</h2>
              <p>
                支持任意 Windows 电脑、安卓手机与平板自由互连（最多 {snap.max_room_members}{" "}
                台同房）。连入后将自动展开双模抢占、耳机中枢切换与多通道实时混音控制。
              </p>
              <div className="connect-actions">
                <button
                  type="button"
                  className="btn primary"
                  onClick={() => openPairing("show")}
                >
                  <span className="btn-inline">
                    <QrIcon size={13} />
                    展示配对码（扫码 / 链接）
                  </span>
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => openPairing("join")}
                >
                  <span className="btn-inline">
                    <LinkIcon size={13} />
                    加入其他设备 / USB
                  </span>
                </button>
              </div>
            </div>

            <div className="nearby-box">
              <div className="nearby-label">
                <span>局域网附近设备</span>
                <span className="tabular">{snap.discovered_peers.length} 台</span>
              </div>
              {snap.discovered_peers.length === 0 ? (
                <div className="muted" style={{ fontSize: 12, padding: "4px 0" }}>
                  正在自动发现同一局域网下的 DualWave 设备…
                </div>
              ) : (
                <div className="nearby-list">
                  {snap.discovered_peers.slice(0, 4).map((p) => (
                    <div key={p.device_id} className="nearby-row">
                      <div className="nearby-name">
                        <PlatformIcon platform={p.platform} size={14} />
                        <span className="truncate">{p.device_name}</span>
                        <span className="nearby-meta tabular">{p.ip}</span>
                      </div>
                      <button
                        type="button"
                        className="btn"
                        style={{ padding: "3px 9px" }}
                        onClick={() => openPairing("join")}
                      >
                        连接
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>

          {/* Standalone Local Output + Virtual Speaker Bar */}
          <div className="card local-output-card">
            <div className="row-between" style={{ flexWrap: "wrap", gap: 8 }}>
              <div className="row" style={{ flex: 1, minWidth: 220 }}>
                <HeadphonesIcon size={14} />
                <select
                  aria-label="本机目标输出耳机"
                  className="field"
                  value={currentRealId}
                  onChange={async (e) => setSnap(await api.setTargetRealDevice(e.target.value))}
                >
                  {realDevices.length === 0 && <option value="">未检测到物理输出设备</option>}
                  {realDevices.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.friendly_name}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="btn"
                  title="将当前调音预设绑定到此耳机，下次插入自动恢复"
                  disabled={!currentRealId}
                  onClick={async () => {
                    setSnap(await api.bindPresetToCurrentHeadphone(snap.selected_preset));
                    showToast(`已为当前耳机绑定预设「${snap.selected_preset}」`);
                  }}
                >
                  {boundPreset === snap.selected_preset ? "已绑耳机" : "绑到耳机"}
                </button>
              </div>
              <label
                className="row muted"
                style={{ cursor: "pointer", fontSize: 12 }}
                title="打开软件自动将 Windows 默认输出锁定到虚拟扬声器，退出自动恢复"
              >
                <input
                  type="checkbox"
                  checked={snap.prefer_virtual}
                  onChange={async (e) => setSnap(await api.setPreferVirtual(e.target.checked))}
                />
                自动锁定虚拟扬声器
              </label>
            </div>
            {renderVirtualSpeakerBar()}
          </div>
        </section>
      ) : (
        <section className="dual-deck reveal-anim">
          {/* Card 1: Dual Mode & Dynamic Multi-Device Hub Selector */}
          <div className={`card${modeSyncFlash ? " sync-flash" : ""}`}>
            <div className="card-header">
              <div className="card-title-group">
                <span className="card-title">双模切换与耳机中枢</span>
                <span
                  className="sync-pill synced"
                  title="房间全员双向实时同步，当前中枢为唯一权威基准"
                >
                  <span className="sync-dot" />
                  已同步 · {memberCount} 台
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
                模式二：多设备同时发声
              </button>
            </div>

            {/* Dynamic Hub Selector (2-col compact for 2 devices, adaptive pill grid for 3..6) */}
            <div className="hub-block">
              <div className="hub-label">
                <span className="row" style={{ gap: 5 }}>
                  <HeadphonesIcon size={12} />
                  耳机所在设备（点选自动无感切换中枢）
                </span>
                <span className="tabular">{memberCount} 台在线</span>
              </div>
              <div
                className={`hub-bar ${memberCount <= 2 ? "two" : "multi"}`}
                role="group"
                aria-label="选择耳机所在中枢设备"
              >
                {snap.room_members.map((m) => {
                  const selected = m.device_id === snap.hub_device_id;
                  const isMe = m.device_id === snap.local_device_id;
                  return (
                    <button
                      key={m.device_id}
                      type="button"
                      className={`hub-opt${selected ? " selected" : ""}${
                        !m.online ? " offline" : ""
                      }`}
                      disabled={!m.online || snap.hub_offline}
                      title={
                        selected
                          ? `当前耳机中枢：${m.device_name}`
                          : `切换耳机中枢到 ${m.device_name}（其余设备自动无缝迁移）`
                      }
                      onClick={async () => {
                        if (!selected) {
                          setSnap(await api.setHubDevice(m.device_id));
                        }
                      }}
                    >
                      <PlatformIcon platform={m.platform} size={13} />
                      <span className="hub-opt-text">
                        {m.device_name}
                        {isMe ? " (本机)" : ""}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Mode-Specific Arbitration / Auto-Ducking Rules */}
            {snap.arbiter.mode === "exclusive" ? (
              <div className="rule-row">
                <select
                  aria-label="独占抢占策略"
                  className="field"
                  value={policyValue}
                  onChange={(e) => handlePolicySelect(e.target.value)}
                >
                  <option value="last_active_wins">后发声抢占 + 防抖（默认）</option>
                  <option value="first_hold">先占先得（类 Sony/Bose）</option>
                  {snap.room_members.map((m) => (
                    <option key={m.device_id} value={`priority:${m.device_id}`}>
                      优先：{m.device_name}
                      {m.device_id === snap.local_device_id ? " (本机)" : ""}
                    </option>
                  ))}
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
                  切走自动暂停
                </label>
              </div>
            ) : (
              <div className="rule-row">
                <label className="row muted" style={{ cursor: "pointer", whiteSpace: "nowrap" }}>
                  <input
                    type="checkbox"
                    checked={snap.arbiter.ducking.enabled}
                    onChange={(e) =>
                      updateArbiterLive(
                        (a) => ({
                          ...a,
                          ducking: { ...a.ducking, enabled: e.target.checked },
                        }),
                        true
                      )
                    }
                  />
                  自动闪避
                </label>

                <select
                  aria-label="自动闪避触发设备"
                  className="field"
                  style={{ minWidth: 160 }}
                  disabled={!snap.arbiter.ducking.enabled}
                  value={duckTriggerValue}
                  onChange={(e) => {
                    const val = e.target.value;
                    const triggerId =
                      val === "any_remote" ? null : Number(val.slice("dev:".length));
                    updateArbiterLive(
                      (a) => ({
                        ...a,
                        ducking: { ...a.ducking, trigger_device_id: triggerId },
                      }),
                      true
                    );
                  }}
                >
                  <option value="any_remote">任意远端发声 → 压低当前中枢</option>
                  {snap.room_members.map((m) => (
                    <option key={m.device_id} value={`dev:${m.device_id}`}>
                      仅 {m.device_name} 发声 → 压低其余全部
                    </option>
                  ))}
                </select>

                <div className="row" style={{ gap: 6 }}>
                  <div style={{ width: 68 }}>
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

          {/* Card 2: Dynamic N-Channel Flat Hairline Mixer & Headphone Output */}
          <div className={`card${volSyncFlash ? " sync-flash" : ""}`}>
            <div className="card-header">
              <div className="card-title-group">
                <span className="card-title">
                  房间通道（{memberCount} / {snap.max_room_members}）
                </span>
                <span className="sync-pill synced">
                  <span className="sync-dot" />
                  已同步
                </span>
              </div>
              <label
                className="row muted"
                style={{ cursor: "pointer", fontSize: 12 }}
                title="打开软件自动将 Windows 默认输出锁定到虚拟扬声器，退出自动恢复"
              >
                <input
                  type="checkbox"
                  checked={snap.prefer_virtual}
                  onChange={async (e) => setSnap(await api.setPreferVirtual(e.target.checked))}
                />
                自动锁定虚拟扬声器
              </label>
            </div>

            {/* Flat hairline rows (zero nested cards!) */}
            <div className="channel-rows">
              {snap.room_members.map((m) => {
                const isMe = m.device_id === snap.local_device_id;
                const isHub = m.device_id === snap.hub_device_id;
                const isActiveExcl =
                  snap.arbiter.mode === "exclusive" && activeDev === m.device_id;
                const liveDb = rmsMap[String(m.device_id)] ?? -100;

                return (
                  <div
                    key={m.device_id}
                    className={`ch-row${isActiveExcl ? " active-row" : ""}`}
                  >
                    <div className="ch-top">
                      <div className="ch-id">
                        <span
                          ref={(el) => {
                            memberDotRefs.current[m.device_id] = el;
                          }}
                          className={`dot ${liveDb > -48 ? "live" : ""}`}
                        />
                        <PlatformIcon platform={m.platform} size={13} />
                        <span className="ch-name" title={m.device_name}>
                          {m.device_name}
                        </span>
                        {isMe && <span className="tag-sm">本机</span>}
                        {isHub && <span className="tag-sm hub">中枢</span>}
                        {!isMe && (
                          <span className="tag-sm">
                            {m.transport === "usb_wired" ? (
                              <span className="btn-inline">
                                <UsbIcon size={10} /> USB
                              </span>
                            ) : (
                              "Wi-Fi"
                            )}
                          </span>
                        )}
                        {isActiveExcl && <span className="tag-sm live">发声中</span>}
                      </div>

                      <div className="ch-ctl">
                        <button
                          type="button"
                          className="icon-xs-btn"
                          title="重命名设备"
                          onClick={() => handleRenameMember(m.device_id, m.device_name)}
                        >
                          <EditIcon size={11} />
                        </button>
                        {snap.arbiter.mode === "exclusive" && (
                          <button
                            type="button"
                            className={`icon-xs-btn${isActiveExcl ? " on" : ""}`}
                            onClick={async () =>
                              setSnap(await api.forceActiveMember(m.device_id))
                            }
                          >
                            切到此
                          </button>
                        )}
                        <button
                          type="button"
                          className={`icon-xs-btn${m.muted ? " muted" : ""}`}
                          onClick={() =>
                            updateMemberVolumeLive(m.device_id, m.volume, !m.muted, true)
                          }
                        >
                          {m.muted ? "已静" : "静音"}
                        </button>
                        {!isMe && (
                          <button
                            type="button"
                            className="icon-xs-btn"
                            title={`断开 ${m.device_name}`}
                            onClick={async () =>
                              setSnap(await api.disconnectMember(m.device_id))
                            }
                          >
                            <CloseIcon size={11} />
                          </button>
                        )}
                      </div>
                    </div>

                    <div className="ch-slider">
                      <div>
                        <PrecisionSlider
                          ariaLabel={`${m.device_name} 音量`}
                          min={0}
                          max={150}
                          step={1}
                          defaultValue={100}
                          value={Math.round(m.volume * 100)}
                          onChange={(pct) =>
                            updateMemberVolumeLive(m.device_id, pct / 100, m.muted, false)
                          }
                          onCommit={(pct) =>
                            updateMemberVolumeLive(m.device_id, pct / 100, m.muted, true)
                          }
                        />
                        <div className="meter-bar">
                          <div
                            ref={(el) => {
                              memberMeterRefs.current[m.device_id] = el;
                            }}
                            className="meter-fill"
                            style={{ transform: `scaleX(${dbToMeterScale(liveDb)})` }}
                          />
                        </div>
                      </div>
                      <NumericBadge
                        ariaLabel={`${m.device_name} 音量百分比`}
                        value={Math.round(m.volume * 100)}
                        min={0}
                        max={150}
                        step={1}
                        decimals={0}
                        suffix="%"
                        onCommit={(pct) =>
                          updateMemberVolumeLive(m.device_id, pct / 100, m.muted, true)
                        }
                      />
                    </div>
                  </div>
                );
              })}
            </div>

            {isLocalHub && (
              <div className="row">
                <HeadphonesIcon size={14} />
                <select
                  aria-label="目标输出耳机"
                  className="field"
                  value={currentRealId}
                  onChange={async (e) => setSnap(await api.setTargetRealDevice(e.target.value))}
                >
                  {realDevices.length === 0 && <option value="">未检测到物理输出设备</option>}
                  {realDevices.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.friendly_name}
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
            )}

            {renderVirtualSpeakerBar()}
          </div>
        </section>
      )}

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
                <span className="btn-inline">
                  <SwapIcon size={12} />
                  {flipEqControls ? "切回音效" : "EQ 控制"}
                </span>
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
                    onChange={(e) =>
                      updateDspLive({ true_bypass_when_off: e.target.checked }, true)
                    }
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
        initialTab={pairTab}
        snapshot={snap}
        onClose={() => setPairOpen(false)}
        onRotatePin={async () => setSnap(await api.rotatePairingPin())}
        onPairLan={async (ip, port, pk, pin) => {
          setSnap(await api.pairWithPeer(ip, port, pk, pin));
          showToast("局域网加密配对成功！");
        }}
        onPairUri={async (uri) => {
          setSnap(await api.pairWithUri(uri));
          showToast("配对链接验证成功，已加入房间！");
        }}
        onConnectUsb={async (serial) => {
          setSnap(await api.connectUsbTunnel(serial));
          showToast(`已建立 USB 有线隧道 (${serial})`);
        }}
        onDisconnectMember={async (deviceId) => {
          setSnap(await api.disconnectMember(deviceId));
        }}
        onDisconnectAll={async () => {
          setSnap(await api.disconnectAll());
          showToast("已断开所有设备");
        }}
        onRenameLocal={async (name) => {
          setSnap(await api.renameDevice(snap.local_device_id, name));
          showToast(`本机名称已更新为「${name}」`);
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
