import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import "./assets/fonts/Doto.ttf";
import "./assets/fonts/InterVariable.ttf";
import "./assets/fonts/InterVariable-Italic.ttf";
import { EqualizerScreen } from "./src/equalizer";
import { followLook } from "./src/look";
import { shown } from "./src/window";

followLook();

mount(() => (
  <Window id="main" open={shown()} onOpenChange={(e) => shown.set(e.open)}>
    <View class="flex-1 bg-background text-foreground">
      <EqualizerScreen />
    </View>
  </Window>
));
