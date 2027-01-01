import { platform, Scroll, Text, View } from "nsh";
import { Button } from "ely/ui";
import { copy } from "./copy";
import { DotButton } from "./icons";
import { css } from "./look";
import { rate, refused } from "./session";
import type { Status } from "./session";

function Row(row: { label: string; value: string; detail?: string; warning?: boolean; first?: boolean }) {
  return (
    <View class={`flex-row items-start gap-6 ${row.first ? "" : "border-t border-border"} py-4`}>
      <Text class="w-24 shrink-0 font-mono text-[10px] font-medium uppercase tracking-wider text-muted-foreground pt-0.5">{row.label}</Text>
      <View class="flex-1 gap-1">
        <Text class={row.warning ? "text-sm font-semibold text-destructive" : "text-sm font-semibold text-foreground"}>{row.value}</Text>
        {row.detail ? <Text class="text-xs leading-5 text-muted-foreground">{row.detail}</Text> : null}
      </View>
    </View>
  );
}

/** Plain-language status and next steps for setting up Refect. */
export function Checkup(props: { status: Status; onBack: () => void; onSettings: () => void }) {
  const engineLabel = () => {
    switch (props.status.engine) {
      case "running": return copy.setupEngineRunning;
      case "starting": return copy.setupEngineStarting;
      case "disabled": return copy.setupEngineDisabled;
      default: return copy.setupEngineError;
    }
  };
  const issues = () => {
    const list: string[] = [];
    const messages = [props.status.error, ...Object.values(refused())].filter(Boolean) as string[];
    for (const message of messages) if (!list.includes(message)) list.push(message);
    if (props.status.engine !== "running") list.push(copy.setupEngineHelp);
    if (props.status.outputs.length === 0) list.push(copy.setupOutputsNone);
    else if (!props.status.outputs.some((output) => output.selected)) list.push(copy.setupOutputHelp);
    return list;
  };
  const hints = () => {
    const list: string[] = [];
    if (props.status.error?.includes("Omarchy theme")) list.push(copy.setupOmarchyHint);
    if (platform.os === "linux") list.push(copy.setupLinuxHint);
    else if (platform.os === "windows") list.push(copy.setupWindowsHint);
    else if (platform.os === "macos") list.push(copy.setupMacHint);
    return list;
  };
  const apps = () => props.status.apps.length === 0
    ? copy.setupNoApps
    : props.status.apps.map((app) => `${app.name} ${app.mute ? copy.muted : `${Math.round(app.volume * 100)}%`}`).join(" · ");
  const presetDetail = () => {
    const active = props.status.library.find((preset) => preset.active);
    const source = active ? (active.group_key === "saved" ? copy.setupPresetSaved : copy.setupPresetBundled) : "";
    return [props.status.preset.modified ? copy.setupPresetDraft : "", source].filter(Boolean).join(" ");
  };
  const themeName = () => props.status.appearance.theme_pack_name || copy.setupThemeDefault;
  const okColor = css(props.status.appearance.colors.ok);
  return (
    <View class="w-full max-w-[1024px] flex-1 gap-8">
      <View class="flex-row items-center gap-9">
        <Text class="flex-1 font-dot text-4xl leading-[48px] font-black tracking-[0.02em] text-foreground">{copy.setupTitle}</Text>
        <DotButton label={copy.back} glyph="arrowLeft" variant="quiet" onPress={props.onBack} />
      </View>
      <Scroll class="flex-1" fadingEdgeLength={24}>
        <View class="gap-6 pt-1 pb-12 pr-6">
          {issues().length === 0 ? (
            <View class="flex-row items-center gap-3 rounded-md border border-border bg-card px-5 py-4">
              <View class="w-2 h-2 rounded-full" style={{ backgroundColor: okColor }} />
              <Text class="text-sm font-semibold text-foreground">{copy.setupAllGood}</Text>
            </View>
          ) : (
            <View class="gap-3 rounded-md border border-destructive bg-card px-5 py-4">
              <Text class="text-sm font-semibold text-destructive">{copy.setupIssues}</Text>
              {issues().map((text) => <Text role="alert" class="text-sm leading-5 text-destructive">{text}</Text>)}
            </View>
          )}

          <View class="rounded-md border border-border bg-card px-6 py-2">
            <Row first label={copy.setupEngine} value={engineLabel()} warning={props.status.engine !== "running"} />
            <Row label={copy.setupOutput} value={props.status.output_label || copy.outputsEmpty} detail={props.status.outputs.length === 0 ? copy.setupOutputsNone : props.status.auto_output ? copy.setupOutputAuto : copy.setupOutputManual} warning={props.status.outputs.length === 0} />
            <Row label={copy.setupPreset} value={props.status.preset.name} detail={`${copy.setupPreset} ${props.status.preset.preamp >= 0 ? "+" : ""}${props.status.preset.preamp.toFixed(1)} dB${presetDetail() ? ` · ${presetDetail()}` : ""}`} />
            <Row label={copy.setupApps} value={apps()} detail={platform.os === "linux" ? copy.setupLinuxHint : platform.os === "windows" ? copy.setupWindowsHint : platform.os === "macos" ? copy.setupMacHint : ""} />
            <Row label={copy.setupTheme} value={props.status.appearance.dark ? `Dark · ${themeName()}` : `Light · ${themeName()}`} />
            <Row label={copy.setupSampleRate} value={rate() > 0 ? `${(rate() / 1000).toFixed(1)} kHz` : "—"} />
            <Row label={copy.setupUnderruns} value={props.status.engine === "running" ? String(props.status.underruns) : "—"} warning={props.status.underruns > 0} />
            <Row label={copy.chainLock} value={props.status.chain_lock ? copy.switchOn : copy.switchOff} />
          </View>

          {hints().length > 0 && (
            <View class="gap-3">
              <Text class="font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">Notes</Text>
              {hints().map((hint) => <Text class="text-sm leading-6 text-muted-foreground">{hint}</Text>)}
              <Text class="text-sm leading-6 text-muted-foreground">{copy.setupMoreHelp}</Text>
            </View>
          )}

          <View class="flex-row flex-wrap items-center gap-4">
            <Button label={copy.settings} variant="outline" size="small" onPress={props.onSettings} />
          </View>
        </View>
      </Scroll>
    </View>
  );
}
