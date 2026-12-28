import { Scroll, Text, untracked, View } from "nsh";
import { BypassToggle } from "ely/audio";
import { Button } from "ely/ui";
import { AbControl, LevelMeter, OutputMenu } from "./controls";
import { copy } from "./copy";
import { DotIconButton } from "./icons";
import { command, opened, preview, setBypass, setLook, status } from "./session";
import type { Status } from "./session";
import { narrow } from "./slide";
import { show } from "./window";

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

/** The simplified view: the current preset, its essentials, and a way back to the full editor. */
export function SimpleScreen(props: { status: Status }) {
  const saved = () => props.status.library.some((preset) => preset.active && preset.group_key === "saved");
  const problems = () => [props.status.error].filter(Boolean) as string[];
  return (
    <Scroll class="flex-1" contentClass={narrow() ? "p-8 gap-8" : "p-12 gap-10"} fadingEdgeLength={{ start: 24, end: 24 }}>
      <View class="w-full max-w-[1000px] self-center gap-8">
        <View class={narrow() ? "gap-4" : "flex-row items-center gap-4"}>
          <View class="flex-1 flex-row items-center gap-4">
            <Text class="font-dot text-4xl leading-[48px] font-black tracking-[0.02em] text-foreground">Refect</Text>
            <View class="h-8 items-center rounded-[4px] border border-border px-2">
              <Text class="font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground">{copy.simpleBadge}</Text>
            </View>
          </View>
          <View class="flex-row items-center gap-3">
            <Button label={copy.settings} variant="outline" size="small" onPress={() => show("settings")} />
            <Button label={copy.openAdvanced} variant="accent" size="small" onPress={() => setLook({ simple_mode: false })} />
          </View>
        </View>

        {problems().length > 0 && (
          <View class="rounded-md border border-destructive/40 bg-card p-5 gap-2">
            {problems().map((text) => (
              <Text role="alert" class="text-sm leading-5 text-destructive">{text}</Text>
            ))}
            <View class="flex-row">
              <Button label={copy.checkSetup} variant="link" size="small" onPress={() => show("checkup")} />
            </View>
          </View>
        )}

        <View class={narrow() ? "gap-8" : "flex-row items-start gap-8"}>
          <View class={`flex-1 gap-8 rounded-md border-2 border-foreground bg-card ${narrow() ? "p-6" : "p-9"}`}>
            <Text class="font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">{copy.currentPreset}</Text>
            <View class="flex-row items-center gap-4">
              <DotIconButton glyph="arrowLeft" label={copy.previousPreset} onPress={() => stepPreset(-1)} />
              <Text testID="simple-preset" class="flex-1 font-dot text-5xl leading-[52px] font-black tracking-[0.01em] text-foreground truncate">{props.status.preset.name}</Text>
              <DotIconButton glyph="arrowRight" label={copy.nextPreset} onPress={() => stepPreset(1)} />
            </View>
            <View class="flex-row flex-wrap items-center gap-8">
              <BypassToggle name="Refect" checked={!props.status.bypass} onChange={(e) => setBypass(!e.active)} />
              <AbControl status={props.status} />
            </View>
            <View class="flex-row flex-wrap items-center gap-4">
              <Button label={copy.browseProfiles} variant="accent" size="default" onPress={() => show("library")} />
              {props.status.preset.modified && saved() && <Button label={copy.saveChanges} variant="outline" size="default" onPress={() => command(`simple-save-${opened()}`, { cmd: "save", opened: opened() })} />}
            </View>
            <Text class="text-xs leading-5 text-muted-foreground">{props.status.preset.modified && saved() ? copy.simpleDraft : copy.simpleSaved}</Text>
          </View>

          <View class={narrow() ? "gap-6" : "w-[330px] gap-6"}>
            <View class="gap-6 rounded-md border border-border bg-card p-6">
              <Text class="font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">{copy.simpleOutput}</Text>
              <OutputMenu status={props.status} />
              <LevelMeter />
              <View class="flex-row items-center gap-4">
                <Button label={copy.checkSetup} variant="outline" size="small" onPress={() => show("checkup")} />
              </View>
            </View>
            <View class="gap-4 rounded-md border border-border bg-card p-6">
              <Text class="font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">{copy.simpleApps}</Text>
              {props.status.apps.length === 0 ? (
                <Text class="text-sm text-muted-foreground">{copy.simpleAppsEmpty}</Text>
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
      </View>
    </Scroll>
  );
}
