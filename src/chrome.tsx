import { platform, Text, View } from "nsh";
import { TitleBar } from "nsh/base";
import { windowState } from "nsh/desktop";
import type { WindowControl } from "nsh/desktop";
import { copy } from "./copy";
import { DotIcon } from "./icons";
import type { DotGlyph } from "./icons";

/** The custom window chrome is drawn on Windows and macOS, where the frame stays native. */
export type ChromeOS = "windows" | "macos";

export function chromeOS(): ChromeOS | null {
  return platform.os === "windows" ? "windows" : platform.os === "macos" ? "macos" : null;
}

export const customChrome = chromeOS() !== null;
export const TITLE_BAR_HEIGHT = 44;

function focused() {
  return windowState()?.focused !== false;
}

function maximized() {
  const mode = windowState()?.mode;
  return mode === "maximized" || mode === "fullScreen";
}

/** macOS-style lights, drawn by the app at the left of the bar. */
function MacControls() {
  const lights = () => [
    { control: "close" as const, label: copy.windowClose, glyph: "close" as const, color: "#ff5f57" },
    { control: "minimize" as const, label: copy.windowMinimize, glyph: "minus" as const, color: "#febc2e" },
    {
      control: "maximize" as const,
      label: maximized() ? copy.windowRestore : copy.windowMaximize,
      glyph: maximized() ? ("restore" as const) : ("maximize" as const),
      color: "#28c840",
    },
  ];
  return (
    <View class="h-full flex-row items-center gap-2 pl-3 pr-2">
      {lights().map((light) => (
        <View
          role="button"
          focusable
          accessibilityLabel={light.label}
          desktop={{ windowDrag: false, windowControl: light.control }}
          class="group size-7 shrink-0 items-center justify-center rounded-full focus-visible:bg-muted"
        >
          <View
            class={`size-4 items-center justify-center rounded-full border border-border ${focused() ? "" : "bg-muted"}`}
            style={{ backgroundColor: focused() ? light.color : undefined }}
          >
            <View class={focused() ? "opacity-0 group-hover:opacity-100" : "opacity-0"} style={{ color: "#00000099" }}>
              <DotIcon glyph={light.glyph} small />
            </View>
          </View>
        </View>
      ))}
    </View>
  );
}

/** Windows-style caption keys at the right: native hit-testing gives Snap Layouts and hover fills. */
function CaptionKey(props: { control: WindowControl; label: string; glyph: DotGlyph; close?: boolean }) {
  const look = props.close
    ? "text-foreground hover:bg-destructive hover:text-[#ffffff] active:bg-destructive"
    : "text-foreground hover:bg-muted active:bg-muted";
  return (
    <View
      role="button"
      focusable
      accessibilityLabel={props.label}
      desktop={{ windowDrag: false, windowControl: props.control }}
      class={`h-11 w-[46px] shrink-0 items-center justify-center border border-transparent focus-visible:border-ring ${look}`}
    >
      <DotIcon glyph={props.glyph} small />
    </View>
  );
}

function WindowsControls() {
  const max = () => maximized();
  return (
    <View class="h-full flex-row items-stretch">
      <CaptionKey control="minimize" label={copy.windowMinimize} glyph="minus" />
      <CaptionKey control="maximize" label={max() ? copy.windowRestore : copy.windowMaximize} glyph={max() ? "restore" : "maximize"} />
      <CaptionKey control="close" label={copy.windowClose} glyph="close" close />
    </View>
  );
}

/** The app-drawn window controls for one platform, used by the full and compact bars. */
export function WindowBarControls(props?: { os?: ChromeOS }) {
  const os = props?.os ?? chromeOS();
  if (os === "macos") return <MacControls />;
  if (os === "windows") return <WindowsControls />;
  return <View />;
}

/** The full window's title row: the brand and the app's own window controls. */
export function AppTitleBar(props?: { os?: ChromeOS }) {
  const os = props?.os ?? chromeOS();
  if (!os) return <View />;
  const mac = os === "macos";
  return (
    <TitleBar class="h-11 w-full shrink-0 border-b border-border bg-card">
      {mac && <MacControls />}
      <View class={`h-full flex-1 min-w-0 flex-row items-center gap-2 ${mac ? "pl-1 pr-4" : "pl-4 pr-2"}`}>
        <View class={`size-2.5 shrink-0 border-2 border-foreground ${focused() ? "bg-accent" : "bg-muted"}`} />
        <Text class={`font-dot text-lg leading-6 font-black tracking-[0.02em] uppercase ${focused() ? "text-foreground" : "text-muted-foreground"}`}>REFECT</Text>
      </View>
      {!mac && <WindowsControls />}
    </TitleBar>
  );
}
