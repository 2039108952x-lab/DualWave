import { useEffect, useRef, useState } from "react";
import type { CloseAction } from "../types";

interface CloseConfirmDialogProps {
  open: boolean;
  defaultAction: CloseAction;
  onCancel: () => void;
  onConfirm: (action: CloseAction, remember: boolean) => Promise<void>;
}

export function CloseConfirmDialog({
  open,
  defaultAction,
  onCancel,
  onConfirm,
}: CloseConfirmDialogProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const [action, setAction] = useState<CloseAction>(defaultAction);
  const [remember, setRemember] = useState<boolean>(false);
  const [busy, setBusy] = useState<boolean>(false);

  useEffect(() => {
    const dlg = dialogRef.current;
    if (!dlg) return;
    if (open) {
      setAction(defaultAction);
      setRemember(false);
      if (!dlg.open) dlg.showModal();
    } else if (dlg.open) {
      dlg.close();
    }
  }, [open, defaultAction]);

  const handleConfirm = async () => {
    setBusy(true);
    try {
      await onConfirm(action, remember);
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="dw-dialog close-dialog"
      aria-labelledby="close-confirm-title"
      onClose={onCancel}
    >
      <div className="dialog-body" style={{ gap: 16 }}>
        <h1 id="close-confirm-title" style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
          点击关闭按钮后：
        </h1>

        <div className="radio-row" role="radiogroup" aria-label="点击关闭按钮后">
          <label className="radio-option">
            <input
              type="radio"
              name="close-confirm-action"
              value="minimize_to_tray"
              checked={action === "minimize_to_tray"}
              onChange={() => setAction("minimize_to_tray")}
            />
            <span>最小化到系统托盘</span>
          </label>
          <label className="radio-option">
            <input
              type="radio"
              name="close-confirm-action"
              value="exit_app"
              checked={action === "exit_app"}
              onChange={() => setAction("exit_app")}
            />
            <span>退出应用</span>
          </label>
        </div>

        <label className="check-option muted">
          <input
            type="checkbox"
            checked={remember}
            onChange={(e) => setRemember(e.target.checked)}
          />
          <span>记住我的选择</span>
        </label>

        <div className="row" style={{ justifyContent: "flex-end", gap: 8, marginTop: 4 }}>
          <button type="button" className="btn" autoFocus disabled={busy} onClick={onCancel}>
            取消
          </button>
          <button type="button" className="btn primary" disabled={busy} onClick={handleConfirm}>
            确定
          </button>
        </div>
      </div>
    </dialog>
  );
}
