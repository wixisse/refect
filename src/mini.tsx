import { cleanup, effect, keymap, Text, untracked, View } from "nsh";
import { TitleBar } from "nsh/base";
import { BypassToggle } from "ely/audio";
import { Button, SegmentedControl } from "ely/ui";
import { WindowBarControls, chromeOS, customChrome } from "./chrome";
import { copy } from "./copy";
import { LevelMeter } from "./controls";
import { signed } from "./format";
import { DotButton, DotIconButton } from "./icons";
import { command, preview, setAb, setBypass, setPreamp, status } from "./session";
import type { Listed } from "./session";
import { setMini } from "./window";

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

function MiniAb() {
  const ab = () => status()?.ab;
  return (
    <View class="h-12 flex-row items-center gap-2">
      {ab() ? (
        <>
          <SegmentedControl label={copy.ab} items={["A", "B"]} value={ab()!.slot} onChange={(e) => setAb({ slot: e.index === 1 ? "b" : "a" })} />
          <DotIconButton small glyph="close" label={copy.abStop} onPress={() => setAb({ stop: true })} />
        </>
      ) : (
        <Button label={copy.ab} variant="outline" size="small" onPress={() => setAb({ active: true })} />
      )}
    </View>
  );
}

/** The compact window: the preset, bypass, A/B, preamp and headroom, with a way back to the full equalizer. */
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
        },
        { when: "notEditing" },
      ),
    ];
    cleanup(() => remove.forEach((unbind) => unbind()));
  });
  const now = () => status();
  const os = chromeOS();
  const middle = os === "macos" ? "pl-1 pr-4" : os === "windows" ? "pl-4 pr-2" : "px-4";
  const bar = os === null ? "h-12" : "h-11";
  return (
    <View class="flex-1 w-full h-full min-w-0 min-h-0 pb-4 gap-2">
      {(now() || customChrome) && (
        <TitleBar class={`${bar} w-full shrink-0`}>
          {os === "macos" && <WindowBarControls />}
          <View class={`flex-1 min-w-0 h-full flex-row items-center gap-2 ${middle}`}>
            {now() && (
              <>
                <DotIconButton small glyph="arrowLeft" label={copy.previousPreset} onPress={() => stepPreset(-1)} />
                <DotIconButton small glyph="arrowRight" label={copy.nextPreset} onPress={() => stepPreset(1)} />
                <Text class="flex-1 min-w-0 font-dot text-2xl leading-8 font-black tracking-[0.02em] text-foreground truncate">{now()!.preset.name}</Text>
                <DotButton label={copy.fullMode} variant="quiet" size="small" onPress={() => setMini(false)} />
              </>
            )}
          </View>
          {os === "windows" && <WindowBarControls />}
        </TitleBar>
      )}
      {now() ? (
        <>
          <View class="px-4 h-12 shrink-0 flex-row items-center gap-3">
            <BypassToggle name="Refect" checked={!now()!.bypass} onChange={(e) => setBypass(!e.active)} />
            <MiniAb />
            <Text class="flex-1 min-w-0 text-right font-mono text-[10px] text-muted-foreground truncate">{now()!.output_label || copy.outputsEmpty}</Text>
          </View>
          <View class="px-4 h-8 shrink-0 flex-row items-center gap-2">
            <Text class="font-mono text-[10px] uppercase tracking-wider text-muted-foreground">{copy.preamp}</Text>
            <DotIconButton small glyph="minus" label={copy.preampDown} onPress={() => stepPreamp(-0.5)} />
            <Text class="w-16 text-center text-sm font-semibold text-foreground tabular-nums">{signed(now()!.preset.preamp)} dB</Text>
            <DotIconButton small glyph="plus" label={copy.preampUp} onPress={() => stepPreamp(0.5)} />
          </View>
          <View class="flex-1 min-h-0 px-4 justify-center">
            <LevelMeter />
          </View>
        </>
      ) : (
        <View class="flex-1 items-center justify-center">
          <Text class="text-muted-foreground">{copy.starting}</Text>
        </View>
      )}
    </View>
  );
}
