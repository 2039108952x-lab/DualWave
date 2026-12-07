import { useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import type { AppSnapshot } from "../types";

interface PairingDialogProps {
  open: boolean;
  snapshot: AppSnapshot;
  onClose: () => void;
  onRotatePin: () => void;
  onPairLan: (ip: string, port: number, pubkeyHex: string, pin: string) => Promise<void>;
  onConnectUsb: (serial: string) => Promise<void>;
  onDisconnect: () => Promise<void>;
}

export function PairingDialog({
  open,
  snapshot,
  onClose,
  onRotatePin,
  onPairLan,
  onConnectUsb,
  onDisconnect,
}: PairingDialogProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [qrSvg, setQrSvg] = useState<string>("");
  const [peerPin, setPeerPin] = useState<string>("");
  const [busy, setBusy] = useState<boolean>(false);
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

  const handleLanConnect = async (ip: string, port: number, pubkeyHex: string) => {
    if (peerPin.trim().length < 6) {
      setErrorMsg("请先输入对方设备显示的 6 位配对码");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      await onPairLan(ip, port, pubkeyHex, peerPin.trim());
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
          <h1 id="pair-dialog-title" style={{ margin: 0, fontSize: 16 }}>
            连接安卓设备（加密配对 / USB 隧道）
          </h1>
          <form method="dialog">
            <button type="submit" className="btn" autoFocus>
              关闭
            </button>
          </form>
        </div>

        {errorMsg && <div className="banner error">{errorMsg}</div>}
        {snapshot.active_peer && (
          <div className="banner success">
            <span className="row" style={{ gap: 8 }}>
              <span className="dot live" />
              <strong>
                已连接：{snapshot.active_peer.peer_name}（
                {snapshot.active_peer.transport === "usb_wired" ? "USB 有线隧道" : "Wi-Fi LAN 加密通道"}）
              </strong>
            </span>
            <button type="button" className="btn" onClick={onClose}>
              开始使用
            </button>
          </div>
        )}

        <div className="qr-box">
          <div
            className="qr-frame"
            aria-label="配对二维码"
            dangerouslySetInnerHTML={{ __html: qrSvg }}
          />
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div className="muted">手机端扫码，或手动输入本机地址与 6 位配对码：</div>
            <div className="pin-digits tabular">{snapshot.pairing_pin}</div>
            <div className="tabular muted">
              {snapshot.local_lan_ip}:{snapshot.ctrl_port} · {snapshot.local_device_name}
            </div>
            <div className="row">
              <button type="button" className="btn" onClick={onRotatePin}>
                刷新配对码
              </button>
              {snapshot.active_peer && (
                <button
                  type="button"
                  className="btn"
                  onClick={() => onDisconnect().catch(() => {})}
                >
                  断开 {snapshot.active_peer.peer_name}
                </button>
              )}
            </div>
          </div>
        </div>

        <div>
          <div className="row-between" style={{ marginBottom: 6 }}>
            <span className="card-title">USB 有线极低延迟隧道（ADB）</span>
            <span className="muted">~10-15ms · 无 Wi-Fi 抖动</span>
          </div>
          {snapshot.usb_devices.length === 0 ? (
            <div className="muted" style={{ padding: "6px 0" }}>
              未检测到 USB 调试手机。插上数据线并开启 USB 调试后自动显示。
            </div>
          ) : (
            <div className="peer-list">
              {snapshot.usb_devices.map((u) => (
                <div key={u.serial} className="peer-item">
                  <div>
                    <div style={{ fontWeight: 600 }}>{u.model ?? u.serial}</div>
                    <div className="muted tabular">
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

        <div>
          <div className="row-between" style={{ marginBottom: 6 }}>
            <span className="card-title">局域网自动发现的设备</span>
            <input
              type="text"
              className="field tabular"
              style={{ maxWidth: 160 }}
              placeholder="输入对方 6 位 PIN"
              maxLength={6}
              value={peerPin}
              onChange={(e) => setPeerPin(e.target.value)}
            />
          </div>
          {snapshot.discovered_peers.length === 0 ? (
            <div className="muted" style={{ padding: "6px 0" }}>
              正在局域网广播发现中… 请确认手机端 DualWave 已启动并接入同一 Wi-Fi。
            </div>
          ) : (
            <div className="peer-list">
              {snapshot.discovered_peers.map((p) => (
                <div key={p.device_id} className="peer-item">
                  <div>
                    <div style={{ fontWeight: 600 }}>
                      {p.device_name} ({p.platform})
                    </div>
                    <div className="muted tabular">
                      {p.ip}:{p.ctrl_port} · {p.role === "hub" ? "中枢" : "发送端"}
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
      </div>
    </dialog>
  );
}
