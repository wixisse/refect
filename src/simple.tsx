import { Canvas, computed, effect, Scroll, signal, Text, token, untracked, View, windowSize } from "nsh";
import { BypassToggle } from "ely/audio";
import { Button, Fader } from "ely/ui";
import { Equalizer } from "refect-native";
import { AbControl, LevelMeter, OutputMenu } from "./controls";
import { copy, KINDS } from "./copy";
import { signed } from "./format";
import { DotIconButton } from "./icons";
import { command, editBand, opened, preview, rate, setBypass, setLook, status } from "./session";
import type { Band, Listed, Status } from "./session";
import { show } from "./window";

const TONE_RANGE = 6;
type ToneKey = "bass" | "mid" | "treble";
type ToneValues = Record<ToneKey, number>;

function stepPreset(delta: number) {
  const now = untracked(status);
  if (!now) return;
  const listed = now.preset_list.shown.flatMap((index) => now.library.find((preset) => preset.index === index) ?? []);
  if (!listed.length) return;
  const at = listed.findIndex((preset) => preset.active);
  const index = at < 0 ? (delta > 0 ? 0 : listed.length - 1) : (at + delta + listed.length) % listed.length;
  const next = listed[index];
  if (!next || next.active) return;
  command(`simple-select-${next.file ?? next.name}`, { cmd: "select", name: next.name, file: next.file, catalog_id: next.catalog_id });
  preview(null);
}

function choosePreset(preset: Listed) {
  if (preset.active) return;
  command(`simple-select-${preset.file ?? preset.name}`, { cmd: "select", name: preset.name, file: preset.file, catalog_id: preset.catalog_id });
  preview(null);
}

/** The shape of the open preset on a compact response graph. */
function CurvePreview() {
  return (
    <Canvas
      class="h-20 w-full"
      draw={(cx, { width, height }) => {
        const now = untracked(status);
        if (!now) return;
        const bands = now.preset.bands.filter((band) => band.kind_key !== "off");
        const values = bands.flatMap((band) => [band.freq, band.gain, band.q, KINDS.findIndex((kind) => kind.key === band.kind_key)]);
        const freqs = Array.from({ length: 96 }, (_, i) => 20 * 1000 ** (i / 95));
        const response = Equalizer.response(0, values, freqs, rate());
        const zero = height / 2;
        const scale = (height - 14) / 48;
        const xAt = (i: number) => (i / (response.length - 1)) * width;
        const yAt = (db: number) => Math.max(3, Math.min(height - 3, zero - db * scale));
        cx.lineWidth = 1;
        cx.strokeStyle = token("border");
        cx.beginPath();
        cx.moveTo(0, zero);
        cx.lineTo(width, zero);
        cx.stroke();
        cx.globalAlpha = 0.55;
        for (const freq of [100, 1000, 10000]) {
          const x = (Math.log10(freq / 20) / Math.log10(1000)) * width;
          cx.beginPath();
          cx.moveTo(x, 4);
          cx.lineTo(x, height - 4);
          cx.stroke();
        }
        cx.globalAlpha = 1;
        cx.beginPath();
        response.forEach((db, i) => {
          const x = xAt(i);
          const y = yAt(db);
          if (i === 0) cx.moveTo(x, y);
          else cx.lineTo(x, y);
        });
        cx.strokeStyle = token("accent");
        cx.lineWidth = 2.25;
        cx.lineJoin = "round";
        cx.stroke();
        cx.lineTo(width, zero);
        cx.lineTo(0, zero);
        cx.closePath();
        cx.fillStyle = token("accent");
        cx.globalAlpha = 0.15;
        cx.fill();
        cx.globalAlpha = 1;
      }}
    />
  );
}

function toneWeight(band: Band, key: ToneKey) {
  if (band.kind_key === "off") return 0;
  const f = band.freq;
  if (key === "bass") return f <= 160 ? (f <= 40 ? 0.6 : 1) : 0;
  if (key === "mid") return f >= 400 && f <= 2000 ? (f >= 1000 ? 1 : 0.75) : 0;
  return f >= 4000 ? 1 : 0;
}

const gainOf = (value: number) => Math.max(-24, Math.min(24, Math.round(value * 10) / 10));

function ToneFader(props: { label: string; value: number; onChange: (value: number) => void }) {
  return (
    <View class="items-center gap-3">
      <Fader label={props.label} value={props.value} min={-TONE_RANGE} max={TONE_RANGE} step={0.5} size="small" variant={props.value === 0 ? "outline" : "accent"} onChange={(e) => props.onChange(e.value)} />
      <Text class="text-sm font-semibold text-foreground tabular-nums">{signed(props.value)} dB</Text>
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
    </View>
  );
}

function SectionLabel(props: { children: string }) {
  return (
    <View class="flex-row items-center gap-2">
      <View class="size-1.5 rounded-[1px] bg-accent" />
      <Text class="font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground">{props.children}</Text>
    </View>
  );
}

function ProfileChip(props: { preset: Listed; onPress: () => void }) {
  const active = () => props.preset.active;
  return (
    <View
      role="button"
      accessibilityLabel={props.preset.name}
      class={`min-w-[150px] max-w-[230px] gap-0.5 rounded-[4px] border px-3.5 py-2.5 transition duration-100 ease-out ${active() ? "border-foreground bg-foreground" : "border-border bg-card hover:bg-muted"}`}
      onPress={props.onPress}
    >
      <Text class={`text-sm font-semibold truncate ${active() ? "text-background" : "text-foreground"}`}>{props.preset.name}</Text>
      <Text class={`font-mono text-[10px] ${active() ? "text-background" : "text-muted-foreground"}`}>{copy.rowPreamp(signed(props.preset.preamp))}</Text>
    </View>
  );
}

/** The simplified listening view: choose a profile, shape it gently, compare, done. */
export function SimpleScreen(props: { status: Status }) {
  const stacked = computed(() => windowSize().width < 860);
  const wide = computed(() => windowSize().width >= 1100);
  const bass = signal(0);
  const mid = signal(0);
  const treble = signal(0);
  let baseBands: Band[] = [];
  let baseOpened: number | undefined | null = null;

  // Each preset starts from its own curve, with the tone trims at zero.
  effect(() => {
    const open = status()?.preset.opened;
    if (open === baseOpened) return;
    baseOpened = open;
    baseBands = (untracked(status)?.preset.bands ?? []).map((band) => ({ ...band }));
    bass.set(0);
    mid.set(0);
    treble.set(0);
  });

  const applyTone = (values: ToneValues) => {
    const now = untracked(status);
    if (!now) return;
    for (const base of baseBands) {
      if (base.kind_key === "off") continue;
      const delta = values.bass * toneWeight(base, "bass") + values.mid * toneWeight(base, "mid") + values.treble * toneWeight(base, "treble");
      const gain = gainOf(base.gain + delta);
      const current = now.preset.bands.find((band) => band.index === base.index);
      if (current && current.gain !== gain) editBand(base.index, { gain });
    }
  };

  const setTone = (key: ToneKey, value: number) => {
    if (key === "bass") bass.set(value);
    else if (key === "mid") mid.set(value);
    else treble.set(value);
    applyTone({ bass: untracked(bass), mid: untracked(mid), treble: untracked(treble) });
  };

  const resetTone = () => {
    bass.set(0);
    mid.set(0);
    treble.set(0);
    applyTone({ bass: 0, mid: 0, treble: 0 });
  };

  const saved = () => props.status.library.some((preset) => preset.active && preset.group_key === "saved");
  const savedProfiles = () => props.status.library.filter((preset) => preset.group_key === "saved");
  const quick = () => {
    const mine = savedProfiles();
    if (mine.length > 0) return mine.slice(0, 6);
    return props.status.library.slice(0, 6);
  };
  const trimmed = () => bass() !== 0 || mid() !== 0 || treble() !== 0;
  const problems = () => [props.status.error].filter(Boolean) as string[];

  return (
    <Scroll class="flex-1" contentClass={stacked() ? "p-6 gap-6" : "p-10 gap-6"} fadingEdgeLength={{ start: 24, end: 24 }}>
      <View class="w-full max-w-[1120px] self-center gap-6">
        <View class={stacked() ? "gap-4" : "flex-row items-center gap-4"}>
          <View class="flex-1 flex-row items-center gap-4">
            <Text class="font-dot text-4xl leading-[48px] font-black tracking-[0.02em] text-foreground">Refect</Text>
            <View class="h-8 items-center rounded-[4px] border border-border px-2">
              <Text class="font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground">{copy.simpleBadge}</Text>
            </View>
            {wide() && <Text class="min-w-0 flex-1 truncate text-xs text-muted-foreground">{copy.simpleTagline}</Text>}
          </View>
          <View class="flex-row flex-wrap items-center gap-3">
            <Button label={copy.checkSetup} variant="quiet" size="small" onPress={() => show("checkup")} />
            <Button label={copy.settings} variant="outline" size="small" onPress={() => show("settings")} />
            <Button label={copy.openAdvanced} variant="accent" size="small" onPress={() => setLook({ simple_mode: false })} />
          </View>
        </View>

        {problems().length > 0 && (
          <View class="gap-2 rounded-md border border-destructive/40 bg-card p-4">
            {problems().map((text) => <Text role="alert" class="text-sm leading-5 text-destructive">{text}</Text>)}
            <View class="flex-row"><Button label={copy.checkSetup} variant="link" size="small" onPress={() => show("checkup")} /></View>
          </View>
        )}

        <View class={stacked() ? "gap-6" : "flex-row items-start gap-6"}>
          <View class="flex-1 gap-5 rounded-md border-2 border-foreground bg-card p-6">
            <View class="flex-row items-center justify-between gap-4">
              <SectionLabel>{copy.currentPreset}</SectionLabel>
              <Text class="font-mono text-[10px] text-muted-foreground">{copy.rowPreamp(signed(props.status.preset.preamp))}</Text>
            </View>
            <View class="flex-row items-center gap-3">
              <DotIconButton glyph="arrowLeft" label={copy.previousPreset} onPress={() => stepPreset(-1)} />
              <Text testID="simple-preset" class="flex-1 font-dot text-5xl leading-[52px] font-black tracking-[0.01em] text-foreground truncate">{props.status.preset.name}</Text>
              <DotIconButton glyph="arrowRight" label={copy.nextPreset} onPress={() => stepPreset(1)} />
            </View>
            <CurvePreview />
            <View class="flex-row flex-wrap items-center gap-8">
              <BypassToggle name="Refect" checked={!props.status.bypass} onChange={(e) => setBypass(!e.active)} />
              <AbControl status={props.status} />
            </View>
            <View class="flex-row flex-wrap items-center gap-3">
              <Button label={copy.browseProfiles} variant="accent" size="default" onPress={() => show("library")} />
              {props.status.preset.modified && saved() && <Button label={copy.saveChanges} variant="outline" size="default" onPress={() => command(`simple-save-${opened()}`, { cmd: "save", opened: opened() })} />}
              {props.status.preset.modified && !saved() && <Button label={copy.openAdvanced} variant="outline" size="default" onPress={() => setLook({ simple_mode: false })} />}
            </View>
            <Text class="text-xs leading-5 text-muted-foreground">{props.status.preset.modified ? copy.simpleDraft : copy.simpleSaved}</Text>
          </View>

          <View class={stacked() ? "gap-5 rounded-md border border-border bg-card p-6" : "w-[318px] shrink-0 gap-5 rounded-md border border-border bg-card p-6"}>
            <View class="flex-row items-center justify-between gap-3">
              <SectionLabel>{copy.tone}</SectionLabel>
              {trimmed() && <Button label={copy.toneReset} variant="link" size="small" onPress={resetTone} />}
            </View>
            <Text class="text-xs leading-5 text-muted-foreground">{copy.toneHint}</Text>
            <View class="flex-row items-end justify-around gap-4 pt-3 pb-1">
              <ToneFader label={copy.toneBass} value={bass()} onChange={(value) => setTone("bass", value)} />
              <ToneFader label={copy.toneMid} value={mid()} onChange={(value) => setTone("mid", value)} />
              <ToneFader label={copy.toneTreble} value={treble()} onChange={(value) => setTone("treble", value)} />
            </View>
          </View>
        </View>

        <View class="gap-4 rounded-md border border-border bg-card p-6">
          <View class="flex-row items-center justify-between gap-4">
            <SectionLabel>{savedProfiles().length > 0 ? copy.myProfiles : copy.quickProfiles}</SectionLabel>
            <Button label={copy.allProfiles} variant="link" size="small" onPress={() => show("library")} />
          </View>
          {quick().length === 0 ? (
            <Text class="text-sm leading-6 text-muted-foreground">{copy.profilesEmpty}</Text>
          ) : (
            <View class="gap-3">
              <View class="flex-row flex-wrap gap-3">
                {quick().map((preset) => <ProfileChip preset={preset} onPress={() => choosePreset(preset)} />)}
              </View>
              <Text class="text-xs text-muted-foreground">{copy.quickProfilesHint}</Text>
            </View>
          )}
        </View>

        <View class={stacked() ? "gap-6" : "flex-row items-start gap-6"}>
          <View class="flex-1 gap-5 rounded-md border border-border bg-card p-6">
            <SectionLabel>{copy.simpleOutput}</SectionLabel>
            <OutputMenu status={props.status} />
            <LevelMeter />
          </View>
          <View class={stacked() ? "gap-4 rounded-md border border-border bg-card p-6" : "w-[318px] shrink-0 gap-4 rounded-md border border-border bg-card p-6"}>
            <SectionLabel>{copy.apps}</SectionLabel>
            {props.status.apps.length === 0 ? (
              <Text class="text-sm leading-6 text-muted-foreground">{copy.simpleAppsEmpty}</Text>
            ) : (
              props.status.apps.map((app) => (
                <View class="flex-row items-center gap-3">
                  <Text class="flex-1 text-sm text-foreground truncate">{app.name}</Text>
                  <Text class="font-mono text-xs text-muted-foreground tabular-nums">{app.mute ? copy.muted : `${Math.round(app.volume * 100)}%`}</Text>
                </View>
              ))
            )}
          </View>
        </View>
      </View>
    </Scroll>
  );
}
