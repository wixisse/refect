import { mount, View } from "nsh";
import { AppTitleBar } from "../src/chrome";

mount(() => (
  <View class="flex-1 min-w-0 min-h-0 flex-col bg-background text-foreground">
    <AppTitleBar os="windows" />
    <View class="flex-1 bg-background" />
  </View>
));
