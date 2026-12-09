import { useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import type { AppSnapshot } from "../types";
import {
  CloseIcon,
  CopyIcon,
  EditIcon,
  HeadphonesIcon,
  LinkIcon,
  PlatformIcon,
  QrIcon,
  RefreshIcon,
  UsbIcon,
} from "./Icons";

export type PairingTab = "show" | "join";

interface PairingDialogProps {
  open: boolean;
  initialTab?: PairingTab;
  snapshot: AppSnapshot;
  onClose: () => void;
  onRotatePin: () => void;
  onPairLan: (ip: string, port: number, pubkeyHex: string, pin: string) => Promise<void>;
  onPairUri: (uri: string) => Promise<void>;
  onConnectUsb: (serial: string) => Promise<void>;
  onDisconnectMember: (deviceId: number) => Promise<void>;
  onDisconnectAll: () => Promise<void>;
  onRenameLocal: (name: string) => Promise<void>;
}

function platformLabel(p: string): string {
  const n = p.toLowerCase();
  if (n === "windows") return "Windows";
  if (n === "android_tablet" || n === "androidtablet") return "安卓平板";
  if (n === "android") return "安卓手机";
  if (n === "harmony_os" || n === "harmonyos") return "鸿蒙设备";
  if (n === "mac_os" || n === "macos") return "macOS";
  if (n === "ios") return "iOS";
  return p;
}

export function PairingDialog({
  open,
  initialTab = "show",
  snapshot,
  onClose,
  onRotatePin,
  onPairLan,
  onPairUri,
  onConnectUsb,
  onDisconnectMember,
  onDisconnectAll,
  onRenameLocal,
}: PairingDialogProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [tab, setTab] = useState<PairingTab>(initialTab);
  const [qrSvg, setQrSvg] = useState<string>("");
  const [peerPin, setPeerPin] = useState<string>("");
  const [uriInput, setUriInput] = useState<string>("");
  const [copiedUri, setCopiedUri] = useState<boolean>(false);
  const [busy, setBusy] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setTab(initialTab);
      setErrorMsg(null);
    }
  }, [open, initialTab]);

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

  useEffect(() => {
    if (!open) return;
    QRCode.toString(snapshot.qr_uri, {
      type: "svg",
      margin: 2,
      width: 164,
      errorCorrectionLevel: "M",
      color: { dark: "#121215", light: "#ffffff" },
    })
      .then(setQrSvg)
      .catch(() => setQrSvg(""));
  }, [open, snapshot.qr_uri]);

  const handleCopyUri = async () => {
    try {
      await navigator.clipboard.writeText(snapshot.qr_uri);
      setCopiedUri(true);
      window.setTimeout(() => setCopiedUri(false), 1800);
    } catch {
      setErrorMsg("复制失败，请手动复制下方地址与 6 位配对码");
    }
  };

  const handleLanConnect = async (ip: string, port: number, pubkeyHex: string) => {
    const cleanPin = peerPin.replace(/\D/g, "");
    if (cleanPin.length !== 6) {
      setErrorMsg("请先输入对方设备显示的 6 位配对码");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      await onPairLan(ip, port, pubkeyHex, cleanPin);
      setPeerPin("");
      onClose();
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUriConnect = async () => {
    const raw = uriInput.trim();
    if (!raw) {
      setErrorMsg("请粘贴对方设备复制的 dualwave://pair?... 配对链接");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      await onPairUri(raw);
      setUriInput("");
      onClose();
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUsb = async (serial: string) => {
    setBusy(true);
    setErrorMsg(null);
    try {
      await onConnectUsb(serial);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRenameClick = async () => {
    const next = window.prompt("修改本机在音频房间中显示的名称：", snapshot.local_device_name);
    if (!next || !next.trim() || next.trim() === snapshot.local_device_name) return;
    try {
      await onRenameLocal(next.trim());
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const isSourceInRoom =
    snapshot.connected_count > 0 && snapshot.hub_device_id !== snapshot.local_device_id;
  const activeHubName =
    snapshot.room_members.find((m) => m.device_id === snapshot.hub_device_id)?.device_name ??
    "当前中枢";
  const remoteMembers = snapshot.room_members.filter(
    (m) => m.device_id !== snapshot.local_device_id
  );
  const connectedIds = new Set(snapshot.room_members.map((m) => m.device_id));
  const availableLanPeers = snapshot.discovered_peers.filter((p) => !connectedIds.has(p.device_id));

  return (
    <dialog
      ref={dialogRef}
      className="dw-dialog"
      aria-labelledby="pair-dialog-title"
      {...({ closedby: "any" } as Record<string, string>)}
      onClose={onClose}
    >
      <div className="dialog-body">
        <div className="row-between">
          <div>
            <h1 id="pair-dialog-title" style={{ margin: 0, fontSize: 16 }}>
              多设备连接管理（最多 {snapshot.max_room_members} 台同房）
            </h1>
            <div className="muted" style={{ fontSize: 12, marginTop: 2 }}>
              支持 Windows 电脑、安卓手机与平板任意组合互连，端到端加密直连
            </div>
          </div>
          <form method="dialog">
            <button type="submit" className="btn" autoFocus>
              关闭
            </button>
          </form>
        </div>

        {errorMsg && <div className="banner error">{errorMsg}</div>}

        {/* Active Room Members Strip */}
        {snapshot.connected_count > 0 && (
          <div className="pair-room-strip">
            <div className="row-between" style={{ marginBottom: 6 }}>
              <span className="row" style={{ gap: 6, fontWeight: 600 }}>
                <span className="dot live" />
                当前房间已在线 {snapshot.room_members.length} / {snapshot.max_room_members} 台
              </span>
              <button
                type="button"
                className="btn"
                onClick={() => onDisconnectAll().catch(() => {})}
              >
                全部断开
              </button>
            </div>
            <div className="pair-member-chips">
              {remoteMembers.map((m) => (
                <div key={m.device_id} className="pair-member-chip">
                  <PlatformIcon platform={m.platform} size={13} />
                  <span>{m.device_name}</span>
                  {m.device_id === snapshot.hub_device_id && (
                    <span className="tag-sm hub">中枢</span>
                  )}
                  <span className="tag-sm">
                    {m.transport === "usb_wired" ? "USB" : "Wi-Fi"}
                  </span>
                  <button
                    type="button"
                    className="icon-xs-btn"
                    title={`断开 ${m.device_name}`}
                    onClick={() => onDisconnectMember(m.device_id).catch(() => {})}
                  >
                    <CloseIcon size={11} />
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Symmetric Mode Switch: Show My Code vs Join Another Device */}
        <div className="segmented" role="tablist" aria-label="配对方式">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "show"}
            className={tab === "show" ? "selected" : ""}
            onClick={() => setTab("show")}
          >
            <span className="btn-inline">
              <QrIcon size={13} />
              展示本机配对码（让其他设备连入）
            </span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "join"}
            className={tab === "join" ? "selected" : ""}
            onClick={() => setTab("join")}
          >
            <span className="btn-inline">
              <LinkIcon size={13} />
              加入其他设备（电脑 / 手机 / USB）
            </span>
          </button>
        </div>

        {tab === "show" ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {isSourceInRoom && (
              <div className="banner">
                <span>
                  本机当前作为房间成员连接到 <strong>{activeHubName}</strong>
                  ：其他设备扫描下方二维码或输入配对码时，将自动无缝加入同一房间。
                </span>
              </div>
            )}

            <div className="qr-box">
              <div
                className="qr-frame"
                aria-label="配对二维码"
                dangerouslySetInnerHTML={{ __html: qrSvg }}
              />
              <div style={{ display: "flex", flexDirection: "column", gap: 8, minWidth: 0 }}>
                <div className="muted" style={{ fontSize: 12 }}>
                  用手机/平板扫码，或在另一台电脑输入下方 6 位配对码 / 复制配对链接：
                </div>
                <div className="pin-digits tabular">{snapshot.pairing_pin}</div>
                <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                  <span className="tabular muted" style={{ fontSize: 12 }}>
                    {snapshot.local_lan_ip}:{snapshot.ctrl_port} · {snapshot.local_device_name}
                  </span>
                  <button
                    type="button"
                    className="icon-xs-btn"
                    title="修改本机显示名称"
                    onClick={handleRenameClick}
                  >
                    <EditIcon size={12} />
                    改名
                  </button>
                </div>
                <div className="row" style={{ flexWrap: "wrap" }}>
                  <button type="button" className="btn primary" onClick={handleCopyUri}>
                    <span className="btn-inline">
                      <CopyIcon size={13} />
                      {copiedUri ? "已复制配对链接" : "复制配对链接"}
                    </span>
                  </button>
                  <button type="button" className="btn" onClick={onRotatePin}>
                    <span className="btn-inline">
                      <RefreshIcon size={13} />
                      刷新配对码
                    </span>
                  </button>
                </div>
              </div>
            </div>
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            {/* LAN Discovery for PC<->PC or PC<->Mobile */}
            <div>
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span className="card-title">局域网自动发现的设备</span>
                <input
                  type="text"
                  className="field tabular"
                  style={{ maxWidth: 168 }}
                  placeholder="输入对方 6 位配对码"
                  maxLength={6}
                  value={peerPin}
                  onChange={(e) => setPeerPin(e.target.value)}
                />
              </div>
              {availableLanPeers.length === 0 ? (
                <div className="muted" style={{ padding: "6px 0", fontSize: 12 }}>
                  正在发现同一局域网下的 DualWave 设备（支持电脑、手机、平板）…
                </div>
              ) : (
                <div className="peer-list">
                  {availableLanPeers.map((p) => (
                    <div key={p.device_id} className="peer-item">
                      <div className="row" style={{ gap: 8, minWidth: 0 }}>
                        <PlatformIcon platform={p.platform} size={15} />
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontWeight: 600 }}>
                            {p.device_name}{" "}
                            <span className="tag-sm">{platformLabel(p.platform)}</span>
                          </div>
                          <div className="muted tabular" style={{ fontSize: 12 }}>
                            {p.ip}:{p.ctrl_port} ·{" "}
                            {p.role === "hub" ? (
                              <span style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
                                <HeadphonesIcon size={11} /> 当前中枢
                              </span>
                            ) : (
                              "房间成员（连入后自动跳转中枢）"
                            )}
                          </div>
                        </div>
                      </div>
                      <button
                        type="button"
                        className="btn primary"
                        disabled={busy}
                        onClick={() => handleLanConnect(p.ip, p.ctrl_port, p.pubkey_hex)}
                      >
                        配对连接
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* Paste Pair URI (fast PC <-> PC or cross-subnet) */}
            <div className="pair-subblock">
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span className="card-title">粘贴配对链接加入</span>
                <span className="muted" style={{ fontSize: 12 }}>
                  跨网段 / 电脑互连一键直连
                </span>
              </div>
              <div className="row">
                <input
                  type="text"
                  className="field tabular"
                  placeholder="粘贴对方复制的 dualwave://pair?v=2&... 链接"
                  value={uriInput}
                  onChange={(e) => setUriInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleUriConnect();
                  }}
                />
                <button
                  type="button"
                  className="btn primary"
                  disabled={busy || !uriInput.trim()}
                  onClick={handleUriConnect}
                >
                  链接加入
                </button>
              </div>
            </div>

            {/* USB ADB Tunnel */}
            <div className="pair-subblock">
              <div className="row-between" style={{ marginBottom: 6 }}>
                <span className="card-title">
                  <span className="btn-inline">
                    <UsbIcon size={13} /> USB 有线极低延迟隧道（ADB）
                  </span>
                </span>
                <span className="muted" style={{ fontSize: 12 }}>
                  可与 Wi-Fi 设备同房混连
                </span>
              </div>
              {snapshot.usb_devices.length === 0 ? (
                <div className="muted" style={{ padding: "4px 0", fontSize: 12 }}>
                  未检测到 USB 调试设备。插上数据线并开启 USB 调试后自动显示。
                </div>
              ) : (
                <div className="peer-list">
                  {snapshot.usb_devices.map((u) => (
                    <div key={u.serial} className="peer-item">
                      <div>
                        <div style={{ fontWeight: 600 }}>{u.model ?? u.serial}</div>
                        <div className="muted tabular" style={{ fontSize: 12 }}>
                          {u.serial} · {u.state}
                        </div>
                      </div>
                      <button
                        type="button"
                        className="btn primary"
                        disabled={busy || u.state !== "device"}
                        onClick={() => handleUsb(u.serial)}
                      >
                        启用 USB 隧道
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </dialog>
  );
}
