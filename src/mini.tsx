import { Canvas, cleanup, effect, keymap, signal, Text, token, View } from "nsh";
import { Session } from "refect-native";
import { OutputMenu } from "./controls";
import { copy } from "./copy";
import { status } from "./session";
import { setMini } from "./window";

const FRAME = 33;
const BARS = 24;

/** The compact window: a live dotted spectrum and a quick output picker. */
export function MiniScreen() {
  const levels = signal<number[]>(Array(BARS).fill(0));
  effect(() => {
    let live = true;
    const sample = () => {
      if (!live) return;
      const read = (Session as { spectrum?: () => number[] }).spectrum;
      const raw = read ? read() : [];
      levels.set(
        Array.from({ length: BARS }, (_, i) => {
          const value = raw[i];
          return Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 0;
        }),
      );
    };
    queueMicrotask(() => live && sample());
    const timer = setInterval(sample, FRAME);
    cleanup(() => {
      live = false;
      clearInterval(timer);
    });
  });
  effect(() => cleanup(keymap.bind("escape", () => setMini(false), { when: "notEditing" })));
  const now = () => status();
  return (
    <View class="flex-1 w-full h-full min-w-0 min-h-0 bg-background">
      <View class="relative flex-1 min-h-0 bg-card" accessibilityLabel={copy.spectrum}>
        <Canvas
          class="absolute inset-0"
          draw={(cx, { width, height }) => {
            cx.clearRect(0, 0, width, height);
            const data = levels();
            const padX = 8;
            const padY = 6;
            const innerW = Math.max(1, width - padX * 2);
            const innerH = Math.max(1, height - padY * 2);
            const step = innerW / BARS;
            const rows = Math.max(5, Math.min(18, Math.round(innerH / 9)));
            const pitchY = innerH / rows;
            const size = Math.max(1.5, Math.min(step * 0.32, pitchY * 0.42));
            const accent = token("accent");
            const idle = token("muted-foreground");
            for (let i = 0; i < BARS; i++) {
              const x = padX + (i + 0.5) * step;
              const level = data[i] ?? 0;
              for (let row = 0; row < rows; row++) {
                const y = padY + innerH - (row + 0.5) * pitchY;
                const lit = level >= (row + 0.5) / rows - 0.02;
                cx.globalAlpha = lit ? 0.96 : 0.1;
                cx.fillStyle = lit ? accent : idle;
                cx.fillRect(x - size / 2, y - size / 2, size, size);
              }
            }
            cx.globalAlpha = 1;
          }}
        />
      </View>
      <View class="h-10 shrink-0 flex-row items-center gap-2 border-t border-border bg-card px-2">
        <Text class="shrink-0 font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground">{copy.output}</Text>
        {now() ? (
          <OutputMenu status={now()!} compact class="min-w-0 flex-1 max-w-[280px]" />
        ) : (
          <Text class="text-xs text-muted-foreground">{copy.starting}</Text>
        )}
      </View>
    </View>
  );
}