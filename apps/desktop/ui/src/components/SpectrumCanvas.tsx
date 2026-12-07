import { useEffect, useRef } from "react";

interface SpectrumCanvasProps {
  bandsRef: React.MutableRefObject<number[]>;
  active: boolean;
}

const BAND_LABELS = ["63", "115", "214", "397", "735", "1.4k", "2.5k", "4.7k", "8.6k", "16k"];

export function SpectrumCanvas({ bandsRef, active }: SpectrumCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const peaksRef = useRef<number[]>(new Array(10).fill(0));

  useEffect(() => {
    let rafId = 0;
    const render = () => {
      const canvas = canvasRef.current;
      if (canvas) {
        const dpr = window.devicePixelRatio || 1;
        const rect = canvas.getBoundingClientRect();
        const w = Math.max(100, Math.round(rect.width * dpr));
        const h = Math.max(50, Math.round(rect.height * dpr));
        if (canvas.width !== w || canvas.height !== h) {
          canvas.width = w;
          canvas.height = h;
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.clearRect(0, 0, w, h);
          const bands = bandsRef.current;
          const peaks = peaksRef.current;
          const count = 10;
          const padX = 12 * dpr;
          const padTop = 8 * dpr;
          const padBottom = 16 * dpr;
          const usableW = w - padX * 2;
          const usableH = h - padTop - padBottom;
          const gap = 8 * dpr;
          const barW = Math.max(6 * dpr, (usableW - gap * (count - 1)) / count);

          // Subtle horizontal dB grid lines
          ctx.strokeStyle = "rgba(128, 134, 150, 0.14)";
          ctx.lineWidth = 1 * dpr;
          for (let g = 1; g <= 3; g++) {
            const gy = padTop + (usableH * g) / 4;
            ctx.beginPath();
            ctx.moveTo(padX, gy);
            ctx.lineTo(w - padX, gy);
            ctx.stroke();
          }

          const grad = ctx.createLinearGradient(0, padTop, 0, padTop + usableH);
          if (active) {
            grad.addColorStop(0, "#fe566a");
            grad.addColorStop(0.55, "#e63462");
            grad.addColorStop(1, "#742834");
          } else {
            grad.addColorStop(0, "rgba(120,126,140,0.4)");
            grad.addColorStop(1, "rgba(120,126,140,0.15)");
          }

          ctx.font = `${9.5 * dpr}px "JetBrains Mono", Consolas, monospace`;
          ctx.textAlign = "center";

          for (let i = 0; i < count; i++) {
            const val = Math.max(0, Math.min(1, bands[i] ?? 0));
            if (val >= peaks[i]) {
              peaks[i] = val;
            } else {
              peaks[i] = Math.max(val, peaks[i] - 0.012);
            }

            const x = padX + i * (barW + gap);
            const barH = Math.max(2 * dpr, val * usableH);
            const y = padTop + usableH - barH;

            ctx.fillStyle = grad;
            ctx.beginPath();
            ctx.roundRect(x, y, barW, barH, [3 * dpr, 3 * dpr, 0, 0]);
            ctx.fill();

            // Peak-hold cap
            if (active && peaks[i] > 0.04) {
              const py = padTop + usableH - peaks[i] * usableH;
              ctx.fillStyle = "#ff7b93";
              ctx.fillRect(x, py - 2 * dpr, barW, 2 * dpr);
            }

            ctx.fillStyle = "rgba(158, 163, 176, 0.75)";
            ctx.fillText(BAND_LABELS[i], x + barW / 2, h - 4 * dpr);
          }
        }
      }
      rafId = requestAnimationFrame(render);
    };
    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, [bandsRef, active]);

  return (
    <div className="spectrum-wrap" aria-label="10段实时频谱显示">
      <canvas ref={canvasRef} />
    </div>
  );
}
