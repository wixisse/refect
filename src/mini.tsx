import { Canvas, cleanup, effect, keymap, signal, Text, token, View } from "nsh";
import { Session } from "refect-native";
import { OutputMenu } from "./controls";
import { copy } from "./copy";
import { DotIcon, DotIconButton } from "./icons";
import { Dropdown } from "./menu";
import type { DropdownItem } from "./menu";
import { command, setBypass, status } from "./session";
import { setMini } from "./window";

const FRAME = 33;
const BARS = 24;

function MiniBypass() {
  const bypass = () => status()?.bypass ?? false;
  return (
    <View
      role="switch"
      accessibilityLabel={copy.bypassEqualizer}
      accessibilityState={{ checked: !bypass() }}
      class="h-8 shrink-0 flex-row overflow-hidden rounded-[4px] border-2 border-foreground"
      onPress={() => setBypass(!bypass())}
    >
      <View class={`w-8 items-center justify-center ${bypass() ? "bg-foreground" : "bg-card"}`}>
        <Text class={`font-mono text-[10px] font-semibold ${bypass() ? "text-background" : "text-muted-foreground"}`}>BYP</Text>
      </View>
      <View class={`w-8 items-center justify-center border-l border-foreground ${bypass() ? "bg-card" : "bg-accent"}`}>
        <Text class={`font-mono text-[10px] font-semibold ${bypass() ? "text-muted-foreground" : "text-accent-foreground"}`}>IN</Text>
      </View>
    </View>
  );
}

function PresetPicker() {
  const now = () => status();
  const current = () => now()?.preset ?? null;
  const items = (): DropdownItem[] => {
    const data = now();
    if (!data) return [];
    return data.library.map((preset) => ({
      key: `${preset.index}-${preset.file ?? preset.name}`,
      role: "menuitemradio" as const,
      label: preset.modified ? `${preset.name} *` : preset.name,
      checked: preset.active,
      onSelect: () => {
        if (preset.active) return;
        command(`mini-select-${preset.file ?? preset.name}`, { cmd: "select", name: preset.name, file: preset.file, catalog_id: preset.catalog_id });
      },
    }));
  };
  const label = () => {
    const data = current();
    if (!data) return copy.presets;
    return data.modified ? `${data.name} *` : data.name;
  };
  return (
    <View class="min-w-0 flex-1">
      <Dropdown
        align="start"
        items={items}
        trigger={
          <View
            role="button"
            accessibilityLabel={copy.presets}
            accessibilityValue={{ text: label() }}
            class="h-9 w-full min-w-0 flex-row items-center gap-2 rounded-[6px] border border-border bg-card px-3 hover:border-foreground"
          >
            <Text class="min-w-0 flex-1 truncate text-xs font-semibold text-foreground">{label()}</Text>
            <DotIcon glyph="chevronDown" small class="text-muted-foreground" />
          </View>
        }
      />
    </View>
  );
}

/** The compact window: preset and output selectors, a live mirrored spectrum and expand. */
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
    <View class="flex-1 w-full h-full min-w-0 min-h-0 bg-background p-2 gap-2">
      <View class="min-w-0 shrink-0 flex-row items-center gap-2">
        <PresetPicker />
        <View class="min-w-0 flex-1">
          {now() ? (
            <OutputMenu status={now()!} compact class="w-full" />
          ) : (
            <View class="h-9 items-center rounded-[6px] border border-border bg-card px-3">
              <Text class="text-xs text-muted-foreground">{copy.starting}</Text>
            </View>
          )}
        </View>
      </View>
      <View class="relative flex-1 min-h-0 overflow-hidden rounded-[6px] border border-border bg-card" accessibilityLabel={copy.spectrum}>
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
            const accent = token("accent");
            cx.fillStyle = accent;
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
      <View class="min-w-0 shrink-0 flex-row items-center justify-between">
        <MiniBypass />
        <DotIconButton glyph="expand" label={copy.fullMode} onPress={() => setMini(false)} />
      </View>
    </View>
  );
}