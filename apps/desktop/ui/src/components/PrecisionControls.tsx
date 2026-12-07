import React, { useEffect, useRef, useState } from "react";

function clampSnap(val: number, min: number, max: number, step: number): number {
  const clamped = Math.min(max, Math.max(min, val));
  const inv = Math.round(1 / step);
  return Math.round(clamped * inv) / inv;
}

export interface PrecisionSliderProps {
  ariaLabel: string;
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
  orientation?: "horizontal" | "vertical";
  bipolar?: boolean;
  onChange: (value: number) => void;
  onCommit?: (value: number) => void;
}

export const PrecisionSlider: React.FC<PrecisionSliderProps> = React.memo(
  ({
    ariaLabel,
    value,
    min,
    max,
    step,
    defaultValue = 0,
    orientation = "horizontal",
    bipolar = false,
    onChange,
    onCommit,
  }) => {
    const rootRef = useRef<HTMLDivElement | null>(null);
    const trackRef = useRef<HTMLDivElement | null>(null);
    const [dragging, setDragging] = useState(false);

    // Keep latest callbacks/values in refs so pointermove stays zero-overhead and never stale
    const latestRef = useRef({ value, min, max, step, onChange, onCommit });
    latestRef.current = { value, min, max, step, onChange, onCommit };

    const dragState = useRef({
      active: false,
      startCoord: 0,
      startVal: 0,
      currentVal: value,
    });

    const computeNext = (clientX: number, clientY: number, shiftKey: boolean): number | null => {
      const track = trackRef.current;
      if (!track) return null;
      const rect = track.getBoundingClientRect();
      const { min: lo, max: hi, step: st } = latestRef.current;
      let raw: number;

      if (orientation === "vertical") {
        if (rect.height <= 0) return null;
        if (shiftKey && dragState.current.active) {
          const dy = dragState.current.startCoord - clientY;
          raw = dragState.current.startVal + (dy / (rect.height * 4)) * (hi - lo);
        } else {
          const ratio = (rect.bottom - clientY) / rect.height;
          raw = lo + ratio * (hi - lo);
        }
      } else {
        if (rect.width <= 0) return null;
        if (shiftKey && dragState.current.active) {
          const dx = clientX - dragState.current.startCoord;
          raw = dragState.current.startVal + (dx / (rect.width * 4)) * (hi - lo);
        } else {
          const ratio = (clientX - rect.left) / rect.width;
          raw = lo + ratio * (hi - lo);
        }
      }
      return clampSnap(raw, lo, hi, st);
    };

    const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture(e.pointerId);
      dragState.current = {
        active: true,
        startCoord: orientation === "vertical" ? e.clientY : e.clientX,
        startVal: latestRef.current.value,
        currentVal: latestRef.current.value,
      };
      setDragging(true);
      const next = computeNext(e.clientX, e.clientY, false);
      if (next !== null && next !== dragState.current.currentVal) {
        dragState.current.currentVal = next;
        latestRef.current.onChange(next);
      }
    };

    const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
      if (!dragState.current.active) return;
      const next = computeNext(e.clientX, e.clientY, e.shiftKey);
      if (next !== null && next !== dragState.current.currentVal) {
        dragState.current.currentVal = next;
        latestRef.current.onChange(next);
      }
    };

    const finishDrag = (e: React.PointerEvent<HTMLDivElement>) => {
      if (!dragState.current.active) return;
      dragState.current.active = false;
      setDragging(false);
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        // ignore if already released
      }
      latestRef.current.onCommit?.(dragState.current.currentVal);
    };

    const handleDoubleClick = () => {
      const reset = clampSnap(defaultValue, min, max, step);
      latestRef.current.onChange(reset);
      latestRef.current.onCommit?.(reset);
    };

    const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
      e.preventDefault();
      const dir = e.deltaY < 0 ? 1 : -1;
      const mult = e.shiftKey ? 5 : 1;
      const next = clampSnap(latestRef.current.value + dir * step * mult, min, max, step);
      if (next !== latestRef.current.value) {
        latestRef.current.onChange(next);
        latestRef.current.onCommit?.(next);
      }
    };

    const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
      let next: number | null = null;
      const mult = e.shiftKey ? 5 : 1;
      if (e.key === "ArrowRight" || e.key === "ArrowUp") {
        next = clampSnap(value + step * mult, min, max, step);
      } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
        next = clampSnap(value - step * mult, min, max, step);
      } else if (e.key === "Home") {
        next = min;
      } else if (e.key === "End") {
        next = max;
      } else {
        return;
      }
      e.preventDefault();
      if (next !== value) {
        onChange(next);
        onCommit?.(next);
      }
    };

    const pct = ((Math.min(max, Math.max(min, value)) - min) / (max - min || 1)) * 100;

    if (orientation === "vertical") {
      const topPct = 100 - pct;
      const zeroPct = min < 0 && max > 0 ? ((max - 0) / (max - min)) * 100 : 100;
      return (
        <div
          ref={rootRef}
          className={`dw-vslider${dragging ? " dragging" : ""}`}
          role="slider"
          tabIndex={0}
          aria-label={ariaLabel}
          aria-orientation="vertical"
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={value}
          title="按住上下拖动（Shift 精细调节 · 滚轮微调 · 双击复位）"
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={finishDrag}
          onPointerCancel={finishDrag}
          onDoubleClick={handleDoubleClick}
          onWheel={handleWheel}
          onKeyDown={handleKeyDown}
        >
          <div ref={trackRef} className="dw-vslider-track">
            {min < 0 && max > 0 && (
              <div className="dw-vslider-zero" style={{ top: `${zeroPct}%` }} />
            )}
            <div
              className="dw-vslider-fill"
              style={{
                top: `${Math.min(topPct, zeroPct)}%`,
                height: `${Math.abs(topPct - zeroPct)}%`,
              }}
            />
            <div className="dw-vslider-thumb" style={{ top: `${topPct}%` }} />
          </div>
        </div>
      );
    }

    const showZero = bipolar && min < 0 && max > 0;
    const zeroPct = showZero ? ((0 - min) / (max - min)) * 100 : 0;

    return (
      <div
        ref={rootRef}
        className={`dw-slider${dragging ? " dragging" : ""}`}
        role="slider"
        tabIndex={0}
        aria-label={ariaLabel}
        aria-orientation="horizontal"
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        title="按住拖动（Shift 精细调节 · 滚轮微调 · 双击复位）"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        onDoubleClick={handleDoubleClick}
        onWheel={handleWheel}
        onKeyDown={handleKeyDown}
      >
        <div ref={trackRef} className="dw-slider-track">
          {showZero && <div className="dw-slider-zero" style={{ left: `${zeroPct}%` }} />}
          <div
            className="dw-slider-fill"
            style={
              showZero
                ? { left: `${Math.min(zeroPct, pct)}%`, width: `${Math.abs(pct - zeroPct)}%` }
                : { left: "0%", width: `${pct}%` }
            }
          />
          <div className="dw-slider-thumb" style={{ left: `${pct}%` }} />
        </div>
      </div>
    );
  }
);

export interface NumericBadgeProps {
  ariaLabel: string;
  value: number;
  min: number;
  max: number;
  step: number;
  decimals?: number;
  suffix?: string;
  signed?: boolean;
  compact?: boolean;
  onCommit: (value: number) => void;
}

export const NumericBadge: React.FC<NumericBadgeProps> = React.memo(
  ({
    ariaLabel,
    value,
    min,
    max,
    step,
    decimals = 1,
    suffix = "",
    signed = false,
    compact = false,
    onCommit,
  }) => {
    const [editing, setEditing] = useState(false);
    const [draft, setDraft] = useState("");
    const inputRef = useRef<HTMLInputElement | null>(null);
    const finishedRef = useRef(false);

    useEffect(() => {
      if (editing && inputRef.current) {
        inputRef.current.focus();
        inputRef.current.select();
      }
    }, [editing]);

    const rawFormatted = (v: number) => (decimals === 0 ? String(Math.round(v)) : v.toFixed(decimals));
    const displayText = `${signed && value > 0 ? "+" : ""}${rawFormatted(value)}${suffix}`;

    const startEditing = (initialChar?: string) => {
      finishedRef.current = false;
      setDraft(initialChar !== undefined ? initialChar : rawFormatted(value));
      setEditing(true);
    };

    const finishEditing = (commit: boolean) => {
      if (finishedRef.current) return;
      finishedRef.current = true;
      setEditing(false);
      if (commit) {
        const cleaned = draft.trim().replace(/[%dBxHz\s]/gi, "");
        const parsed = Number(cleaned);
        if (cleaned !== "" && Number.isFinite(parsed)) {
          onCommit(clampSnap(parsed, min, max, step));
        }
      }
    };

    if (editing) {
      return (
        <span className={`num-chip editing${compact ? " compact" : ""}`}>
          <input
            ref={inputRef}
            type="text"
            inputMode="decimal"
            aria-label={ariaLabel}
            className="num-chip-input"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => finishEditing(true)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                finishEditing(true);
              } else if (e.key === "Escape") {
                e.preventDefault();
                finishEditing(false);
              } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                e.preventDefault();
                const parsed = Number(draft.trim());
                const base = Number.isFinite(parsed) && draft.trim() !== "" ? parsed : value;
                const dir = e.key === "ArrowUp" ? 1 : -1;
                const next = clampSnap(base + dir * step * (e.shiftKey ? 5 : 1), min, max, step);
                setDraft(rawFormatted(next));
                onCommit(next);
              }
            }}
          />
        </span>
      );
    }

    return (
      <span
        className={`num-chip${compact ? " compact" : ""}`}
        tabIndex={0}
        role="button"
        aria-label={`${ariaLabel}：${displayText}，点击键盘输入`}
        title={`点击键盘输入数字（${min} ~ ${max}${suffix}，Enter 确认 / Esc 取消 / ↑↓ 微调）`}
        onClick={() => startEditing()}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            startEditing();
          } else if (/^[0-9.\-+]$/.test(e.key)) {
            e.preventDefault();
            startEditing(e.key);
          }
        }}
      >
        {displayText}
      </span>
    );
  }
);

export interface FreqInputProps {
  ariaLabel: string;
  value: number;
  min?: number;
  max?: number;
  onCommit: (hz: number) => void;
}

export const FreqInput: React.FC<FreqInputProps> = React.memo(
  ({ ariaLabel, value, min = 20, max = 20000, onCommit }) => {
    const [focused, setFocused] = useState(false);
    const [draft, setDraft] = useState(String(Math.round(value)));

    useEffect(() => {
      if (!focused) {
        setDraft(String(Math.round(value)));
      }
    }, [value, focused]);

    const commit = () => {
      const cleaned = draft.trim().replace(/[Hz\s]/gi, "");
      const parsed = Math.round(Number(cleaned));
      if (cleaned !== "" && Number.isFinite(parsed)) {
        const clamped = Math.min(max, Math.max(min, parsed));
        setDraft(String(clamped));
        if (clamped !== Math.round(value)) {
          onCommit(clamped);
        }
      } else {
        setDraft(String(Math.round(value)));
      }
    };

    return (
      <input
        type="text"
        inputMode="numeric"
        aria-label={ariaLabel}
        className="eq-freq-input tabular"
        title="输入中心频率 20~20000 Hz（Enter 确认 · Esc 取消 · ↑↓ 微调）"
        value={focused ? draft : String(Math.round(value))}
        onFocus={(e) => {
          setFocused(true);
          setDraft(String(Math.round(value)));
          e.currentTarget.select();
        }}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => {
          setFocused(false);
          commit();
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commit();
            e.currentTarget.blur();
          } else if (e.key === "Escape") {
            e.preventDefault();
            setDraft(String(Math.round(value)));
            setFocused(false);
            e.currentTarget.blur();
          } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
            e.preventDefault();
            const stepHz = e.shiftKey ? 100 : 10;
            const cur = Number(draft.trim()) || value;
            const next = Math.min(max, Math.max(min, Math.round(cur + (e.key === "ArrowUp" ? stepHz : -stepHz))));
            setDraft(String(next));
            onCommit(next);
          }
        }}
      />
    );
  }
);
