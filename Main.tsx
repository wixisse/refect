import { effect, mount, platform, View } from "nsh";
import { Window } from "nsh/desktop";
import "./assets/fonts/Doto.ttf";
import "./assets/fonts/InterVariable.ttf";
import "./assets/fonts/InterVariable-Italic.ttf";
import { AppTitleBar, TITLE_BAR_HEIGHT, customChrome } from "./src/chrome";
import { EqualizerScreen } from "./src/equalizer";
import { followLook } from "./src/look";
import { MiniScreen } from "./src/mini";
import { mini, miniMaxed, setMini, shown, syncMiniWindow } from "./src/window";

followLook();

// Windows and macOS keep the native frame (shadow, resize edges, Snap and Stage Manager) while
// the app draws its own title bar and window controls inside it. A transparent window is
// frameless on Windows, so only Linux and macOS keep the glass backdrop.
const windows = platform.os === "windows";
const nativeFrame = customChrome;
const titleBar: { style: "hidden"; controls: "app"; height: number } | undefined =
  customChrome ? { style: "hidden", controls: "app", height: TITLE_BAR_HEIGHT } : undefined;

effect(() => {
  shown();
  Window.get("main");
  syncMiniWindow();
});

mount(() => (
  <Window
    id="main"
    open={shown()}
    transparent={!windows}
    backdrop={windows ? "none" : "window"}
    frame={nativeFrame ? "default" : undefined}
    titleBar={titleBar}
    resizable={nativeFrame ? true : undefined}
    movable={nativeFrame ? true : undefined}
    minimizable={nativeFrame ? true : undefined}
    maximizable={nativeFrame ? true : undefined}
    closable={nativeFrame ? true : undefined}
    shadow={nativeFrame ? true : undefined}
    onOpenChange={(e) => shown.set(e.open)}
    onBoundsChange={(e) => {
      if (!mini() || !miniMaxed(e.bounds.size)) return;
      const state = Window.get("main")?.state();
      if (state && !miniMaxed(state.bounds.size)) return;
      setMini(false, { keepPlacement: true });
    }}
    onModeChange={(e) => {
      if (mini() && !e.minimized && e.mode !== "normal") setMini(false, { keepPlacement: true });
    }}
  >
    <View class="flex-1 min-w-0 min-h-0 bg-background text-foreground">
      {customChrome ? (
        <>
          {!mini() && <AppTitleBar />}
          <View class="flex-1 min-w-0 min-h-0">{mini() ? <MiniScreen /> : <EqualizerScreen />}</View>
        </>
      ) : mini() ? (
        <MiniScreen />
      ) : (
        <EqualizerScreen />
      )}
    </View>
  </Window>
));
