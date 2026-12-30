import { effect, mount, platform, View } from "nsh";
import { Window } from "nsh/desktop";
import "./assets/fonts/Doto.ttf";
import "./assets/fonts/InterVariable.ttf";
import "./assets/fonts/InterVariable-Italic.ttf";
import { EqualizerScreen } from "./src/equalizer";
import { followLook } from "./src/look";
import { MiniScreen } from "./src/mini";
import { mini, shown, syncMiniWindow } from "./src/window";

followLook();

// Windows and macOS get the system's title bar, border and buttons (Snap, drag and double-click zoom).
// A transparent window is frameless on Windows, so only Linux and macOS keep the glass backdrop.
const windows = platform.os === "windows";
const nativeFrame = windows || platform.os === "macos";
const titleBar: { style: "default"; controls: "system"; height: null } | undefined =
  nativeFrame ? { style: "default", controls: "system", height: null } : undefined;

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
  >
    <View class={`${mini() ? "" : "flex-1 "}bg-background text-foreground`}>
      {mini() ? <MiniScreen /> : <EqualizerScreen />}
    </View>
  </Window>
));
