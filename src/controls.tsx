import { batch, computed, cleanup, effect, signal, Text, untracked, View } from "nsh";
import { Button, LedBar } from "ely/ui";
import { Session } from "refect-native";
import { copy } from "./copy";
import { signed } from "./format";
import { DotIcon, DotIconButton, GhostIconButton } from "./icons";
import { tint } from "./look";
import { Dropdown } from "./menu";
import type { DropdownItem } from "./menu";
import { setAb, setAutoOutput, setOutput, status } from "./session";
import { shown } from "./window";
import type { Output, Status } from "./session";

export function AbControl(props: { status: Status }) {
  const ab = () => props.status.ab;
  return (
    <View class="h-12 flex-row items-center gap-3">
      {ab() ? (
        <>
          <View role="group" accessibilityLabel={copy.ab} class="h-8 flex-row rounded-[4px] border-2 border-foreground bg-card overflow-hidden">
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
          <GhostIconButton glyph="check" label={copy.abMatch} accent={props.status.appearance.colors.accent} on={ab()!.match} onPress={() => setAb({ match: !untracked(() => ab()!.match) })} />
          <DotIconButton glyph="close" label={copy.abStop} onPress={() => setAb({ stop: true })} />
        </>
      ) : (
        <Button label={copy.ab} variant="outline" size="small" onPress={() => setAb({ active: true })} />
      )}
    </View>
  );
}

export function OutputMenu(props: { status: Status; compact?: boolean; class?: string }) {
  // The dropdown's children outlive a single render; read the live status so
  // the follow switch flips both ways while the menu stays open.
  const current = () => status() ?? props.status;
  const none = computed(() => current().outputs.length === 0);
  const many = computed(() => current().outputs.length > 1);
  const chosen = () => current().outputs.find((output) => output.selected)?.label ?? (current().outputs.length ? copy.output : copy.outputsEmpty);
  const hovered = signal(false);
  const focused = signal(false);
  const lit = () => hovered() || focused();
  const accent = () => current().appearance.colors.accent;
  const choose = (name: string) => {
    // A manual pick holds until the next headphone arrives; auto-switch stays on.
    setOutput(name);
  };
  return (
    <Dropdown
      align="end"
      trigger={
        <View
          role="button"
          accessibilityLabel={copy.output}
          accessibilityValue={{ text: chosen() }}
          class={props.compact
            ? `h-8 min-w-0 flex-row items-center gap-1.5 rounded-[4px] border border-border bg-card px-2 transition duration-100 ease-out ${props.class ?? ""}`
            : `h-12 max-w-[240px] flex-row items-center gap-3 rounded-md border px-3 transition duration-100 ease-out ${props.class ?? ""}`}
          style={props.compact
            ? { backgroundColor: lit() ? tint(accent(), "24") : undefined, borderColor: lit() ? tint(accent(), "80") : undefined }
            : { backgroundColor: lit() ? tint(accent(), "24") : "transparent", borderColor: lit() ? tint(accent(), "80") : "transparent" }}
          onMouseEnter={() => hovered.set(true)}
          onMouseLeave={() => hovered.set(false)}
          onFocusIn={() => focused.set(true)}
          onFocusOut={() => focused.set(false)}
        >
          <Text class={`min-w-0 shrink truncate font-semibold text-foreground ${props.compact ? "text-xs" : "text-sm"}`}>{chosen()}</Text>
          <View class={lit() ? "text-accent" : "text-muted-foreground"}>
            <DotIcon glyph="chevronDown" small={props.compact} />
          </View>
        </View>
      }
      empty={none() ? copy.outputsEmpty : undefined}
      items={() => {
        const now = current();
        const list: DropdownItem[] = [];
        if (many()) {
          for (const output of now.outputs) {
            list.push({
              key: output.name,
              role: "menuitemradio",
              label: output.label,
              detail: output.detail,
              checked: output.selected,
              onSelect: () => choose(output.name),
            });
          }
        }
        list.push({
          key: "auto-switch",
          label: copy.followOutput,
          detail: copy.followOutputHint,
          checked: now.auto_output,
          closeOnSelect: false,
          onSelect: () => setAutoOutput(!untracked(() => current().auto_output)),
        });
        return list;
      }}
    />
  );
}

const LEVEL_FRAME = 50;

/** The output's RMS level on ELY's gallery LedBar, with RMS and peak headroom readouts. */
export function LevelMeter(props: { fill?: boolean; segments?: number } = {}) {
  const level = signal(0);
  const rmsDb = signal(-60);
  const headroom = signal(60);
  effect(() => {
    if (!shown()) return;
    let live = true;
    const sample = () => {
      const readRms = (Session as { rms?: () => number }).rms;
      const rms = readRms ? readRms() : 0;
      const readHeadroom = (Session as { headroom?: () => number }).headroom;
      const left = readHeadroom ? readHeadroom() : 60;
      batch(() => {
        if (Number.isFinite(rms)) {
          const db = rms > 1e-5 ? Math.max(-60, Math.min(0, 20 * Math.log10(rms))) : -60;
          const next = Math.round(Math.min(1, Math.max(0, (db + 60) / 60)) * 1000) / 1000;
          if (db !== untracked(rmsDb)) rmsDb.set(db);
          if (next !== untracked(level)) level.set(next);
        }
        if (Number.isFinite(left) && left !== untracked(headroom)) headroom.set(left);
      });
    };
    queueMicrotask(() => live && sample());
    const meter = setInterval(sample, LEVEL_FRAME);
    cleanup(() => {
      live = false;
      clearInterval(meter);
    });
  });
  const clipping = () => headroom() < 0;
  return (
    <View testID="level" class={`${props.fill ? "w-full" : "w-[232px]"} max-w-full gap-1`}>
      <LedBar label={copy.outputLevel} value={level()} readout="{value}%" segments={props.segments ?? 20} size="small" />
      <View class="flex-row items-center justify-between gap-2">
        <Text class="font-mono text-[10px] text-muted-foreground tabular-nums">{copy.levelRms(signed(rmsDb()))}</Text>
        <Text class={clipping() ? "font-mono text-[10px] text-destructive tabular-nums" : "font-mono text-[10px] text-muted-foreground tabular-nums"}>{clipping() ? copy.levelClip(Math.abs(headroom()).toFixed(1)) : copy.levelHeadroom(headroom().toFixed(1))}</Text>
      </View>
    </View>
  );
}
