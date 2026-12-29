import { Canvas, cleanup, effect, reduceMotion, signal, View } from "nsh";
import { shown } from "./window";

const FRAME_MS = 250;
const STEP = 6;

type Particle = {
  x: number;
  y: number;
  size: number;
  vx: number;
  vy: number;
  phase: number;
  rate: number;
  color: string;
};

const COLORS = ["#ffb15c", "#ff7a59", "#ffd166", "#5ed6c4", "#b48cff", "#ff8fc7"];

function makeParticles(): Particle[] {
  let seed = 0x51f15e;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  const cells: [number, number][] = [];
  const cols = 6;
  const rows = 4;
  for (let row = 0; row < rows; row++) for (let col = 0; col < cols; col++) cells.push([col, row]);
  for (let i = cells.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [cells[i], cells[j]] = [cells[j], cells[i]];
  }
  return cells.map(([col, row]) => ({
    x: (col + 0.15 + rand() * 0.7) / cols,
    y: (row + 0.15 + rand() * 0.7) / rows,
    size: 1.7 + rand() * 2.3,
    vx: (rand() * 2 - 1) * 0.0075,
    vy: (rand() * 2 - 1) * 0.006,
    phase: rand() * Math.PI * 2,
    rate: 0.25 + rand() * 0.5,
    color: COLORS[Math.floor(rand() * COLORS.length)],
  }));
}

const PARTICLES = makeParticles();
const LAYERS: readonly [number, number][] = [
  [3.7, 0.055],
  [2.1, 0.12],
  [0.95, 0.55],
];

/** Soft, blurred coloured particles drifting behind the main window. */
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
          for (const p of PARTICLES) {
            const x = ((((p.x + p.vx * t) % 1) + 1) % 1) * width;
            const y = ((((p.y + p.vy * t) % 1) + 1) % 1) * height;
            const pulse = 0.72 + 0.28 * Math.sin(t * p.rate + p.phase);
            const radius = p.size * (0.86 + 0.14 * pulse);
            cx.fillStyle = p.color;
            for (const [scale, alpha] of LAYERS) {
              cx.globalAlpha = alpha * pulse;
              cx.beginPath();
              cx.arc(x, y, radius * scale, 0, Math.PI * 2);
              cx.fill();
            }
          }
          cx.globalAlpha = 1;
        }}
      />
    </View>
  );
}
