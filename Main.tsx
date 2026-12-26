import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import "./assets/fonts/Doto.ttf";
import "./assets/fonts/InterVariable.ttf";
import "./assets/fonts/InterVariable-Italic.ttf";
import { EqualizerScreen } from "./src/equalizer";
import { followLook } from "./src/look";
import { MiniScreen } from "./src/mini";
import { mini, shown } from "./src/window";

followLook();

mount(() => (
  <Window id="main" open={shown()} transparent backdrop="window" onOpenChange={(e) => shown.set(e.open)}>
    <View class={`${mini() ? "" : "flex-1 "}bg-background text-foreground`}>
      {mini() ? <MiniScreen /> : <EqualizerScreen />}
    </View>
  </Window>
));
