import { cleanup, computed, effect, keymap, signal, Text, View } from "nsh";
import type { InputRef } from "nsh";
import { Input } from "nsh/base";
import { DotIcon, DotIconButton } from "./icons";
import { copy } from "./copy";

/** ELY's quiet SearchField, except that a press anywhere on the row focuses the text. */
export function Search(props: { label: string; value: string; large?: boolean; onChange: (query: string) => void; onEscape?: () => void; onCommand?: () => void }) {
  let input: InputRef | undefined;
  const clear = () => {
    props.onChange("");
    input?.focus();
  };
  const focused = signal(false);
  const clearable = computed(() => focused() && props.value !== "");
  effect(() => {
    if (focused()) {
      // Escape empties a filled field; an empty one hands the key to the screen (onEscape).
      cleanup(keymap.bind("escape", () => (clearable() ? clear() : props.onEscape?.()), { when: "always" }));
    }
  });
  return (
    <View
      class={`${props.large ? "min-h-10" : "min-h-8"} shrink-0 flex-row items-center gap-2 px-3 py-1 border-b border-border focus-within:border-ring bg-popover`}
      testID="search"
      role="search"
      focusable={false}
      onPress={() => input?.focus()}
      onFocusIn={() => focused.set(true)}
      onFocusOut={() => focused.set(false)}
    >
      <View class="text-muted-foreground">
        <DotIcon glyph="search" />
      </View>
      <Input
        ref={(node: InputRef) => (input = node)}
        class="flex-1 min-w-0 self-stretch font-mono text-sm text-card-foreground placeholder:text-muted-foreground caret-ring"
        accessibilityLabel={props.label}
        placeholder={props.label}
        value={props.value}
        returnKeyType="search"
        autoCapitalize="none"
        autoCorrect={false}
        onChange={(e) => props.onChange(e.value)}
      />
      {props.value === "" && props.onCommand && (
        <View role="button" accessibilityLabel={copy.commandPalette} class="rounded-[4px] border border-border px-1.5 py-0.5 hover:bg-muted focus-visible:border-ring" onPress={props.onCommand}>
          <Text class="font-mono text-[10px] text-muted-foreground">{keymap.label("mod+k")}</Text>
        </View>
      )}
      {props.value !== "" && <DotIconButton glyph="close" label={copy.clearSearch} onPress={clear} />}
    </View>
  );
}
