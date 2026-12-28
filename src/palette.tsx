import { cleanup, computed, effect, keymap, Scroll, signal, Text, untracked, View } from "nsh";
import type { InputRef } from "nsh";
import { Dialog, Input } from "nsh/base";
import { Session } from "refect-native";
import { copy } from "./copy";
import { DotIcon } from "./icons";
import type { DotGlyph } from "./icons";
import { command, preview, recent, redoEdit, setAb, setAutoPreamp, setBypass, setLook, setOutput, setSpatial, status, undoEdit } from "./session";
import { canRedo, canUndo } from "./session";
import { setMini, show } from "./window";

export const paletteOpen = signal(false);
export const shortcutsOpen = signal(false);

export function openPalette() {
  shortcutsOpen.set(false);
  paletteOpen.set(true);
}

export function closePalette() {
  paletteOpen.set(false);
}

export function openShortcuts() {
  paletteOpen.set(false);
  shortcutsOpen.set(true);
}

export function closeShortcuts() {
  shortcutsOpen.set(false);
}

export function togglePalette() {
  if (untracked(paletteOpen)) closePalette();
  else openPalette();
}

export function toggleShortcuts() {
  if (untracked(shortcutsOpen)) closeShortcuts();
  else openShortcuts();
}

interface Entry {
  id: string;
  section: string;
  label: string;
  hint?: string;
  glyph?: DotGlyph;
  run: () => void;
}

const query = signal("");
const cursor = signal(0);

const base = computed<Entry[]>(() => {
  const now = status();
  if (!now) return [];
  const page = (name: "equalizer" | "library" | "settings" | "checkup") => () => show(name);
  const entries: Entry[] = [
    { id: "page-equalizer", section: copy.palettePages, label: copy.equalizer, glyph: "settings", run: page("equalizer") },
    { id: "page-library", section: copy.palettePages, label: copy.library, glyph: "library", run: page("library") },
    { id: "page-settings", section: copy.palettePages, label: copy.settings, glyph: "settings", run: page("settings") },
    { id: "page-checkup", section: copy.palettePages, label: copy.checkSetup, glyph: "check", run: page("checkup") },
  ];
  const pick = (preset: { name: string; file: string | null; catalog_id: string | null }, section: string): Entry => ({
    id: `${section}-${preset.file ?? preset.name}`,
    section,
    label: preset.name,
    hint: copy[now.library.find((item) => item.name === preset.name && item.file === preset.file)?.group_key ?? "community"],
    glyph: "library",
    run: () => {
      command(`palette-select-${preset.file ?? preset.name}`, { cmd: "select", name: preset.name, file: preset.file, catalog_id: preset.catalog_id });
      preview(null);
      show("equalizer");
    },
  });
  for (const entry of recent()) {
    if (now.library.some((preset) => preset.name === entry.name && preset.file === entry.file)) entries.push(pick(entry, copy.paletteRecent));
  }
  for (const preset of now.library) {
    entries.push({
      id: `preset-${preset.file ?? preset.name}`,
      section: copy.palettePresets,
      label: preset.name,
      hint: copy[preset.group_key],
      glyph: "library",
      run: () => {
        command(`palette-select-${preset.file ?? preset.name}`, { cmd: "select", name: preset.name, file: preset.file, catalog_id: preset.catalog_id });
        preview(null);
        show("equalizer");
      },
    });
  }
  for (const output of now.outputs) {
    entries.push({
      id: `output-${output.name}`,
      section: copy.paletteOutputs,
      label: output.label,
      hint: output.selected ? copy.output : "",
      glyph: "chevronRight",
      run: () => setOutput(output.name),
    });
  }
  const action = (id: string, label: string, hint: string, glyph: DotGlyph, run: () => void) => {
    entries.push({ id: `action-${id}`, section: copy.paletteActions, label, hint, glyph, run });
  };
  action("bypass", copy.bypassEqualizer, now.bypass ? copy.switchOn : copy.switchOff, "minus", () => setBypass(!untracked(status)!.bypass));
  if (now.ab) {
    action("ab-stop", copy.abStop, copy.ab, "close", () => setAb({ stop: true }));
    action("ab-match", copy.abMatch, now.ab.match ? copy.switchOn : copy.switchOff, "check", () => setAb({ match: !untracked(status)!.ab?.match }));
  } else {
    action("ab-start", copy.abStart, copy.ab, "check", () => setAb({ active: true }));
  }
  action("auto-preamp", copy.autoPreamp, now.auto_preamp ? copy.switchOn : copy.switchOff, "settings", () => setAutoPreamp(!untracked(status)!.auto_preamp));
  action("mini", copy.miniMode, "", "mini", () => setMini(true));
  action("checkup", copy.checkSetup, "", "check", () => show("checkup"));
  action("spatial", copy.spatial, now.spatial.enabled ? copy.switchOn : copy.switchOff, "settings", () => setSpatial({ enabled: !untracked(status)!.spatial.enabled }));
  action("suggest", copy.suggestAction, "", "library", () => show("library"));
  action("rescan", copy.rescan, "", "search", () => void command("rescan", { cmd: "rescan" }));
  if (canUndo()) action("undo", copy.undo, "", "undo", () => void undoEdit());
  if (canRedo()) action("redo", copy.redo, "", "redo", () => void redoEdit());
  action("shortcuts", copy.shortcutSheet, "", "more", openShortcuts);
  return entries;
});

const themes = computed<{ id: string; name: string }[]>(() => {
  const now = status();
  if (!now) return [];
  try {
    return JSON.parse(Session.themes(now.look.accent, now.appearance.dark));
  } catch {
    return [];
  }
});

const visible = computed<Entry[]>(() => {
  const wanted = query().trim().toLowerCase();
  const counts = new Map<string, number>();
  const matches: Entry[] = [];
  for (const entry of base()) {
    const haystack = `${entry.label} ${entry.hint ?? ""} ${entry.section}`.toLowerCase();
    if (wanted !== "" && !haystack.includes(wanted)) continue;
    if (wanted === "" && entry.section === copy.palettePresets && recent().some((item) => item.name === entry.label)) continue;
    const count = counts.get(entry.section) ?? 0;
    if (wanted === "" && entry.section === copy.paletteRecent && count >= 4) continue;
    if (wanted === "" && entry.section === copy.palettePresets && count >= 5) continue;
    if (wanted === "" && entry.section === copy.paletteActions && count >= 5 && entry.id !== "action-shortcuts") continue;
    counts.set(entry.section, count + 1);
    matches.push(entry);
  }
  if (wanted !== "") {
    for (const theme of themes()) {
      const name = theme.name || copy.themeDefault;
      if (!name.toLowerCase().includes(wanted) && !theme.id.toLowerCase().includes(wanted)) continue;
      matches.push({
        id: `theme-${theme.id}`,
        section: copy.paletteThemes,
        label: name,
        hint: copy.theme,
        glyph: "settings",
        run: () => setLook({ theme_pack: theme.id }),
      });
      if (matches.filter((entry) => entry.section === copy.paletteThemes).length >= 8) break;
    }
  }
  return matches;
});

function PaletteOverlay() {
  let input: InputRef | undefined;
  const move = (delta: number) => {
    const total = untracked(visible).length;
    if (total > 0) cursor.set(Math.min(total - 1, Math.max(0, untracked(cursor) + delta)));
  };
  const choose = (item?: Entry) => {
    const picked = item ?? untracked(visible)[untracked(cursor)];
    if (!picked) return;
    closePalette();
    picked.run();
  };
  effect(() => {
    if (!paletteOpen()) return;
    queueMicrotask(() => {
      if (!paletteOpen()) return;
      query.set("");
      cursor.set(0);
      input?.focus();
    });
    cleanup(
      keymap.bind(
        {
          escape: closePalette,
          up: () => move(-1),
          down: () => move(1),
          enter: () => choose(),
        },
        { when: "always" },
      ),
    );
  });
  return (
    <Dialog open={paletteOpen()} animation="fade" closeOnBackdropPress={false} closeOnEscape={false} accessibilityLabel={copy.commandPalette} class="absolute inset-0" onCancel={closePalette}>
      <View class="absolute inset-0 bg-foreground/20" onPress={closePalette} />
      <View class="absolute inset-x-0 top-16 items-center px-6" style={{ pointerEvents: "box-none" }}>
        <View class="w-[560px] max-w-full gap-1 rounded-xl border border-border bg-popover p-2 shadow-lg" style={{ pointerEvents: "auto" }} testID="command-palette">
          <View class="h-10 flex-row items-center gap-2 px-2">
            <View class="text-muted-foreground">
              <DotIcon glyph="search" />
            </View>
            <Input
              ref={(node: InputRef) => (input = node)}
              class="flex-1 min-w-0 h-full font-mono text-sm text-card-foreground placeholder:text-muted-foreground caret-ring"
              accessibilityLabel={copy.commandPlaceholder}
              placeholder={copy.commandPlaceholder}
              value={query()}
              returnKeyType="search"
              autoCapitalize="none"
              autoCorrect={false}
              onChange={(e) => {
                query.set(e.value);
                cursor.set(0);
              }}
            />
            <View class="rounded-[4px] border border-border px-1.5 py-0.5">
              <Text class="font-mono text-[10px] text-muted-foreground">{keymap.label("mod+k")}</Text>
            </View>
          </View>
          <View class="h-px bg-border" />
          <Scroll class="w-full" style={{ height: Math.min(360, Math.max(64, visible().length * 36 + new Set(visible().map((item) => item.section)).size * 24 + 8)) }} contentClass="py-0">
            {visible().length === 0 ? (
              <Text class="px-3 py-5 text-center text-xs text-muted-foreground">{copy.commandEmpty}</Text>
            ) : (
              visible().map((item, i) => {
                const previous = visible()[i - 1];
                const at = Math.min(cursor(), visible().length - 1);
                return (
                  <View>
                    {(!previous || previous.section !== item.section) && <Text class="px-3 pt-2 pb-1 font-mono text-[10px] uppercase tracking-wider text-muted-foreground">{item.section}</Text>}
                    <View
                      role="button"
                      accessibilityLabel={item.label}
                      class={`h-9 flex-row items-center gap-3 rounded-md px-3 transition duration-100 ease-out ${i === at ? "bg-muted" : "hover:bg-muted"}`}
                      onMouseEnter={() => cursor.set(i)}
                      onPress={() => choose(item)}
                    >
                      {item.glyph && <DotIcon glyph={item.glyph} class="text-muted-foreground" />}
                      <Text class="flex-1 text-[13px] text-foreground truncate">{item.label}</Text>
                      {item.hint && <Text class="text-xs text-muted-foreground">{item.hint}</Text>}
                    </View>
                  </View>
                );
              })
            )}
          </Scroll>
          <View class="h-px bg-border" />
          <View class="h-7 flex-row items-center justify-end px-2">
            <Text class="font-mono text-[10px] text-muted-foreground">↑↓ {copy.shortcutNavigate} · ↵ {copy.shortcutSelect} · esc {copy.shortcutClose}</Text>
          </View>
        </View>
      </View>
    </Dialog>
  );
}

function shortcutRows(title: string, rows: [string, string][]) {
  return (
    <View class="gap-1">
      <Text class="px-1 pb-1 font-mono text-[10px] uppercase tracking-wider text-muted-foreground">{title}</Text>
      {rows.map(([keys, label]) => (
        <View class="h-8 flex-row items-center gap-3">
          <View class="min-w-[34px] h-6 items-center justify-center rounded-[4px] border border-border bg-card px-2">
            <Text class="font-mono text-[11px] text-foreground">{keys}</Text>
          </View>
          <Text class="flex-1 text-[13px] text-muted-foreground">{label}</Text>
        </View>
      ))}
    </View>
  );
}

function ShortcutsOverlay() {
  effect(() => {
    if (!shortcutsOpen()) return;
    cleanup(keymap.bind("escape", closeShortcuts, { when: "always" }));
  });
  return (
    <Dialog open={shortcutsOpen()} animation="fade" closeOnBackdropPress={false} closeOnEscape={false} accessibilityLabel={copy.shortcutSheet} class="absolute inset-0" onCancel={closeShortcuts}>
      <View class="absolute inset-0 bg-foreground/20" onPress={closeShortcuts} />
      <View class="absolute inset-x-0 top-16 items-center px-6" style={{ pointerEvents: "box-none" }}>
        <View class="w-[560px] max-w-full gap-4 rounded-xl border border-border bg-popover p-5 shadow-lg" style={{ pointerEvents: "auto" }} testID="shortcuts">
          <View class="flex-row items-center gap-3">
            <Text class="flex-1 font-dot text-xl leading-7 font-black tracking-[0.02em] text-foreground">{copy.shortcutSheet}</Text>
            <View role="button" accessibilityLabel={copy.shortcutClose} class="size-7 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground" onPress={closeShortcuts}>
              <DotIcon glyph="close" />
            </View>
          </View>
          <View class="flex-row gap-8">
            <View class="flex-1 gap-3">
              {shortcutRows(copy.shortcutsNavigation, [
                [keymap.label("mod+k"), copy.shortcutPalette],
                [keymap.label("shift+/"), copy.shortcutSheetOpen],
                [keymap.label("escape"), copy.shortcutClose],
              ])}
              {shortcutRows(copy.shortcutsEqualizer, [
                [keymap.label("space"), copy.shortcutBypass],
                [keymap.label("["), copy.shortcutPreviousBand],
                [keymap.label("]"), copy.shortcutNextBand],
                [keymap.label("plus"), copy.shortcutGainUp],
                [keymap.label("minus"), copy.shortcutGainDown],
                [keymap.label("0"), copy.shortcutResetBand],
                [keymap.label("d"), copy.shortcutDisableBand],
              ])}
            </View>
            <View class="flex-1 gap-3">
              {shortcutRows(copy.shortcutsPresets, [
                [keymap.label("mod+z"), copy.shortcutUndo],
                [keymap.label("mod+shift+z"), copy.shortcutRedo],
              ])}
              {shortcutRows(copy.shortcutsAb, [
                [keymap.label("a"), copy.shortcutSlotA],
                [keymap.label("b"), copy.shortcutSlotB],
              ])}
            </View>
          </View>
        </View>
      </View>
    </Dialog>
  );
}

/** The command palette and the keyboard shortcut sheet, over the window. */
export function Palette() {
  return (
    <>
      <PaletteOverlay />
      <ShortcutsOverlay />
    </>
  );
}
