import { Canvas, cleanup, effect, keymap, signal, Text, token, View } from "nsh";
import { Session } from "refect-native";
import { OutputMenu } from "./controls";
import { copy } from "./copy";
import { DotIconButton } from "./icons";
import { status } from "./session";
import { setMini } from "./window";

const FRAME = 33;
const BARS = 24;

/** The compact window: a flat live spectrum visualiser with output picker and expand. */
export function MiniScreen() {
  const levels = signal<number[]>(Array(BARS).fill(0));
  let held = Array(BARS).fill(0);
  effect(() => {
    let live = true;
    const sample = () => {
      if (!live) return;
      const read = (Session as { spectrum?: () => number[] }).spectrum;
      const raw = read ? read() : [];
      const next = held.map((previous, i) => {
        const value = raw[i];
        const level = Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 0;
        return Math.max(level, previous * 0.82);
      });
      held = next;
      levels.set(next);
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
      <View class="relative flex-1 min-h-0" accessibilityLabel={copy.spectrum}>
        <Canvas
          class="absolute inset-0"
          draw={(cx, { width, height }) => {
            cx.clearRect(0, 0, width, height);
            const data = levels();
            const centerY = height / 2;
            cx.fillStyle = token("border");
            cx.fillRect(0, Math.round(centerY), width, 1);
            const padX = 14;
            const innerW = Math.max(1, width - padX * 2);
            const step = innerW / BARS;
            const barW = Math.max(1.5, Math.min(4, step * 0.28));
            const half = Math.max(4, centerY - 8);
            cx.fillStyle = token("accent");
            for (let i = 0; i < BARS; i++) {
              const x = padX + (i + 0.5) * step - barW / 2;
              const level = data[i] ?? 0;
              const h = Math.max(1.2, level * half);
              cx.globalAlpha = 0.55 + 0.45 * Math.min(1, level * 2);
              cx.beginPath();
              cx.roundRect(x, centerY - h, barW, h * 2, barW / 2);
              cx.fill();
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
        <DotIconButton glyph="maximize" label={copy.fullMode} onPress={() => setMini(false)} />
      </View>
    </View>
  );
}