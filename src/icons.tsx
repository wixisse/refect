import { signal, Text, View } from "nsh";
import { tint } from "./look";

/** A glyph drawn as a dot matrix, in the dot style of the Doto headings. */
export type DotGlyph = "plus" | "library" | "settings" | "arrowLeft" | "arrowRight" | "chevronDown" | "chevronRight" | "menu" | "close" | "more" | "search" | "check" | "edit" | "undo" | "redo" | "trash" | "minus" | "maximize" | "restore" | "copy" | "download" | "mini" | "pin" | "expand";

const PATTERNS: Record<DotGlyph, string[]> = {
  plus: ["...#...", "...#...", "...#...", "#######", "...#...", "...#...", "...#..."],
  library: ["###.###", "###.###", "#.#.#.#", "#.#.#.#", "#.#.#.#", "#.#.#.#", "#######"],
  settings: ["...#...", "#######", "...#...", ".......", ".#.....", "#######", ".#....."],
  arrowLeft: ["...#...", "..#....", ".#.....", "#######", ".#.....", "..#....", "...#..."],
  arrowRight: ["...#...", "....#..", ".....#.", "#######", ".....#.", "....#..", "...#..."],
  chevronDown: [".......", "#.....#", ".#...#.", "..#.#..", "...#...", ".......", "......."],
  chevronRight: [".......", "..#....", "...#...", "....#..", "...#...", "..#....", "......."],
  menu: [".......", "#######", ".......", "#######", ".......", "#######", "......."],
  close: ["#.....#", ".#...#.", "..#.#..", "...#...", "..#.#..", ".#...#.", "#.....#"],
  more: [".......", ".......", ".......", ".#.#.#.", ".......", ".......", "......."],
  search: [".###...", "#...#..", "#...#..", "#...#..", ".####..", ".....#.", "......#"],
  check: [".......", "......#", ".....#.", "#...#..", ".#.#...", "..#....", "......."],
  edit: [".....##", "....##.", "...##..", "..##...", ".##....", "##.....", "#......"],
  undo: ["...#...", "..#....", ".#.....", "#######", ".#.....", "..#....", "...#..."],
  redo: ["...#...", "....#..", ".....#.", "#######", ".....#.", "....#..", "...#..."],
  trash: ["..###..", "#######", ".#...#.", ".#...#.", ".#...#.", ".#...#.", "..###.."],
  minus: [".......", ".......", ".......", "#######", ".......", ".......", "......."],
  maximize: ["#######", "#.....#", "#.....#", "#.....#", "#.....#", "#.....#", "#######"],
  restore: ["..#####", "..#...#", "#####.#", "#...#.#", "#...#.#", "#...###", "#####.."],
  copy: ["####...", "#..#...", "#..#...", "#######", "...#..#", "...#..#", "...####"],
  download: ["...#...", "...#...", "...#...", ".#...#.", "..#.#..", "...#...", "#######"],
  mini: ["#######", "#.....#", "#.....#", "#..###.", "#..#.#.", "#..###.", "#######"],
  pin: ["...#...", "..#.#..", ".#####.", "..#.#..", "..#.#..", "...#...", "...#..."],
  expand: ["#.....#", ".#...#.", "..#.#..", "...#...", "..#.#..", ".#...#.", "#.....#"],
};

export function DotIcon(props: { glyph: DotGlyph; class?: string; small?: boolean }) {
  const rows = PATTERNS[props.glyph];
  const on = props.small ? "size-[1px] bg-current" : "size-[2px] rounded-full bg-current";
  const off = props.small ? "size-[1px]" : "size-[2px]";
  return (
    <View class={`shrink-0 gap-[1px] ${props.class ?? ""}`}>
      {rows.map((row) => (
        <View class="flex-row gap-[1px]">
          {[...row].map((dot) => <View class={dot === "#" ? on : off} />)}
        </View>
      ))}
    </View>
  );
}

/** Button looks matching ELY's Button, with a dotted glyph before the label. */
export function DotButton(props: { label: string; glyph?: DotGlyph; variant?: "primary" | "quiet"; size?: "small" | "default"; onPress: () => void; class?: string }) {
  const label = props.label.toUpperCase();
  const height = props.size === "small" ? "min-h-8" : "min-h-10";
  const look =
    props.variant === "primary"
      ? "border-primary bg-primary text-primary-foreground active:border-accent active:bg-accent active:text-accent-foreground"
      : "border-muted-foreground bg-card text-muted-foreground hover:bg-muted hover:text-foreground active:border-primary active:bg-primary active:text-primary-foreground";
  return (
    <View role="button" accessibilityLabel={label} class={`${height} px-2 py-1 flex-row items-center justify-center gap-1.5 rounded-[4px] border-2 font-mono text-xs font-medium uppercase focus-visible:border-ring ${look} ${props.class ?? ""}`} onPress={props.onPress}>
      {props.glyph && <DotIcon glyph={props.glyph} />}
      <Text class="text-xs font-mono font-medium uppercase">{label}</Text>
    </View>
  );
}

/** A borderless icon trigger whose hover and focus use a soft accent-tinted pill. */
export function GhostIconButton(props: { glyph: DotGlyph; label: string; accent: string; lit?: boolean; on?: boolean; onPress?: () => void }) {
  const hovered = signal(false);
  const focused = signal(false);
  const active = () => props.lit === true || hovered() || focused();
  return (
    <View
      role="button"
      accessibilityLabel={props.label}
      class="w-8 h-8 shrink-0 items-center justify-center rounded-md border transition duration-100 ease-out"
      style={{
        backgroundColor: active() ? tint(props.accent, "24") : "transparent",
        borderColor: active() ? tint(props.accent, "80") : "transparent",
      }}
      onMouseEnter={() => hovered.set(true)}
      onMouseLeave={() => hovered.set(false)}
      onFocusIn={() => focused.set(true)}
      onFocusOut={() => focused.set(false)}
      onPress={props.onPress}
    >
      <DotIcon glyph={props.glyph} class={props.on === true || active() ? "text-accent" : "text-muted-foreground"} />
    </View>
  );
}

/** An icon-only button in ELY's quiet IconButton look. */
export function DotIconButton(props: { glyph: DotGlyph; label: string; onPress: () => void; small?: boolean }) {
  return (
    <View role="button" accessibilityLabel={props.label} class={`${props.small ? "size-6" : "size-8"} shrink-0 items-center justify-center rounded-[4px] border-2 border-muted-foreground bg-card text-muted-foreground hover:bg-muted hover:text-foreground active:border-primary active:bg-primary active:text-primary-foreground focus-visible:border-ring`} onPress={props.onPress}>
      <DotIcon glyph={props.glyph} small={props.small} />
    </View>
  );
}
