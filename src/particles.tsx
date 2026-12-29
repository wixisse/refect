import { Canvas, cleanup, effect, reduceMotion, signal, token, View } from "nsh";
import { shown } from "./window";

const FRAME_MS = 250;
const STEP = 60;

/** A very soft dot-field behind the main window, following the same slow wave as the site hero. */
export function ParticleBackdrop() {
  const drift = signal(0);
  effect(() => {
    if (!shown() || reduceMotion()) {
      drift.set(0);
      return;
    }
    let seconds = 0;
    const timer = setInterval(() => {
      seconds = (seconds + FRAME_MS / 1000) % 3600;
      drift.set(seconds);
    }, FRAME_MS);
    cleanup(() => clearInterval(timer));
  });
  return (
    <View class="absolute inset-0" style={{ pointerEvents: "none" }}>
      <Canvas
        class="absolute inset-0"
        draw={(cx, { width, height }) => {
          if (width < 2 || height < 2) return;
          const t = reduceMotion() ? 0 : drift();
          cx.clearRect(0, 0, width, height);
          const cols = Math.ceil(width / STEP) + 1;
          const rows = Math.ceil(height / STEP) + 1;
          cx.fillStyle = token("muted-foreground");
          for (let c = 0; c < cols; c++) {
            const x = c * STEP + STEP * 0.5;
            const u = x / width;
            const wave = 0.18 + 0.22 * (0.5 + 0.5 * Math.sin(u * 8.5 + t * 0.65)) + 0.12 * (0.5 + 0.5 * Math.sin(u * 19 - t * 0.9 + 1.2));
            const activeRows = wave * rows;
            for (let r = 0; r < rows; r++) {
              const fromBottom = rows - 1 - r + 0.5;
              const active = fromBottom <= activeRows;
              const cap = active && fromBottom > activeRows - 0.95;
              const y = r * STEP + STEP * 0.5;
              const size = cap ? 3 : 2;
              cx.globalAlpha = cap ? 0.24 : active ? 0.125 : 0.04;
              cx.fillRect(x - size / 2, y - size / 2, size, size);
            }
          }
          cx.globalAlpha = 1;
        }}
      />
    </View>
  );
}
