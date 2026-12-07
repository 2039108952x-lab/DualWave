import { useEffect, useRef, useState } from "react";

interface MultipointNoticeDialogProps {
  open: boolean;
  onAcknowledge: () => Promise<void>;
}

/**
 * One-time startup notice reminding users whose headphones support native dual-connection
 * (Bluetooth Multipoint or 2.4G + BT simultaneous link) to disable built-in dual-link and
 * connect to only one host device so DualWave can cleanly manage switching & lossless mixing.
 */
export function MultipointNoticeDialog({ open, onAcknowledge }: MultipointNoticeDialogProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [busy, setBusy] = useState<boolean>(false);

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (open) {
      if (!dlg.open) dlg.showModal();
    } else if (dlg.open) {
      dlg.close();
    }
  }, [open]);

  const handleAck = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await onAcknowledge();
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="dw-dialog multipoint-dialog"
      aria-labelledby="multipoint-notice-title"
      onCancel={(e) => {
        // Require explicit acknowledgement so the one-time notice is not dismissed by accident
        e.preventDefault();
      }}
    >
      <div className="dialog-body" style={{ gap: 14 }}>
        <div className="mp-head">
          <div className="mp-title-wrap">
            <div className="mp-icon" aria-hidden="true">
              <svg
                viewBox="0 0 24 24"
                width="20"
                height="20"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <path d="M4 13v-1a8 8 0 0 1 16 0v1" />
                <rect x="2.5" y="13" width="4" height="7" rx="2" />
                <rect x="17.5" y="13" width="4" height="7" rx="2" />
                <circle cx="12" cy="16" r="1.5" fill="currentColor" stroke="none" />
              </svg>
            </div>
            <div>
              <h1 id="multipoint-notice-title" className="mp-title">
                使用前提醒：请关闭耳机「双连接」
              </h1>
              <div className="muted" style={{ marginTop: 2 }}>
                防止硬件多点连接与 DualWave 互相抢占音频通道
              </div>
            </div>
          </div>
          <span className="mp-once-pill">仅提示一次</span>
        </div>

        <div className="mp-compare-panel">
          <div className="mp-compare-row">
            <span className="mp-badge no" aria-hidden="true">
              ✕
            </span>
            <span>
              <strong>若耳机自带双连接 / 双设备</strong>
              （如蓝牙一拖二、2.4G + 蓝牙同时连电脑和手机），请先在耳机配套 App 或系统蓝牙中
              <strong>关闭双连接</strong>。
            </span>
          </div>
          <div className="mp-divider" />
          <div className="mp-compare-row">
            <span className="mp-badge yes" aria-hidden="true">
              ✓
            </span>
            <span>
              <strong>只将耳机连接到一台设备</strong>
              （连电脑或连手机均可），双设备切换、同时发声与无损混音全部交由{" "}
              <strong>DualWave</strong> 统一接管。
            </span>
          </div>
        </div>

        <p className="muted" style={{ margin: 0, lineHeight: 1.55 }}>
          若耳机同时保持两路硬件直连，可能出现声音重复、自动断流或无法按 DualWave 模式切换的问题。
        </p>

        <div className="row-between" style={{ marginTop: 2 }}>
          <span className="muted" style={{ fontSize: 11.5 }}>
            点击后将不再弹出此提醒
          </span>
          <button
            type="button"
            className="btn primary"
            style={{ padding: "7px 20px" }}
            autoFocus
            disabled={busy}
            onClick={handleAck}
          >
            {busy ? "正在保存…" : "我知道了"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
