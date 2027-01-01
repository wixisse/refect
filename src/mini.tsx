import { Canvas, cleanup, computed, effect, keymap, Text, token, untracked, View, windowSize } from "nsh";
import { TitleBar } from "nsh/base";
import { Equalizer } from "refect-native";
import { WindowBarControls, chromeOS, customChrome } from "./chrome";
import { LevelMeter, OutputMenu } from "./controls";
import { copy, KINDS } from "./copy";
import { signed } from "./format";
import { DotIcon, DotIconButton } from "./icons";
import { command, preview, rate, setAb, setBass, setBypass, setDynamics, setNoiseMode, setOutputStage, setPreamp, setSpatial, status } from "./session";
import type { NoiseMode } from "./session";
import { miniPinned, setMini, setMiniPinned } from "./window";

const GAIN = 24;

function stepPreset(delta: number) {
  const now = untracked(status);
  if (!now) return;
  const listed = now.preset_list.shown.flatMap((index) => now.library.find((preset) => preset.index === index) ?? []);
  if (!listed.length) return;
  const at = listed.findIndex((preset) => preset.active);
  const index = at < 0 ? (delta > 0 ? 0 : listed.length - 1) : (at + delta + listed.length) % listed.length;
  const next = listed[index];
  if (!next || next.active) return;
  command(`mini-select-${next.file ?? next.name}`, { cmd: "select", name: next.name, file: next.file, catalog_id: next.catalog_id });
  preview(null);
}

function stepPreamp(delta: number) {
  const now = untracked(status);
  if (!now) return;
  const value = Math.min(GAIN, Math.max(-GAIN, Math.round((now.preset.preamp + delta) * 10) / 10));
  if (value !== now.preset.preamp) setPreamp(value);
}

function MiniBypass() {
  const bypass = () => status()?.bypass ?? false;
  return (
    <View
      role="switch"
      accessibilityLabel={copy.bypassEqualizer}
      accessibilityState={{ checked: !bypass() }}
      class="h-9 shrink-0 flex-row overflow-hidden rounded-[4px] border-2 border-foreground"
      onPress={() => setBypass(!bypass())}
    >
      <View class={`w-9 items-center justify-center ${bypass() ? "bg-foreground" : "bg-card"}`}>
        <Text class={`font-mono text-[11px] font-semibold ${bypass() ? "text-background" : "text-muted-foreground"}`}>BYP</Text>
      </View>
      <View class={`w-9 items-center justify-center border-l border-foreground ${bypass() ? "bg-card" : "bg-accent"}`}>
        <Text class={`font-mono text-[11px] font-semibold ${bypass() ? "text-muted-foreground" : "text-accent-foreground"}`}>IN</Text>
      </View>
    </View>
  );
}

function MiniAb() {
  const ab = () => status()?.ab;
  if (!ab()) {
    return (
      <View
        role="button"
        accessibilityLabel={copy.ab}
        class="h-9 shrink-0 items-center justify-center rounded-[4px] border-2 border-muted-foreground bg-card px-3 hover:bg-muted active:border-primary active:bg-primary active:text-primary-foreground"
        onPress={() => setAb({ active: true })}
      >
        <Text class="font-mono text-[11px] font-semibold text-foreground">A/B</Text>
      </View>
    );
  }
  return (
    <View class="h-9 shrink-0 flex-row items-center gap-1">
      <View role="group" accessibilityLabel={copy.ab} class="h-9 flex-row overflow-hidden rounded-[4px] border-2 border-foreground bg-card">
        {[0, 1].map((slot) => {
          const on = () => ab()!.slot === slot;
          const label = slot === 0 ? "A" : "B";
          return (
            <View
              role="button"
              accessibilityLabel={`${copy.ab} ${label}`}
              class={`w-8 items-center justify-center ${slot > 0 ? "border-l border-border" : ""} ${on() ? "bg-foreground" : "bg-card hover:bg-muted"}`}
              onPress={() => setAb({ slot: slot === 0 ? "a" : "b" })}
            >
              <Text class={`font-mono text-xs font-semibold ${on() ? "text-background" : "text-muted-foreground"}`}>{label}</Text>
            </View>
          );
        })}
      </View>
      <DotIconButton small glyph="close" label={copy.abStop} onPress={() => setAb({ stop: true })} />
    </View>
  );
}

function MiniPreamp() {
  const now = () => status();
  return (
    <View
      class="h-9 min-w-0 flex-row items-center gap-1.5"
      onWheel={(e) => {
        if (e.delta.y !== 0) stepPreamp(e.delta.y < 0 ? 0.5 : -0.5);
      }}
    >
      <Text class="font-mono text-[10px] uppercase tracking-wider text-muted-foreground">{copy.preamp}</Text>
      <DotIconButton small glyph="minus" label={copy.preampDown} onPress={() => stepPreamp(-0.5)} />
      <Text class="w-14 text-center text-xs font-semibold text-foreground tabular-nums">{signed(now()?.preset.preamp ?? 0)} dB</Text>
      <DotIconButton small glyph="plus" label={copy.preampUp} onPress={() => stepPreamp(0.5)} />
      {now()?.auto_preamp && (
        <Text class="font-mono text-[9px] font-semibold uppercase tracking-wider text-accent" accessibilityLabel={copy.autoPreamp}>AUTO</Text>
      )}
    </View>
  );
}

function noiseText(mode: NoiseMode) {
  switch (mode) {
    case "anc": return copy.noiseAnc;
    case "transparency": return copy.noiseTransparency;
    case "adaptive": return copy.noiseAdaptive;
    default: return copy.noiseOff;
  }
}

function MiniNoise() {
  const control = () => status()!.noise_control!;
  const cycle = () => {
    const now = untracked(control);
    const list = now.modes;
    if (list.length < 2) return;
    const at = Math.max(0, list.indexOf(now.mode));
    const next = list[(at + 1) % list.length];
    if (next && next !== now.mode) setNoiseMode(next);
  };
  return (
    <View
      role="button"
      accessibilityLabel={`${copy.noiseControl}: ${noiseText(control().mode)}`}
      accessibilityValue={{ text: noiseText(control().mode) }}
      class="h-8 min-w-0 flex-row items-center gap-1.5 rounded-[4px] border border-border bg-card px-2.5 hover:border-foreground"
      onPress={cycle}
    >
      <View class="size-2 shrink-0 rounded-full bg-accent" />
      <Text class="min-w-0 truncate font-mono text-[10px] font-semibold uppercase tracking-wider text-foreground">{noiseText(control().mode)}</Text>
    </View>
  );
}

function MiniPinButton() {
  const pinned = () => miniPinned();
  return (
    <View
      role="switch"
      accessibilityLabel={copy.keepOnTop}
      accessibilityState={{ checked: pinned() }}
      class={`size-6 shrink-0 items-center justify-center rounded-[4px] border-2 ${pinned() ? "border-accent bg-accent text-accent-foreground" : "border-muted-foreground bg-card text-muted-foreground"}`}
      onPress={() => setMiniPinned(!pinned())}
    >
      <DotIcon glyph="pin" small />
    </View>
  );
}

function MiniCurve() {
  const points = computed(() => {
    const now = status();
    if (!now) return [] as number[];
    try {
      const freqs = Array.from({ length: 33 }, (_, i) => 20 * 1000 ** (i / 32));
      const values = now.preset.bands.flatMap((b) => [b.freq, b.gain, b.q, KINDS.findIndex((kind) => kind.key === b.kind_key)]);
      return Equalizer.response(now.bypass ? 0 : now.preset.preamp, values, freqs, rate());
    } catch {
      return [] as number[];
    }
  });
  return (
    <View class="gap-1">
      <Text class="font-mono text-[9px] font-medium uppercase tracking-wider text-muted-foreground">LIVE CURVE</Text>
      <View class="h-14 overflow-hidden rounded-[4px] border border-border bg-card">
        <Canvas
          class="h-full w-full"
          draw={(cx, { width, height }) => {
            cx.clearRect(0, 0, width, height);
            cx.fillStyle = token("border");
            cx.fillRect(0, height / 2, width, 1);
            const data = points();
            if (data.length < 2) return;
            const span = 20;
            cx.beginPath();
            data.forEach((db, i) => {
              const x = (i / (data.length - 1)) * width;
              const y = height / 2 - (Math.max(-span, Math.min(span, db)) / span) * (height / 2 - 4);
              if (i === 0) cx.moveTo(x, y);
              else cx.lineTo(x, y);
            });
            cx.strokeStyle = token(status()?.bypass ? "muted-foreground" : "accent");
            cx.lineWidth = 2;
            cx.lineJoin = "round";
            cx.stroke();
          }}
        />
      </View>
    </View>
  );
}

function MiniStage(props: { label: string; on: boolean; onPress: () => void }) {
  return (
    <View
      role="switch"
      accessibilityLabel={props.label}
      accessibilityState={{ checked: props.on }}
      class={`h-8 min-w-0 flex-1 flex-row items-center justify-center gap-1.5 rounded-[4px] border-2 px-1.5 ${props.on ? "border-accent bg-accent" : "border-border bg-card hover:border-foreground"}`}
      onPress={props.onPress}
    >
      <View class={`size-2 shrink-0 rounded-full ${props.on ? "bg-accent-foreground" : "bg-muted-foreground"}`} />
      <Text class={`min-w-0 truncate font-mono text-[9px] font-semibold uppercase tracking-wider ${props.on ? "text-accent-foreground" : "text-muted-foreground"}`}>{props.label}</Text>
    </View>
  );
}

function MiniStages() {
  const toggle = (kind: "dynamics" | "bass" | "spatial" | "output") => {
    const now = untracked(status);
    if (!now) return;
    if (kind === "dynamics") setDynamics({ enabled: !now.dynamics.enabled });
    else if (kind === "bass") setBass({ enabled: !now.bass.enabled });
    else if (kind === "spatial") setSpatial({ enabled: !now.spatial.enabled });
    else setOutputStage({ enabled: !now.output_stage.enabled });
  };
  const now = () => status()!;
  return (
    <View class="gap-1.5">
      <View class="flex-row gap-1.5">
        <MiniStage label={copy.dynamics} on={now().dynamics.enabled} onPress={() => toggle("dynamics")} />
        <MiniStage label={copy.bass} on={now().bass.enabled} onPress={() => toggle("bass")} />
      </View>
      <View class="flex-row gap-1.5">
        <MiniStage label={copy.spatial} on={now().spatial.enabled} onPress={() => toggle("spatial")} />
        <MiniStage label={copy.outputStage} on={now().output_stage.enabled} onPress={() => toggle("output")} />
      </View>
    </View>
  );
}

/** The compact window: preset switching, quick sound controls and live meters. */
export function MiniScreen() {
  effect(() => {
    const remove = [
      keymap.bind("escape", () => setMini(false), { when: "notEditing" }),
      keymap.bind(
        {
          space: () => {
            const now = untracked(status);
            if (now) setBypass(!now.bypass);
          },
          "[": () => stepPreset(-1),
          "]": () => stepPreset(1),
          plus: () => stepPreamp(0.5),
          minus: () => stepPreamp(-0.5),
        },
        { when: "notEditing" },
      ),
    ];
    cleanup(() => remove.forEach((unbind) => unbind()));
  });
  const now = () => status();
  const os = chromeOS();
  const middle = os === "macos" ? "pl-1 pr-3" : os === "windows" ? "pl-3 pr-1" : "px-3";
  const bar = os === null ? "h-12" : "h-11";
  const wide = computed(() => windowSize().width >= 540);
  const roomy = computed(() => windowSize().width >= 460);
  const chain = computed(() => status()?.library.some((preset) => preset.active && preset.chain) ?? false);
  const dim = () => (now()?.bypass ? "opacity-50" : "");
  return (
    <View class="flex-1 w-full h-full min-w-0 min-h-0 pb-3 gap-2">
      {(now() || customChrome) && (
        <TitleBar class={`${bar} w-full shrink-0 border-b border-border bg-card`}>
          {os === "macos" && <WindowBarControls />}
          <View class={`flex-1 min-w-0 h-full flex-row items-center gap-1.5 ${middle}`}>
            {now() && (
              <>
                <DotIconButton small glyph="arrowLeft" label={copy.previousPreset} onPress={() => stepPreset(-1)} />
                <DotIconButton small glyph="arrowRight" label={copy.nextPreset} onPress={() => stepPreset(1)} />
                <View class="min-w-0 flex-1 flex-row items-center gap-1.5">
                  <Text class="min-w-0 shrink font-dot text-lg leading-6 font-black tracking-[0.02em] text-foreground truncate">{now()!.preset.name}</Text>
                  {roomy() && chain() && (
                    <View class="h-4 shrink-0 items-center justify-center rounded-[2px] border border-accent bg-accent px-1">
                      <Text class="font-mono text-[8px] font-semibold uppercase tracking-wider text-accent-foreground">{copy.chainBadge}</Text>
                    </View>
                  )}
                </View>
                {os !== null && <MiniPinButton />}
                <DotIconButton small glyph="maximize" label={copy.fullMode} onPress={() => setMini(false)} />
              </>
            )}
          </View>
          {os === "windows" && <WindowBarControls />}
        </TitleBar>
      )}
      {now() ? (
        <View class="flex-1 min-h-0 min-w-0 px-3">
          {wide() ? (
            <View class="flex-1 min-h-0 min-w-0 flex-row gap-3">
              <View class="flex-1 min-w-0 min-h-0 gap-2">
                <View class="flex-row flex-wrap items-center gap-2">
                  <MiniBypass />
                  <View class={`h-9 flex-row items-center ${dim()}`}>
                    <MiniAb />
                  </View>
                  <View class={`min-w-[96px] flex-1 h-9 justify-center ${dim()}`}>
                    <OutputMenu status={now()!} compact class="w-full max-w-[220px]" />
                  </View>
                </View>
                <View class={`flex-row flex-wrap items-center gap-x-3 gap-y-1 ${dim()}`}>
                  <MiniPreamp />
                  {now()!.noise_control && <MiniNoise />}
                </View>
                <View class={`flex-1 min-h-0 justify-center ${dim()}`}>
                  <LevelMeter fill segments={28} />
                </View>
              </View>
              <View class={`w-[206px] shrink-0 min-h-0 gap-2 border-l border-border pl-3 ${dim()}`}>
                <MiniCurve />
                <MiniStages />
              </View>
            </View>
          ) : (
            <View class="flex-1 min-h-0 gap-2">
              <View class="flex-row flex-wrap items-center gap-2">
                <MiniBypass />
                <View class={`h-9 flex-row items-center ${dim()}`}>
                  <MiniAb />
                </View>
                <View class={`min-w-[96px] flex-1 h-9 justify-center ${dim()}`}>
                  <OutputMenu status={now()!} compact class="w-full max-w-[220px]" />
                </View>
              </View>
              <View class={`flex-row flex-wrap items-center gap-x-3 gap-y-1 ${dim()}`}>
                <MiniPreamp />
                {now()!.noise_control && <MiniNoise />}
              </View>
              <View class={`flex-1 min-h-0 justify-center ${dim()}`}>
                <LevelMeter fill segments={24} />
              </View>
            </View>
          )}
        </View>
      ) : (
        <View class="flex-1 items-center justify-center">
          <Text class="text-muted-foreground">{copy.starting}</Text>
        </View>
      )}
    </View>
  );
}