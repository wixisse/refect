import { computed, cleanup, effect, keymap, List, platform, Scroll, signal, Text, untracked, View, windowSize } from "nsh";
import type { MouseEvent as NshMouseEvent, ViewProps, ViewRef } from "nsh";
import { BypassToggle } from "ely/audio";
import { AbControl, LevelMeter, OutputMenu } from "./controls";
import { Button, DropdownMenu, Fader, Knob, SegmentedControl, Switch, VolumeControl } from "ely/ui";
import { copy, KINDS } from "./copy";
import { stageMeters, watchStageMeters } from "./meters";
import { Underline } from "./underline";
import { Curve } from "./curve";
import { hertz, shortHertz, signed } from "./format";
import { DotIcon, DotIconButton } from "./icons";
import { Dropdown } from "./menu";
import type { DropdownItem } from "./menu";
import { Checkup } from "./checkup";
import { Library } from "./library";
import { DeleteDialog, endNaming, Naming, PresetActions, Sidebar } from "./presets";
import { appKey, canRedo, canUndo, editBand, failuresOf, redoEdit, refused, resetBandGain, setAb, setApp, setAutoOutput, setBass, setBypass, setDynamics, setLook, setNoiseMode, setOutput, setOutputStage, setPreamp, setSpatial, settled, status, undoEdit } from "./session";
import { NoticeHost } from "./notice";
import { Palette, paletteOpen, shortcutsOpen, togglePalette, toggleShortcuts } from "./palette";
import type { App, Band, BassSettings, DynamicsSettings, NoiseControl, NoiseMode, OutputSettings, SpatialSettings, Status } from "./session";
import { Settings } from "./settings";
import { drawer, deleting, mini, miniPinned, page, setMini, setMiniPinned, show } from "./window";
import { Docked, Drawer, narrow, SIDEBAR, slideNext } from "./slide";

/** The least room, in points, that the faders and the dials fit in side by side, and the curve and the apps. */
const ONE_ROW = 880;
const BESIDE = 640;
/** Hovering the hidden sidebar's left edge for this long reveals it, then leaving hides it again. */
const HOVER_EDGE = 16;
const HOVER_OPEN = 450;
const HOVER_CLOSE = 350;
const GAIN = 24;
const LOG_LOW = Math.log10(20);
const LOG_HIGH = Math.log10(20000);

/** The value a wheel notch asks for: a wheel notch counts one, a touchpad counts by points. */
function wheelTurns(e: { delta: { x: number; y: number }; deltaMode: "points" | "lines" }): number {
  return (e.deltaMode === "lines" ? e.delta.y : e.delta.y / 24) + e.delta.x / 24;
}

/** The value a wheel over a control asks for, counted from `value` in `step` turns. */
function wheeled(value: number, step: number, e: Parameters<NonNullable<ViewProps["onWheel"]>>[0]): number {
  return value - wheelTurns(e) * step;
}

function Dial(props: { label: string; value: number; min: number; max: number; step: number; shown: string; wheel?: number; onChange: (value: number) => void }) {
  const notch = () => props.wheel ?? (props.step || 0.02);
  return (
    <View
      class="items-center gap-3"
      onWheel={(e) => {
        const value = wheeled(props.value, notch(), e);
        if (value >= props.min && value <= props.max && value !== props.value) props.onChange(Math.min(props.max, Math.max(props.min, value)));
      }}
    >
      <Knob label={props.label} value={props.value} min={props.min} max={props.max} step={props.step} onChange={(e) => props.onChange(e.value)} />
      <Text class="text-sm font-semibold text-foreground tabular-nums">{props.shown}</Text>
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
    </View>
  );
}

/** The A/B comparison: one compact button while it is off, the two slots and a stop while it is on. */
function Header(props: { status: Status; narrow: boolean; onSidebar: (() => void) | null }) {
  const creating = computed(() => props.status.creating);
  const tiny = computed(() => windowSize().width < 520 || windowSize().height < 380);
  const playing = () => (
    <View class={props.narrow ? (tiny() ? "gap-3" : "gap-4") : "shrink-0 gap-3 items-end"}>
      <View class={props.narrow ? "flex-row flex-wrap items-center justify-between gap-x-4 gap-y-3" : "flex-row items-start gap-6"}>
        <View class={props.narrow ? "min-w-0 shrink-0" : "shrink-0"}>
          <OutputMenu status={props.status} compact={tiny()} class={tiny() ? "max-w-[180px]" : ""} />
        </View>
        <View class={props.narrow ? "w-40 shrink-0" : "shrink-0"}>
          <BypassToggle name="Refect" checked={!props.status.bypass} onChange={(e) => setBypass(!e.active)} />
        </View>
        <AbControl status={props.status} />
        <View class="h-12 flex-row items-center gap-2">
          {mini() && platform.os !== "linux" && (
            <View
              role="switch"
              accessibilityLabel={copy.keepOnTop}
              accessibilityState={{ checked: miniPinned() }}
              class={`size-8 shrink-0 items-center justify-center rounded-[4px] border-2 ${miniPinned() ? "border-accent bg-accent text-accent-foreground" : "border-muted-foreground bg-card text-muted-foreground"}`}
              onPress={() => setMiniPinned(!untracked(miniPinned))}
            >
              <DotIcon glyph="pin" />
            </View>
          )}
          <DotIconButton
            glyph={mini() ? "restore" : "mini"}
            label={mini() ? copy.fullMode : copy.miniMode}
            onPress={() => setMini(!untracked(mini))}
          />
        </View>
      </View>
      <LevelMeter />
    </View>
  );
  return (
    <View class={props.narrow ? (tiny() ? "group gap-4" : "group gap-6") : "group min-h-24 flex-row items-start gap-9"}>
      <View class={props.narrow ? "min-w-0 flex-row items-start gap-3" : "min-w-0 flex-1 flex-row items-start gap-3"}>
        {props.onSidebar && (
          <View class={props.narrow ? "h-12 justify-center" : "h-8 justify-center"}>
            <DotIconButton glyph="menu" label={copy.showSidebar} onPress={props.onSidebar} />
          </View>
        )}
        {creating() ? (
          <Naming />
        ) : (
          <View class={props.narrow ? "min-w-0 flex-1 flex-row gap-3" : "min-w-0 flex-1 gap-3"}>
            <View class={props.narrow ? "min-w-0 flex-1 flex-row items-center gap-3" : "min-w-0 flex-row items-center gap-6"}>
              <View class="min-w-0 gap-1">
                <Text class="min-w-0 max-w-full font-dot text-2xl leading-8 font-black tracking-[0.02em] text-foreground truncate">{props.status.preset.name}</Text>
                <Underline active />
              </View>
            </View>
            <PresetActions status={props.status} narrow={props.narrow} />
          </View>
        )}
      </View>
      {playing()}
    </View>
  );
}

/** `VolumeControl` keeps a mute of its own, off at first; `base` is the real mute that stands for. */
function Volume(props: { app: App; onStale: () => void }) {
  const key = appKey(untracked(() => props.app.id));
  const base = signal(untracked(() => props.app.mute));
  const pressed = signal(false);
  const real = () => (props.app.mute ? 0 : props.app.volume);
  const level = computed<number>((last) => (last === undefined || settled(key) ? real() : last));
  const names = () => [copy.appMute(props.app.name), copy.appUnmute(props.app.name)];
  effect(() => {
    if (settled(key) && (base() ? pressed() || !props.app.mute : pressed() !== props.app.mute)) queueMicrotask(props.onStale);
  });
  return (
    <View
      onWheel={(e) => {
        const volume = Math.round(wheeled(level(), 0.05, e) * 100) / 100;
        if (volume >= 0 && volume <= 1 && volume !== level()) setApp(props.app.id, untracked(base) ? { volume, mute: false } : { volume });
      }}
    >
      <VolumeControl
        label={copy.appVolume(props.app.name)}
        value={level()}
        mute={names()[base() ? 1 : 0]}
        unmute={names()[base() ? 0 : 1]}
        size="small"
        onChange={(e) => {
          const muted = untracked(() => base() !== pressed());
          setApp(props.app.id, muted ? { volume: e.value, mute: false } : { volume: e.value });
          base.set(false);
          pressed.set(false);
        }}
        onMute={(e) => {
          setApp(props.app.id, { mute: untracked(base) !== e.muted });
          pressed.set(e.muted);
        }}
      />
    </View>
  );
}

function AppVolume(props: { app: App }) {
  const stale = signal(0);
  const failures = failuresOf(appKey(untracked(() => props.app.id)));
  const renew = () => stale.set(untracked(stale) + 1);
  return (
    <View class="gap-1">
      <Text class="text-xs text-muted-foreground truncate">{props.app.name}</Text>
      {[[stale(), failures()]].map(() => <Volume app={props.app} onStale={renew} />)}
    </View>
  );
}

function Apps(props: { status: Status; beside: boolean }) {
  const ids = computed(() => JSON.stringify(props.status.apps.map((app) => app.id)));
  const beside = untracked(() => props.beside);
  const shown = (id: number) => untracked(() => props.status.apps.find((app) => app.id === id)!);
  return (
    <View class={props.beside ? "w-56 gap-6" : "gap-6"}>
      <Text class="text-lg font-semibold text-foreground">{copy.apps}</Text>
      <List
        class={beside ? "flex-1" : ""}
        viewport={beside ? "own" : "parent"}
        contentClass="gap-6"
        fadingEdgeLength={24}
        each={JSON.parse(ids()) as number[]}
        keyExtractor={String}
        empty={<Text class="text-sm text-muted-foreground">{copy.appsEmpty}</Text>}
      >
        {(row) => {
          const id = computed(() => row());
          return (
            <View>
              {[id()].map((id) => {
                const app = computed<App>((last) => props.status.apps.find((a) => a.id === id) ?? last ?? shown(id));
                return <AppVolume app={app()} />;
              })}
            </View>
          );
        }}
      </List>
    </View>
  );
}

function BandFader(props: { band: Band; selected: boolean; onSelect: () => void }) {
  return (
    <View
      class="items-center gap-3"
      onWheel={(e) => {
        if (props.band.kind_key === "off") return;
        const gain = Math.round(wheeled(props.band.gain, 0.5, e) * 10) / 10;
        if (gain >= -GAIN && gain <= GAIN && gain !== props.band.gain) {
          props.onSelect();
          editBand(props.band.index, { gain });
        }
      }}
    >
      <Fader
        label={copy.bandGain(props.band.index, hertz(props.band.freq))}
        value={props.band.gain}
        min={-GAIN}
        max={GAIN}
        step={0.1}
        size="small"
        variant={props.selected ? "accent" : "outline"}
        disabled={props.band.kind_key === "off"}
        onChange={(e) => {
          props.onSelect();
          editBand(props.band.index, { gain: e.value });
        }}
      />
      <Text class="text-xs text-muted-foreground tabular-nums" onPress={props.onSelect}>{shortHertz(props.band.freq)}</Text>
    </View>
  );
}

/** A precise ruler-rail slider in the NSH gallery style, with large crisp readout and scale numbers. */
function SpatialSlider(props: { label: string; readout: string; value: number; min: number; max: number; step: number; onChange: (value: number) => void }) {
  const width = signal(0);
  const dragging = signal(false);
  const decimals = props.step >= 1 ? 0 : props.step >= 0.1 ? 1 : 2;
  const ratio = () => Math.min(1, Math.max(0, (props.value - props.min) / (props.max - props.min)));
  const snap = (raw: number) => {
    const stepped = Math.round((raw - props.min) / props.step) * props.step + props.min;
    const clamped = Math.min(props.max, Math.max(props.min, stepped));
    return Number(clamped.toFixed(decimals));
  };
  const change = (raw: number) => {
    const next = snap(raw);
    if (Math.abs(next - props.value) > 1e-9) props.onChange(next);
  };
  /**
   * A press can land on the moving thumb, so `locationX` is measured against
   * that thumb and turns into a feedback loop while dragging. Read the
   * pointer in window coordinates instead and measure the rail once per press.
   */
  let rail: ViewRef | undefined;
  let origin: number | null = null;
  let gesture = 0;
  let page = 0;
  let startPage = 0;
  let startValue = 0;
  let moved = false;
  const fromPage = (x: number) => {
    const w = width();
    if (origin === null || w <= 12) return;
    const share = Math.min(1, Math.max(0, (x - origin - 6) / (w - 12)));
    change(props.min + (props.max - props.min) * share);
  };
  const fromDelta = (x: number) => {
    const w = width();
    if (w <= 12) return;
    change(startValue + ((x - startPage) / (w - 12)) * (props.max - props.min));
  };
  const locate = (id: number) => {
    void rail?.measure().then((placed) => {
      if (!placed || gesture !== id) return;
      origin = placed.pagePosition.x;
      if (!moved) fromPage(page);
    });
  };
  const ticks = Array.from({ length: 21 }, (_, i) => i);
  const scales = [0, 1, 2, 3, 4].map((q) => (props.min + ((props.max - props.min) * q) / 4).toFixed(decimals));
  return (
    <View class="w-56 gap-1">
      <View class="flex-row items-baseline justify-between gap-2">
        <Text class="text-xs font-semibold uppercase tracking-[0.08em] text-muted-foreground">{props.label}</Text>
        <Text class="font-mono text-sm font-semibold leading-4 tabular-nums text-foreground">{props.readout}</Text>
      </View>
      <View class="gap-1">
        <View class="h-2 flex-row items-end justify-between px-[6px]">
          {ticks.map((i) => (
            <View class={`w-px ${i % 5 === 0 ? "h-2 bg-muted-foreground" : "h-1 bg-border"}`} />
          ))}
        </View>
        <View
          ref={(view) => (rail = view)}
          class="relative h-6 justify-center"
          onLayout={(e) => width.set(e.bounds.size.width)}
          onStartShouldSetResponder={() => true}
          onResponderGrant={(e) => {
            const id = ++gesture;
            dragging.set(true);
            moved = false;
            startPage = page = e.pageX;
            startValue = props.value;
            locate(id);
            if (origin !== null) fromPage(page);
          }}
          onResponderMove={(e) => {
            page = e.pageX;
            moved = true;
            if (origin !== null) fromPage(page);
            else fromDelta(page);
          }}
          onResponderRelease={() => dragging.set(false)}
          onResponderTerminate={() => dragging.set(false)}
          onWheel={(e) => change(props.value - wheelTurns(e) * props.step)}
          role="adjustable"
          accessibilityLabel={props.label}
          accessibilityValue={{ text: props.readout }}
        >
          <View class="relative mx-[6px] h-2 border border-border bg-muted">
            <View class="absolute left-0 top-0 bottom-0 bg-accent" style={{ width: `${ratio() * 100}%` }} />
            <View
              class={`absolute -ml-[5px] h-5 w-[10px] border border-background ${dragging() ? "bg-accent" : "bg-foreground"}`}
              style={{ left: `${ratio() * 100}%`, top: -6 }}
            />
          </View>
        </View>
        <View class="flex-row justify-between px-[2px]">
          {scales.map((label) => (
            <Text class="font-mono text-xs font-medium leading-3 tabular-nums text-muted-foreground">{label}</Text>
          ))}
        </View>
      </View>
    </View>
  );
}

const SPATIAL_MODES: SpatialSettings["mode"][] = ["crossfeed", "wide", "room", "3d", "binaural", "upmix", "concert", "8d"];
const ORBIT_PATTERNS: SpatialSettings["orbit_pattern"][] = ["circle", "figure-8", "spiral"];
const SPATIAL_SPACES: SpatialSettings["space"][] = ["studio", "small-room", "big-hall", "cathedral"];

/** Inline stage switch with the compact ELY track and theme accent colors. */
function StateToggle(props: { name: string; active: boolean; onChange: (on: boolean) => void; label?: string }) {
  return (
    <View
      role="switch"
      accessibilityLabel={`${props.name}: ${props.active ? copy.switchOn : copy.switchOff}`}
      accessibilityState={{ checked: props.active }}
      class="h-7 flex-row items-center gap-2 rounded-md px-2 -mr-1"
      onPress={() => props.onChange(!props.active)}
    >
      {props.label && <Text class="text-xs font-medium text-foreground">{props.label}</Text>}
      <View class={`relative h-6 w-12 shrink-0 rounded-full border-2 transition duration-200 ease-out ${props.active ? "border-accent bg-accent" : "border-foreground bg-card"}`}>
        <View
          class={`absolute left-[2px] top-[2px] size-4 rounded-full border-2 border-foreground bg-card transition duration-200 ease-out ${props.active ? "translate-x-6" : "translate-x-0"}`}
        />
      </View>
      <Text class={`font-mono text-xs font-semibold uppercase tracking-wider ${props.active ? "text-accent" : "text-muted-foreground"}`}>{props.active ? copy.switchOn : copy.switchOff}</Text>
    </View>
  );
}

const METER_LABEL = "truncate font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground";
const METER_VALUE = "shrink-0 whitespace-nowrap font-mono text-[10px] font-medium tabular-nums text-foreground";

/** Flat history sparkline for compressor gain reduction, fixed to a 0..-12 dB scale. */
function ReductionMeter() {
  const history = () => {
    const list = stageMeters().reductionHistory;
    if (list.length >= 24) return list.slice(-24);
    return [...Array(24 - list.length).fill(0), ...list];
  };
  const readout = () => (stageMeters().reductionDb < 0.05 ? "0.0 dB" : `-${stageMeters().reductionDb.toFixed(1)} dB`);
  return (
    <View class="w-32 shrink-0 gap-1" accessibilityLabel={copy.gainReduction}>
      <View class="flex-row items-baseline justify-between gap-2">
        <Text class={METER_LABEL}>{copy.gainReduction}</Text>
        <Text class={METER_VALUE}>{readout()}</Text>
      </View>
      <View class="h-4 flex-row items-end gap-[1px] border-b border-border">
        {history().map((value, i) => (
          <View class={`flex-1 bg-accent ${i === 23 ? "" : "opacity-60"}`} style={{ height: `${Math.min(100, Math.max(0, (value / 12) * 100))}%` }} />
        ))}
      </View>
    </View>
  );
}

/** Flat eight-band low-frequency spectrum beside the Bass stage header. */
function BassSpectrum() {
  const bars = () => {
    const list = stageMeters().spectrum;
    return Array.from({ length: 8 }, (_, i) => list[i] ?? 0);
  };
  return (
    <View class="w-32 shrink-0 gap-1" accessibilityLabel={copy.bassEnergy}>
      <View class="flex-row items-baseline justify-between gap-2">
        <Text class={METER_LABEL}>{copy.bassEnergy}</Text>
        <Text class={METER_VALUE}>{Math.round(stageMeters().bass * 100)}%</Text>
      </View>
      <View class="h-4 flex-row items-end gap-[2px] border-b border-border">
        {bars().map((level) => (
          <View class="h-full flex-1 justify-end">
            <View class="w-full bg-accent" style={{ height: `${Math.min(100, Math.max(0, level * 100))}%` }} />
          </View>
        ))}
      </View>
    </View>
  );
}

/** Centre-out stereo width meter: empty is mono, full is widest. */
function StereoWidthMeter() {
  const width = () => Math.max(0, Math.min(1, stageMeters().width));
  return (
    <View class="w-32 shrink-0 gap-1" accessibilityLabel={copy.stereoWidth}>
      <View class="flex-row items-baseline justify-between gap-2">
        <Text class={METER_LABEL}>{copy.stereoWidth}</Text>
        <Text class={METER_VALUE}>{Math.round(width() * 100)}%</Text>
      </View>
      <View class="relative h-4 justify-center">
        <View class="h-1.5 w-full bg-border" />
        <View class="absolute h-1.5 bg-accent" style={{ left: `${50 - width() * 50}%`, width: `${width() * 100}%` }} />
        <View class="absolute left-1/2 top-0 -ml-px h-4 w-px bg-muted-foreground" />
      </View>
    </View>
  );
}

/** Flat segmented output headroom meter, one segment per dB up to -12 dB. */
function OutputLevelMeter() {
  const headroom = () => stageMeters().headroom;
  const alert = () => headroom() < 0;
  const lit = () => (alert() ? 12 : Math.max(0, Math.min(12, Math.round((1 - Math.min(headroom(), 12) / 12) * 12))));
  const readout = () => (alert() ? `CLIP +${Math.abs(headroom()).toFixed(1)} dB` : `${headroom().toFixed(1)} dB`);
  return (
    <View class="w-32 shrink-0 gap-1" accessibilityLabel={copy.outputLevel}>
      <View class="flex-row items-baseline justify-between gap-2">
        <Text class={METER_LABEL}>{copy.outputLevel}</Text>
        <Text class={`${METER_VALUE} ${alert() ? "text-destructive" : ""}`}>{readout()}</Text>
      </View>
      <View class="h-3 flex-row gap-[2px]">
        {Array.from({ length: 12 }, (_, i) => (
          <View class={`h-full flex-1 ${i < lit() ? (alert() ? "bg-destructive" : "bg-accent") : "bg-border"}`} />
        ))}
      </View>
    </View>
  );
}

/** A flat dot used by the small spatial-mode plots, positioned in percent of the frame. */
function PlotDot(props: { x: number; y: number; size?: number; class?: string; opacity?: number }) {
  const size = props.size ?? 6;
  const opacity = Math.max(0, Math.min(1, Number.isFinite(props.opacity) ? props.opacity! : 1));
  return (
    <View
      class={`absolute rounded-full transition duration-100 ease-out ${props.class ?? "bg-accent"}`}
      style={{ left: `${props.x}%`, top: `${props.y}%`, width: size, height: size, marginLeft: -size / 2, marginTop: -size / 2, opacity }}
    />
  );
}

/** Small flat live visualization for every spatial mode, matching the 8D orbit plot. */
function SpatialPlot(props: { status: Status }) {
  const spatial = () => props.status.spatial;
  const mode = () => spatial().mode;
  const width = () => Math.max(0, Math.min(1, Number.isFinite(stageMeters().width) ? stageMeters().width : 0));
  const balance = () => Math.max(-1, Math.min(1, Number.isFinite(stageMeters().balance) ? stageMeters().balance : 0));
  const orbit = () => stageMeters().orbit;
  const pattern = () => spatial().orbit_pattern;
  const clamp01 = (value: number) => Math.max(0, Math.min(1, Number.isFinite(value) ? value : 0));
  const orbitLeft = () => 50 + (orbit()?.x ?? 0) * 42;
  const orbitTop = () => 50 - (orbit()?.z ?? 0) * 42;
  const crossSep = () => 10 + 28 * width();
  const highSep = () => 8 + 34 * width();
  const roomSpread = () => 16 + 20 * width();
  const roomTail = () => 0.3 + 0.5 * clamp01(spatial().room_decay / 250);
  const threeX = () => 50 + balance() * 38;
  const threeY = () => 50 - (clamp01(spatial().three_d_elevation / 200) - 0.5) * 28;
  const angle = () => (spatial().binaural_angle * Math.PI) / 180;
  const speakerX = () => Math.sin(angle()) * 34;
  const speakerY = () => Math.cos(angle()) * 34;
  const binauralReflection = () => 0.25 + 0.5 * clamp01(spatial().binaural_depth / 200);
  const upmixSpread = () => 8 + 30 * width();
  const upmixHeight = () => clamp01(spatial().upmix_height / 200);
  const upmixDepth = () => clamp01(spatial().upmix_depth / 200);
  const concertSpread = () => 8 + 28 * width();
  const concertHeight = () => clamp01(spatial().concert_height / 200);
  const concertDepth = () => clamp01(spatial().concert_depth / 200);
  return (
    <View accessibilityLabel={copy.spatial} class={`relative h-12 w-12 shrink-0 border border-border ${spatial().enabled ? "" : "opacity-50"}`}>
      {mode() === "crossfeed" && (
        <>
          <View class="absolute left-[12%] top-[22%] bottom-[22%] w-px bg-border" />
          <View class="absolute right-[12%] top-[22%] bottom-[22%] w-px bg-border" />
          <View class="absolute top-1/2 -mt-px h-px bg-border" style={{ left: `${50 - crossSep()}%`, right: `${50 - crossSep()}%` }} />
          <PlotDot x={50 - crossSep()} y={50} />
          <PlotDot x={50 + crossSep()} y={50} />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "wide" && (
        <>
          <View class="absolute left-[8%] right-[8%] top-[38%] -mt-px h-px bg-border" />
          <View class="absolute left-[40%] right-[40%] top-[62%] -mt-px h-px bg-border" />
          <PlotDot x={50 - highSep()} y={38} />
          <PlotDot x={50 + highSep()} y={38} />
          <PlotDot x={50 - 10} y={62} size={4} class="bg-muted-foreground" />
          <PlotDot x={50 + 10} y={62} size={4} class="bg-muted-foreground" />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "room" && (
        <>
          <View class="absolute inset-[6px] border border-border" />
          <PlotDot x={30} y={30} size={4} class="bg-muted-foreground" opacity={roomTail() * 0.7} />
          <PlotDot x={70} y={30} size={4} class="bg-muted-foreground" opacity={roomTail() * 0.7} />
          <PlotDot x={30} y={70} size={4} class="bg-muted-foreground" opacity={roomTail() * 0.7} />
          <PlotDot x={70} y={70} size={4} class="bg-muted-foreground" opacity={roomTail() * 0.7} />
          <PlotDot x={50 - roomSpread()} y={50} opacity={0.45 + 0.55 * roomTail()} />
          <PlotDot x={50 + roomSpread()} y={50} opacity={0.45 + 0.55 * roomTail()} />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "3d" && (
        <>
          <View class="absolute left-1/2 top-[6px] bottom-[6px] -ml-px w-px bg-border" />
          <View class="absolute left-[6px] right-[6px] top-1/2 -mt-px h-px bg-border" />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
          <PlotDot x={threeX()} y={threeY()} />
        </>
      )}
      {mode() === "binaural" && (
        <>
          <PlotDot x={50} y={50} size={12} class="border border-muted-foreground bg-transparent" />
          <PlotDot x={50 - speakerX()} y={50 - speakerY()} opacity={0.55 + 0.45 * width()} />
          <PlotDot x={50 + speakerX()} y={50 - speakerY()} opacity={0.55 + 0.45 * width()} />
          <PlotDot x={50} y={50 + speakerY() * 0.8} size={4} class="bg-muted-foreground" opacity={binauralReflection()} />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "upmix" && (
        <>
          <View class="absolute left-[8%] right-[8%] top-[74%] -mt-px h-px bg-border" />
          <PlotDot x={50 - upmixSpread()} y={74} />
          <PlotDot x={50 + upmixSpread()} y={74} />
          <PlotDot x={50} y={50 - (8 + 24 * upmixHeight())} size={5} opacity={0.4 + 0.6 * upmixHeight()} />
          <PlotDot x={50 - (10 + 10 * upmixDepth())} y={50 + 10 + 8 * upmixDepth()} size={4} class="bg-muted-foreground" opacity={0.2 + 0.6 * upmixDepth()} />
          <PlotDot x={50 + (10 + 10 * upmixDepth())} y={50 + 10 + 8 * upmixDepth()} size={4} class="bg-muted-foreground" opacity={0.2 + 0.6 * upmixDepth()} />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "concert" && (
        <>
          <View class="absolute left-[14%] right-[14%] top-[18%] -mt-px h-px bg-border" />
          <View class="absolute left-[8%] right-[8%] top-[76%] -mt-px h-px bg-border" />
          <PlotDot x={50 - concertSpread()} y={76} />
          <PlotDot x={50 + concertSpread()} y={76} />
          <PlotDot x={50 - 12} y={50 - (10 + 18 * concertHeight())} size={4} opacity={0.35 + 0.65 * concertHeight()} />
          <PlotDot x={50 + 12} y={50 - (10 + 18 * concertHeight())} size={4} opacity={0.35 + 0.65 * concertHeight()} />
          <PlotDot x={16} y={50} size={4} class="bg-muted-foreground" opacity={0.2 + 0.65 * concertDepth()} />
          <PlotDot x={84} y={50} size={4} class="bg-muted-foreground" opacity={0.2 + 0.65 * concertDepth()} />
          <PlotDot x={50} y={50} size={4} class="bg-foreground" />
        </>
      )}
      {mode() === "8d" && (
        <>
          {pattern() === "circle" && <View class="absolute inset-1 rounded-full border border-border" />}
          {pattern() === "spiral" && (
            <>
              <View class="absolute inset-1 rounded-full border border-border" />
              <View class="absolute inset-[14px] rounded-full border border-border" />
            </>
          )}
          {pattern() === "figure-8" && (
            <>
              <View class="absolute left-[4px] top-[6px] h-[36px] w-[20px] rounded-full border border-border" />
              <View class="absolute right-[4px] top-[6px] h-[36px] w-[20px] rounded-full border border-border" />
            </>
          )}
          <View class="absolute left-1/2 top-[4px] bottom-[4px] -ml-px w-px bg-border" />
          <View class="absolute left-[4px] right-[4px] top-1/2 -mt-px h-px bg-border" />
          <PlotDot x={50} y={50} size={4} class="bg-muted-foreground" />
          <PlotDot x={orbitLeft()} y={orbitTop()} />
        </>
      )}
    </View>
  );
}

/** Theme-colored underline that fills in from the left when its stage is on. */
function StageTitle(props: { label: string; active: boolean }) {
  return (
    <View class="gap-1.5">
      <Text class="text-base font-semibold text-foreground">{props.label}</Text>
      <Underline active={props.active} />
    </View>
  );
}

/** Spatial audio panel: one toggle with mode, space and tone controls. */
function SpatialPanel(props: { status: Status }) {
  const enabled = computed(() => props.status.spatial.enabled);
  const mode = computed(() => props.status.spatial.mode);
  const space = computed(() => props.status.spatial.space);
  const amount = computed(() => props.status.spatial.amount);
  const bassCutoff = computed(() => props.status.spatial.bass_cutoff);
  const crossDelay = computed(() => props.status.spatial.crossfeed_delay_ms);
  const crossTone = computed(() => props.status.spatial.crossfeed_tone_hz);
  const wideFocus = computed(() => props.status.spatial.wide_focus_hz);
  const wideCenter = computed(() => props.status.spatial.wide_center);
  const roomDecay = computed(() => props.status.spatial.room_decay);
  const roomDamping = computed(() => props.status.spatial.room_damping);
  const roomWidth = computed(() => props.status.spatial.room_width);
  const roomDiffusion = computed(() => props.status.spatial.room_diffusion);
  const threeRate = computed(() => props.status.spatial.three_d_rate_hz);
  const threeSway = computed(() => props.status.spatial.three_d_sway);
  const threeAir = computed(() => props.status.spatial.three_d_air);
  const threeElevation = computed(() => props.status.spatial.three_d_elevation);
  const threeDepth = computed(() => props.status.spatial.three_d_depth);
  const binauralAngle = computed(() => props.status.spatial.binaural_angle);
  const binauralDepth = computed(() => props.status.spatial.binaural_depth);
  const upmixWidth = computed(() => props.status.spatial.upmix_width);
  const upmixHeight = computed(() => props.status.spatial.upmix_height);
  const upmixDepth = computed(() => props.status.spatial.upmix_depth);
  const concertWidth = computed(() => props.status.spatial.concert_width);
  const concertHeight = computed(() => props.status.spatial.concert_height);
  const concertDepth = computed(() => props.status.spatial.concert_depth);
  const orbitPattern = computed(() => props.status.spatial.orbit_pattern);
  const eightRate = computed(() => props.status.spatial.eight_d_rate_hz);
  const eightDepth = computed(() => props.status.spatial.eight_d_depth);
  const eightRoom = computed(() => props.status.spatial.eight_d_room);
  const modeItems = computed(() => [copy.spatialCrossfeed, copy.spatialWide, copy.spatialRoom, copy.spatial3D, copy.spatialBinaural, copy.spatialUpmix, copy.spatialConcert, copy.spatial8D]);
  const spaceItems = computed(() => [copy.spatialStudio, copy.spatialSmallRoom, copy.spatialBigHall, copy.spatialCathedral]);
  const orbitItems = computed(() => [copy.spatialOrbitCircle, copy.spatialOrbitFigure8, copy.spatialOrbitSpiral]);
  const modeIndex = computed(() => Math.max(0, SPATIAL_MODES.indexOf(mode())));
  const spaceIndex = computed(() => Math.max(0, SPATIAL_SPACES.indexOf(space())));
  const orbitIndex = computed(() => Math.max(0, ORBIT_PATTERNS.indexOf(orbitPattern())));
  const apply = (change: Partial<SpatialSettings>) => setSpatial(enabled() ? change : { enabled: true, ...change });
  return (
    <View class="gap-4">
      <View class="flex-row flex-wrap items-center justify-between gap-x-4 gap-y-3">
        <StageTitle label={copy.spatial} active={enabled()} />
        <View class="shrink-0 flex-row items-center gap-6">
          <SpatialPlot status={props.status} />
          <StereoWidthMeter />
          <StateToggle name={copy.spatial} active={enabled()} onChange={(on) => setSpatial({ enabled: on })} />
        </View>
      </View>
      <View class={`gap-4 transition duration-200 ease-out ${enabled() ? "" : "opacity-60"}`}>
            <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
              <SegmentedControl label={copy.spatialMode} items={modeItems()} value={modeIndex()} onChange={(e) => apply({ mode: SPATIAL_MODES[e.index] })} />
              {(mode() === "room" || mode() === "3d" || mode() === "upmix" || mode() === "concert") && (
                <SegmentedControl label={copy.spatialSpace} items={spaceItems()} value={spaceIndex()} onChange={(e) => apply({ space: SPATIAL_SPACES[e.index] })} />
              )}
              {mode() === "8d" && (
                <SegmentedControl label={copy.spatialPattern} items={orbitItems()} value={orbitIndex()} onChange={(e) => apply({ orbit_pattern: ORBIT_PATTERNS[e.index] })} />
              )}
            </View>
            <View class="gap-4">
              <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
                <SpatialSlider label={copy.spatialAmount} readout={Math.round(amount()) + "%"} value={amount()} min={0} max={200} step={1} onChange={(amount) => apply({ amount })} />
                <SpatialSlider label={copy.spatialBassMono} readout={bassCutoff() <= 0 ? copy.switchOff : Math.round(bassCutoff()) + " Hz"} value={bassCutoff()} min={0} max={800} step={10} onChange={(bass_cutoff) => apply({ bass_cutoff })} />
              </View>
              <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
              {mode() === "crossfeed" && (
                <>
                  <SpatialSlider label={copy.spatialDelay} readout={crossDelay().toFixed(2) + " ms"} value={crossDelay()} min={0.05} max={2} step={0.05} onChange={(crossfeed_delay_ms) => apply({ crossfeed_delay_ms })} />
                  <SpatialSlider label={copy.spatialTone} readout={Math.round(crossTone()) + " Hz"} value={crossTone()} min={200} max={6000} step={50} onChange={(crossfeed_tone_hz) => apply({ crossfeed_tone_hz })} />
                </>
              )}
              {mode() === "wide" && (
                <>
                  <SpatialSlider label={copy.spatialFocus} readout={Math.round(wideFocus()) + " Hz"} value={wideFocus()} min={20} max={2000} step={10} onChange={(wide_focus_hz) => apply({ wide_focus_hz })} />
                  <SpatialSlider label={copy.spatialCenter} readout={Math.round(wideCenter()) + "%"} value={wideCenter()} min={0} max={200} step={1} onChange={(wide_center) => apply({ wide_center })} />
                </>
              )}
              {mode() === "room" && (
                <>
                  <SpatialSlider label={copy.spatialDecay} readout={Math.round(roomDecay()) + "%"} value={roomDecay()} min={20} max={400} step={5} onChange={(room_decay) => apply({ room_decay })} />
                  <SpatialSlider label={copy.spatialDamping} readout={Math.round(roomDamping()) + "%"} value={roomDamping()} min={0} max={100} step={5} onChange={(room_damping) => apply({ room_damping })} />
                  <SpatialSlider label={copy.spatialWidth} readout={Math.round(roomWidth()) + "%"} value={roomWidth()} min={0} max={200} step={5} onChange={(room_width) => apply({ room_width })} />
                  <SpatialSlider label={copy.spatialDiffusion} readout={Math.round(roomDiffusion()) + "%"} value={roomDiffusion()} min={0} max={200} step={5} onChange={(room_diffusion) => apply({ room_diffusion })} />
                </>
              )}
              {mode() === "3d" && (
                <>
                  <SpatialSlider label={copy.spatialSpeed} readout={threeRate().toFixed(2) + " Hz"} value={threeRate()} min={0.02} max={1.5} step={0.01} onChange={(three_d_rate_hz) => apply({ three_d_rate_hz })} />
                  <SpatialSlider label={copy.spatialSway} readout={Math.round(threeSway()) + "%"} value={threeSway()} min={0} max={200} step={5} onChange={(three_d_sway) => apply({ three_d_sway })} />
                  <SpatialSlider label={copy.spatialAir} readout={Math.round(threeAir()) + "%"} value={threeAir()} min={0} max={200} step={5} onChange={(three_d_air) => apply({ three_d_air })} />
                  <SpatialSlider label={copy.spatialElevation} readout={Math.round(threeElevation()) + "%"} value={threeElevation()} min={0} max={200} step={5} onChange={(three_d_elevation) => apply({ three_d_elevation })} />
                  <SpatialSlider label={copy.spatialDepth} readout={Math.round(threeDepth()) + "%"} value={threeDepth()} min={0} max={200} step={5} onChange={(three_d_depth) => apply({ three_d_depth })} />
                </>
              )}
              {mode() === "binaural" && (
                <>
                  <SpatialSlider label={copy.spatialAngle} readout={Math.round(binauralAngle()) + "°"} value={binauralAngle()} min={15} max={90} step={1} onChange={(binaural_angle) => apply({ binaural_angle })} />
                  <SpatialSlider label={copy.spatialDepth} readout={Math.round(binauralDepth()) + "%"} value={binauralDepth()} min={0} max={200} step={5} onChange={(binaural_depth) => apply({ binaural_depth })} />
                  <SpatialSlider label={copy.spatialAir} readout={Math.round(threeAir()) + "%"} value={threeAir()} min={0} max={200} step={5} onChange={(three_d_air) => apply({ three_d_air })} />
                </>
              )}
              {mode() === "upmix" && (
                <>
                  <SpatialSlider label={copy.spatialWidth} readout={Math.round(upmixWidth()) + "%"} value={upmixWidth()} min={0} max={200} step={5} onChange={(upmix_width) => apply({ upmix_width })} />
                  <SpatialSlider label={copy.spatialHeight} readout={Math.round(upmixHeight()) + "%"} value={upmixHeight()} min={0} max={200} step={5} onChange={(upmix_height) => apply({ upmix_height })} />
                  <SpatialSlider label={copy.spatialDepth} readout={Math.round(upmixDepth()) + "%"} value={upmixDepth()} min={0} max={200} step={5} onChange={(upmix_depth) => apply({ upmix_depth })} />
                </>
              )}
              {mode() === "concert" && (
                <>
                  <SpatialSlider label={copy.spatialWidth} readout={Math.round(concertWidth()) + "%"} value={concertWidth()} min={0} max={200} step={5} onChange={(concert_width) => apply({ concert_width })} />
                  <SpatialSlider label={copy.spatialHeight} readout={Math.round(concertHeight()) + "%"} value={concertHeight()} min={0} max={200} step={5} onChange={(concert_height) => apply({ concert_height })} />
                  <SpatialSlider label={copy.spatialDepth} readout={Math.round(concertDepth()) + "%"} value={concertDepth()} min={0} max={200} step={5} onChange={(concert_depth) => apply({ concert_depth })} />
                  <SpatialSlider label={copy.spatialDecay} readout={Math.round(roomDecay()) + "%"} value={roomDecay()} min={20} max={400} step={5} onChange={(room_decay) => apply({ room_decay })} />
                  <SpatialSlider label={copy.spatialDamping} readout={Math.round(roomDamping()) + "%"} value={roomDamping()} min={0} max={100} step={5} onChange={(room_damping) => apply({ room_damping })} />
                  <SpatialSlider label={copy.spatialDiffusion} readout={Math.round(roomDiffusion()) + "%"} value={roomDiffusion()} min={0} max={200} step={5} onChange={(room_diffusion) => apply({ room_diffusion })} />
                </>
              )}
              {mode() === "8d" && (
                <>
                  <SpatialSlider label={copy.spatialRate} readout={eightRate().toFixed(2) + " Hz"} value={eightRate()} min={0.02} max={1.5} step={0.01} onChange={(eight_d_rate_hz) => apply({ eight_d_rate_hz })} />
                  <SpatialSlider label={copy.spatialDepth} readout={Math.round(eightDepth()) + "%"} value={eightDepth()} min={0} max={200} step={5} onChange={(eight_d_depth) => apply({ eight_d_depth })} />
                  <SpatialSlider label={copy.spatialRoomMix} readout={Math.round(eightRoom()) + "%"} value={eightRoom()} min={0} max={100} step={5} onChange={(eight_d_room) => apply({ eight_d_room })} />
                </>
              )}
              </View>
            </View>
        <Text class="max-w-[560px] text-xs leading-5 text-muted-foreground">{copy.spatialHint}</Text>
      </View>
    </View>
  );
}

const DYNAMICS_MODES: DynamicsSettings["mode"][] = ["clean", "night", "punch"];

function DynamicsPanel(props: { status: Status }) {
  const enabled = computed(() => props.status.dynamics.enabled);
  const mode = computed(() => props.status.dynamics.mode);
  const amount = computed(() => props.status.dynamics.amount);
  const limiter = computed(() => props.status.dynamics.limiter);
  const items = computed(() => [copy.dynamicsClean, copy.dynamicsNight, copy.dynamicsPunch]);
  const modeIndex = computed(() => Math.max(0, DYNAMICS_MODES.indexOf(mode())));
  const apply = (change: Partial<DynamicsSettings>) => setDynamics(enabled() ? change : { enabled: true, ...change });
  return (
    <View class="gap-4">
      <View class="flex-row flex-wrap items-center justify-between gap-x-4 gap-y-3">
        <StageTitle label={copy.dynamics} active={enabled()} />
        <View class="shrink-0 flex-row flex-wrap items-center justify-end gap-6">
          <ReductionMeter />
          <StateToggle name={copy.dynamics} active={enabled()} onChange={(on) => setDynamics({ enabled: on })} />
        </View>
      </View>
      <View class={`gap-4 transition duration-200 ease-out ${enabled() ? "" : "opacity-60"}`}>
        <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
          <SegmentedControl label={copy.dynamicsMode} items={items()} value={modeIndex()} onChange={(e) => apply({ mode: DYNAMICS_MODES[e.index] })} />
          <SpatialSlider label={copy.dynamicsAmount} readout={Math.round(amount()) + "%"} value={amount()} min={0} max={100} step={1} onChange={(amount) => apply({ amount })} />
          <View class="pt-1.5">
            <StateToggle name={copy.limiter} label={copy.limiter} active={limiter()} onChange={(on) => apply({ limiter: on })} />
          </View>
        </View>
        <Text class="max-w-[560px] text-xs leading-5 text-muted-foreground">{copy.dynamicsHint}</Text>
      </View>
    </View>
  );
}

function BassPanel(props: { status: Status }) {
  const enabled = computed(() => props.status.bass.enabled);
  const boost = computed(() => props.status.bass.boost_db);
  const mono = computed(() => props.status.bass.mono_below_hz);
  const apply = (change: Partial<BassSettings>) => setBass(enabled() ? change : { enabled: true, ...change });
  return (
    <View class="gap-4">
      <View class="flex-row flex-wrap items-center justify-between gap-x-4 gap-y-3">
        <StageTitle label={copy.bass} active={enabled()} />
        <View class="shrink-0 flex-row items-center gap-6">
          <BassSpectrum />
          <StateToggle name={copy.bass} active={enabled()} onChange={(on) => setBass({ enabled: on })} />
        </View>
      </View>
      <View class={`gap-4 transition duration-200 ease-out ${enabled() ? "" : "opacity-60"}`}>
        <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
          <SpatialSlider label={copy.bassBoost} readout={signed(boost()) + " dB"} value={boost()} min={-12} max={12} step={1} onChange={(boost_db) => apply({ boost_db })} />
          <SpatialSlider label={copy.bassMono} readout={mono() <= 0 ? copy.switchOff : Math.round(mono()) + " Hz"} value={mono()} min={0} max={400} step={10} onChange={(mono_below_hz) => apply({ mono_below_hz })} />
        </View>
        <Text class="max-w-[560px] text-xs leading-5 text-muted-foreground">{copy.bassHint}</Text>
      </View>
    </View>
  );
}

function OutputPanel(props: { status: Status }) {
  const enabled = computed(() => props.status.output_stage.enabled);
  const balance = computed(() => props.status.output_stage.balance);
  const subCutoff = computed(() => props.status.output_stage.sub_cutoff_hz);
  const subGain = computed(() => props.status.output_stage.sub_gain_db);
  const mono = computed(() => props.status.output_stage.mono);
  const swap = computed(() => props.status.output_stage.swap);
  const limiter = computed(() => props.status.output_stage.limiter);
  const apply = (change: Partial<OutputSettings>) => setOutputStage(enabled() ? change : { enabled: true, ...change });
  const balanceText = () => {
    const value = Math.round(balance());
    return value === 0 ? copy.center : value < 0 ? `L ${Math.abs(value)}` : `R ${value}`;
  };
  return (
    <View class="gap-4">
      <View class="flex-row flex-wrap items-center justify-between gap-x-4 gap-y-3">
        <StageTitle label={copy.outputStage} active={enabled()} />
        <View class="shrink-0 flex-row items-center gap-6">
          <OutputLevelMeter />
          <StateToggle name={copy.outputStage} active={enabled()} onChange={(on) => setOutputStage({ enabled: on })} />
        </View>
      </View>
      <View class={`gap-4 transition duration-200 ease-out ${enabled() ? "" : "opacity-60"}`}>
        <View class="flex-row flex-wrap items-start gap-x-6 gap-y-4">
          <SpatialSlider label={copy.balance} readout={balanceText()} value={balance()} min={-100} max={100} step={1} onChange={(balance) => apply({ balance })} />
          <SpatialSlider label={copy.subCrossover} readout={subCutoff() <= 0 ? copy.switchOff : Math.round(subCutoff()) + " Hz"} value={subCutoff()} min={0} max={300} step={10} onChange={(value) => apply({ sub_cutoff_hz: value <= 0 ? 0 : Math.max(40, value) })} />
          <SpatialSlider label={copy.subLevel} readout={signed(subGain()) + " dB"} value={subGain()} min={-12} max={12} step={1} onChange={(sub_gain_db) => apply({ sub_gain_db })} />
        </View>
        <View class="flex-row flex-wrap items-center gap-x-6 gap-y-2">
          <StateToggle name={copy.mono} label={copy.mono} active={mono()} onChange={(on) => apply({ mono: on })} />
          <StateToggle name={copy.swapChannels} label={copy.swapChannels} active={swap()} onChange={(on) => apply({ swap: on })} />
          <StateToggle name={copy.limiter} label={copy.limiter} active={limiter()} onChange={(on) => apply({ limiter: on })} />
        </View>
        <Text class="max-w-[560px] text-xs leading-5 text-muted-foreground">{copy.outputStageHint}</Text>
      </View>
    </View>
  );
}

const NOISE_LABEL: Record<NoiseMode, () => string> = {
  off: () => copy.noiseOff,
  anc: () => copy.noiseAnc,
  transparency: () => copy.noiseTransparency,
  adaptive: () => copy.noiseAdaptive,
};

/** Headset noise control, shown only while the selected output reports support. */
function NoisePanel(props: { status: Status }) {
  const control = (): NoiseControl => props.status.noise_control!;
  const modes = () => control().modes;
  const items = () => modes().map((mode) => NOISE_LABEL[mode]());
  const current = () => Math.max(0, modes().indexOf(control().mode));
  return (
    <View testID="noise-control" class="gap-4">
      <View class="flex-row flex-wrap items-center justify-between gap-4">
        <StageTitle label={copy.noiseControl} active={control().mode !== "off"} />
        <Text class="shrink-0 font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground truncate">{control().family} · {control().device}</Text>
      </View>
      <View class="flex-row flex-wrap items-center gap-x-6 gap-y-3">
        <SegmentedControl
          label={copy.noiseMode}
          items={items()}
          value={current()}
          onChange={(e) => {
            const mode = modes()[e.index];
            if (mode && mode !== control().mode) setNoiseMode(mode);
          }}
        />
      </View>
      <Text class="max-w-[560px] text-xs leading-5 text-muted-foreground">{copy.noiseControlHint}</Text>
    </View>
  );
}

/** The processing chain under the bands: every stage flat in the page, reachable by normal scrolling. */
function ProcessingSections(props: { status: Status }) {
  watchStageMeters();
  return (
    <View class="border-y border-border">
      {props.status.noise_control && (
        <View class="border-b border-border py-5">
          <NoisePanel status={props.status} />
        </View>
      )}
      <View class="py-5">
        <DynamicsPanel status={props.status} />
      </View>
      <View class="border-t border-border py-5">
        <BassPanel status={props.status} />
      </View>
      <View class="border-t border-border py-5">
        <SpatialPanel status={props.status} />
      </View>
      <View class="border-t border-border py-5">
        <OutputPanel status={props.status} />
      </View>
    </View>
  );
}

function Controls(props: { status: Status; oneRow: boolean; tiny: boolean; selected: number; onSelect: (index: number) => void }) {
  const bands = () => props.status.preset.bands;
  const band = () => bands()[props.selected - 1];
  const count = computed(() => bands().length);
  const preamp = () => <Dial label={copy.preamp} value={props.status.preset.preamp} min={-GAIN} max={GAIN} step={0.1} wheel={0.5} shown={signed(props.status.preset.preamp)} onChange={(v) => setPreamp(Math.round(v * 10) / 10)} />;
  return (
    <View class={props.oneRow ? "flex-row items-end justify-between gap-9" : (props.tiny ? "gap-5" : "gap-9")}>
      {props.oneRow && preamp()}
      <View class={props.oneRow ? "flex-1 flex-row justify-between" : (props.tiny ? "flex-row flex-wrap justify-between gap-y-4" : "flex-row justify-between")}>
        {Array.from({ length: count() }, (_, i) => (
          <BandFader band={bands()[i]} selected={props.selected === i + 1} onSelect={() => props.onSelect(i + 1)} />
        ))}
      </View>
      <View class="gap-6">
        <View class="flex-row items-center gap-3">
          {platform.os === "windows" || platform.os === "macos" ? (
            <Dropdown
              trigger={
                <Button
                  label={KINDS.find((kind) => kind.key === band().kind_key)?.name ?? copy.kind}
                  accessibilityLabel={copy.kind}
                  variant="quiet"
                  size="small"
                />
              }
              items={(): DropdownItem[] => KINDS.map((kind) => ({
                key: kind.key,
                role: "menuitemradio" as const,
                label: kind.name,
                checked: band().kind_key === kind.key,
                onSelect: () => editBand(props.selected, { kind: kind.key }),
              }))}
            />
          ) : (
            <DropdownMenu
              label={copy.kind}
              trigger={KINDS.find((kind) => kind.key === band().kind_key)?.name}
              variant="quiet"
              size="small"
              items={KINDS.map((kind) => kind.name)}
              value={KINDS.findIndex((kind) => kind.key === band().kind_key)}
              onChange={(e) => editBand(props.selected, { kind: KINDS[e.index].key })}
            />
          )}
          <Button label={copy.resetGain} variant="link" size="small" onPress={() => resetBandGain(props.selected)} />
          {canUndo() && <DotIconButton glyph="undo" label={copy.undo} onPress={() => undoEdit()} />}
          {canRedo() && <DotIconButton glyph="redo" label={copy.redo} onPress={() => redoEdit()} />}
        </View>
        <View class={props.oneRow ? "flex-row gap-6" : (props.tiny ? "flex-row flex-wrap justify-between gap-y-4" : "flex-row justify-between")}>
          {!props.oneRow && preamp()}
          <Dial label={copy.frequency} value={Math.log10(band().freq)} min={LOG_LOW} max={LOG_HIGH} step={0} wheel={0.02} shown={hertz(band().freq)} onChange={(v) => editBand(props.selected, { freq: Math.round(10 ** v) })} />
          <Dial label={copy.gain} value={band().gain} min={-GAIN} max={GAIN} step={0.1} wheel={0.5} shown={signed(band().gain)} onChange={(gain) => editBand(props.selected, { gain: Math.round(gain * 10) / 10 })} />
          <Dial label={copy.q} value={Math.log10(band().q)} min={-1} max={Math.log10(20)} step={0} wheel={0.04} shown={band().q.toFixed(2)} onChange={(v) => editBand(props.selected, { q: Math.round(10 ** v * 100) / 100 })} />
        </View>
      </View>
    </View>
  );
}

function Problems(props: { text: string }) {
  return <Text role="alert" class="text-sm text-destructive">{props.text}</Text>;
}

/** The equalizer: its response, its bands, where it plays and what it equalizes. */
export function EqualizerScreen() {
  const selected = signal(1);
  const home = () => show("equalizer");
  const docked = computed(() => !narrow() && status()?.look.sidebar_pinned === true);
  const room = computed(() => windowSize().width - (docked() ? SIDEBAR : 0) - (narrow() ? 64 : 96));
  const oneRow = computed(() => room() >= ONE_ROW);
  const beside = computed(() => room() >= BESIDE);
  const tiny = computed(() => windowSize().width < 520 || windowSize().height < 380);
  const pin = (sidebar_pinned: boolean) => {
    if (untracked(status)!.look.sidebar_pinned === sidebar_pinned) return;
    slideNext();
    setLook({ sidebar_pinned });
  };
  /** The hidden sidebar, shown temporarily after hovering the left edge (it never changes the pin). */
  const peeking = signal(false);
  let openTimer: number | undefined;
  let closeTimer: number | undefined;
  const cancelOpen = () => {
    if (openTimer !== undefined) clearTimeout(openTimer);
    openTimer = undefined;
  };
  const cancelClose = () => {
    if (closeTimer !== undefined) clearTimeout(closeTimer);
    closeTimer = undefined;
  };
  const closePeek = () => {
    cancelOpen();
    cancelClose();
    peeking.set(false);
  };
  const soonClose = () => {
    if (!untracked(peeking) || untracked(docked)) return;
    cancelClose();
    closeTimer = setTimeout(() => {
      closeTimer = undefined;
      if (untracked(peeking) && !untracked(docked)) peeking.set(false);
    }, HOVER_CLOSE);
  };
  const hoverSide = (e: NshMouseEvent) => {
    if (untracked(docked)) {
      cancelOpen();
      cancelClose();
      if (untracked(peeking)) peeking.set(false);
      return;
    }
    const x = e.pagePosition.x;
    if (x <= HOVER_EDGE) {
      cancelClose();
      if (!untracked(peeking) && openTimer === undefined) {
        openTimer = setTimeout(() => {
          openTimer = undefined;
          if (!untracked(docked)) peeking.set(true);
        }, HOVER_OPEN);
      }
    } else {
      cancelOpen();
      if (untracked(peeking) && x > SIDEBAR + 12) soonClose();
      else if (untracked(peeking)) cancelClose();
    }
  };
  const leaveWindow = () => {
    cancelOpen();
    if (untracked(peeking)) soonClose();
  };
  const holdPeek = () => cancelClose();
  const leaveSidebar = () => {
    if (untracked(peeking)) soonClose();
  };
  cleanup(() => {
    cancelOpen();
    cancelClose();
  });
  effect(() => {
    const isNarrow = narrow();
    cancelOpen();
    cancelClose();
    if (untracked(peeking)) peeking.set(false);
    if (!isNarrow) queueMicrotask(() => drawer.set(false));
  });
  effect(() => {
    if (docked()) peeking.set(false);
  });
  const hideSidebar = (drawn: boolean) => {
    closePeek();
    if (drawn) drawer.set(false);
    else pin(false);
  };
  const sidebar = (drawn: boolean) => (
    <Sidebar
      status={now()}
      drawn={drawn}
      onBrowse={() => {
        closePeek();
        show("library");
      }}
      onSettings={() => {
        closePeek();
        show("settings");
      }}
      onOpen={() => {
        closePeek();
        home();
      }}
      onHide={() => hideSidebar(drawn)}
      onEscape={goBack}
    />
  );
  const creating = computed(() => status()?.creating === true);
  effect(() => {
    if (!creating()) queueMicrotask(endNaming);
  });
  const ready = computed(() => status() !== null);
  const now = () => status()!;
  const problems = computed(() => [...new Set([status()?.error, ...Object.values(refused())])].filter(Boolean).join("\n"));
  /** Escape backs out of whatever is over the equalizer: the drawer first, then the other pages. */
  const goBack = () => {
    if (untracked(paletteOpen) || untracked(shortcutsOpen)) return;
    if (untracked(deleting) !== null || untracked(creating)) return;
    if (untracked(drawer) || untracked(peeking)) {
      closePeek();
      drawer.set(false);
    } else if (untracked(page) !== "equalizer") show("equalizer");
  };
  effect(() => cleanup(keymap.bind("escape", goBack, { when: "always" })));
  effect(() => {
    const band = () => status()?.preset.bands.find((b) => b.index === untracked(selected));
    const shift = (delta: number) => {
      const now = untracked(band);
      if (!now || now.kind_key === "off") return;
      const gain = Math.min(GAIN, Math.max(-GAIN, Math.round((now.gain + delta) * 10) / 10));
      if (gain !== now.gain) editBand(now.index, { gain });
    };
    const chooseBand = (delta: number) => {
      const count = status()?.preset.bands.length ?? 10;
      selected.set(((untracked(selected) - 1 + delta + count) % count) + 1);
    };
    const blocked = () => untracked(paletteOpen) || untracked(shortcutsOpen);
    const remove = [
      keymap.bind("mod+k", togglePalette, { when: "always" }),
      keymap.bind("shift+/", () => !blocked() && toggleShortcuts(), { when: "notEditing" }),
      keymap.bind(
        {
          space: () => !blocked() && setBypass(!untracked(status)!.bypass),
          "[": () => !blocked() && chooseBand(-1),
          "]": () => !blocked() && chooseBand(1),
          plus: () => !blocked() && shift(0.5),
          minus: () => !blocked() && shift(-0.5),
          "0": () => !blocked() && resetBandGain(untracked(selected)),
          d: () => {
            if (blocked()) return;
            const now = untracked(band);
            if (now) editBand(now.index, { kind: now.kind_key === "off" ? "bell" : "off" });
          },
          a: () => !blocked() && untracked(status)?.ab && setAb({ slot: "a" }),
          b: () => !blocked() && untracked(status)?.ab && setAb({ slot: "b" }),
          "mod+z": () => !blocked() && undoEdit(),
          "mod+shift+z": () => !blocked() && redoEdit(),
        },
        { when: "notEditing" },
      ),
    ];
    cleanup(() => remove.forEach((unbind) => unbind()));
  });
  return (
    <View class="flex-1" onMouseMove={hoverSide} onMouseLeave={leaveWindow}>
      {ready() ? (
        <View class="flex-1 flex-row">
          {narrow() ? (
            <Drawer
              open={drawer() || peeking()}
              onClose={() => {
                closePeek();
                drawer.set(false);
              }}
            >
              {() => (
                <View class="h-full" onMouseEnter={holdPeek} onMouseLeave={leaveSidebar}>
                  {sidebar(true)}
                </View>
              )}
            </Drawer>
          ) : (
            <Docked open={docked() || peeking()}>
              {() => (
                <View class="h-full" onMouseEnter={holdPeek} onMouseLeave={leaveSidebar}>
                  {sidebar(false)}
                </View>
              )}
            </Docked>
          )}
          <View class={narrow() ? (tiny() ? "flex-1 p-3 gap-4" : "flex-1 p-8 gap-9") : `flex-1 p-12 gap-12 ${docked() ? "ml-72" : ""}`}>
            {page() === "library" ? (
              <Library status={now()} onBack={home} />
            ) : page() === "settings" ? (
              <Settings status={now()} onBack={home} />
            ) : page() === "checkup" ? (
              <Checkup status={now()} onBack={home} onSettings={() => show("settings")} />
            ) : (
              <Scroll class={`flex-1 ${narrow() ? (tiny() ? "-mr-3" : "-mr-8") : "-mr-12"} ${problems() !== "" ? "" : narrow() ? (tiny() ? "-mb-3" : "-mb-8") : "-mb-12"}`} contentClass={`grow ${tiny() ? "gap-5" : oneRow() ? "gap-12" : "gap-9"} ${narrow() ? (tiny() ? "pb-4 pr-7" : "pb-8 pr-16") : "pb-12 pr-20"}`} fadingEdgeLength={{ start: 32, end: 24 }}>
                <Header status={now()} narrow={narrow() || !oneRow()} onSidebar={docked() ? null : () => (untracked(narrow) ? drawer.set(true) : pin(true))} />
                <View class={beside() ? "flex-1 min-h-[280px] flex-row gap-12" : `flex-1 ${tiny() ? "min-h-[180px]" : "min-h-[260px]"}`}>
                  <Curve selected={selected()} onSelect={(index) => selected.set(index)} onReset={() => resetBandGain(selected())} />
                  {beside() && <Apps status={now()} beside />}
                </View>
                <Controls status={now()} oneRow={oneRow()} tiny={tiny()} selected={selected()} onSelect={(index) => selected.set(index)} />
                {!beside() && <Apps status={now()} beside={false} />}
                <ProcessingSections status={now()} />
              </Scroll>
            )}
            {problems() !== "" && <Problems text={problems()} />}
          </View>
        </View>
      ) : (
        <View class="flex-1 items-center justify-center">
          {problems() !== "" ? <Problems text={problems()} /> : <Text class="text-muted-foreground">{copy.starting}</Text>}
        </View>
      )}
      <DeleteDialog />
      <NoticeHost />
      <Palette />
    </View>
  );
}
