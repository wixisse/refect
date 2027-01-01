import { cleanup, computed, effect, LayoutAnimation, List, Picker, reduceMotion, signal, Text, untracked, View } from "nsh";
import type { MouseEvent, ViewRef } from "nsh";
import { FileDialog } from "nsh/desktop";
import { Button, Dialog, TextField } from "ely/ui";
import { copy } from "./copy";
import { signed } from "./format";
import { Dropdown, OptionsMenu } from "./menu";
import type { DropdownItem } from "./menu";
import { Search } from "./search";
import { DotButton, DotIcon, DotIconButton, GhostIconButton } from "./icons";
import { css, tint } from "./look";
import { openPalette } from "./palette";
import { BreathingBar } from "./pixel";
import { clear, command, message, opened, preview, reject, setPresetList } from "./session";
import type { Listed, PresetList, Status } from "./session";
import { deleting } from "./window";

const LARGEST = 4 * 1024 * 1024;
const REVEALED = "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100";

/** What the user set up for the new preset; it outlives a visit to the library, not the preset. */
const naming = signal("");

export function endNaming() {
  naming.set("");
}

const start = (from: "flat" | "copy") => command(`new-${opened()}`, { cmd: "new", from });
const act = (cmd: "select" | "revert" | "delete" | "remove-community", { name, file, catalog_id }: Listed) => command(`${cmd}-${file ?? name}`, { cmd, name, file, catalog_id });
/** Acts on the open preset, or not at all once another is open. */
const actOnOpen = (cmd: "save" | "revert", name?: string) => command(`${cmd}-${opened()}`, { cmd, name, opened: opened() });

const GROUPS = ["saved", "autoeq", "listening", "community"] as const;

type GroupKey = (typeof GROUPS)[number];
type Row = { key: GroupKey; title: string; count: number; folded: boolean } | { key: string; preset: Listed };
/** Groups the user folded out of the list, by key. */
const foldedGroups = signal<GroupKey[]>([]);
/** The group heading the pointer or keyboard focus is on. */
const activeGroup = signal<GroupKey | null>(null);


/** One theme hue per group, so each list reads apart at a glance. */
const GROUP_TINT: Record<GroupKey, keyof Status["appearance"]["colors"]> = {
  saved: "tint2",
  autoeq: "accent",
  listening: "ok",
  community: "warn",
};

function rowsOf({ library: installed, preset_list }: Status, query: string, folded: GroupKey[]): Row[] {
  const wanted = query.trim().toLowerCase();
  const library = preset_list.shown.flatMap((index) => installed.find((preset) => preset.index === index) ?? []);
  return GROUPS.flatMap((group) => {
    const found = library.filter((preset) => preset.group_key === group && [preset.name, copy[group]].some((text) => text.toLowerCase().includes(wanted)));
    if (!found.length) return [];
    const closed = wanted === "" && folded.includes(group);
    return [{ key: group, title: copy[group], count: found.length, folded: closed }, ...(closed ? [] : found.map((preset): Row => ({ key: preset.file ?? preset.name, preset })))];
  });
}

const FILTERS: { key: PresetList["filter"]; label: string }[] = [
  { key: "all", label: copy.showAll },
  { key: "in-use", label: copy.showInUse },
  { key: "mine", label: copy.showMine },
  { key: "community", label: copy.showCommunity },
  { key: "autoeq", label: copy.showAutoeq },
  { key: "listening", label: copy.showListening },
];
const SORTS: { key: PresetList["sort"]; label: string }[] = [
  { key: "library", label: copy.sortLibrary },
  { key: "name", label: copy.sortName },
  { key: "preamp", label: copy.sortPreamp },
];
const ROWS = [
  { key: "compact", label: copy.rowsCompact },
  { key: "detailed", label: copy.rowsDetailed },
];

function ListOptions(props: { list: Status["preset_list"]; drawn: boolean; accent: string; onHide: () => void }) {
  const open = signal(false);
  return (
    <View class={open() ? "" : REVEALED}>
      <OptionsMenu
        onOpenChange={(now) => open.set(now)}
        actions={[{ label: props.drawn ? copy.closeSidebar : copy.hideSidebar, glyph: props.drawn ? "close" : "arrowLeft", onSelect: props.onHide }]}
        options={[
          { key: "show", label: copy.listShow, value: props.list.filter, choices: FILTERS, counts: props.list.counts, onChoose: (filter) => setPresetList({ filter: filter as PresetList["filter"] }) },
          { key: "sort", label: copy.listSort, value: props.list.sort, choices: SORTS, onChoose: (sort) => setPresetList({ sort: sort as PresetList["sort"] }) },
          { key: "rows", label: copy.listRows, value: props.list.compact ? "compact" : "detailed", choices: ROWS, onChoose: (rows) => setPresetList({ compact: rows === "compact" }) },
        ]}
        trigger={<GhostIconButton glyph="more" label={copy.listOptions} accent={props.accent} lit={open()} />}
      />
    </View>
  );
}

function PresetRow(props: { preset: Listed; compact: boolean; onOpen: () => void; onDelete: () => void }) {
  const saved = () => props.preset.group_key === "saved";
  const box = () => (props.compact ? "min-h-12 py-1.5" : "min-h-16 py-2");
  const line = () => (props.compact ? "min-h-9" : "min-h-12");
  const decibels = () => `${signed(props.preset.preamp)} dB`;
  const preamp = () => copy.rowPreamp(decibels());
  return (
    <View class={`group ${box()} relative flex-row items-center gap-2`}>
      <View class="w-1 shrink-0 items-center">{props.preset.active && <BreathingBar class="h-4 w-1 rounded-full bg-accent" />}</View>
      <View
        class={`flex-1 ${line()} flex-row items-center gap-3 group-hover:pr-[56px] group-focus-within:pr-[56px]`}
        role="button"
        accessibilityDescription={preamp()}
        accessibilityLabel={props.preset.modified ? copy.edited(props.preset.name) : props.preset.name}
        onPress={() => {
          act("select", props.preset);
          preview(null);
          props.onOpen();
        }}
      >
        <View class="shrink min-w-0 gap-1">
          <Text class={props.preset.active ? "text-base font-semibold text-foreground whitespace-nowrap text-ellipsis" : "text-base text-muted-foreground group-hover:text-foreground whitespace-nowrap text-ellipsis"}>{props.preset.name}</Text>
          {!props.compact && <Text class="text-xs text-muted-foreground whitespace-nowrap tabular-nums">{preamp()}</Text>}
        </View>
        {props.preset.chain && (
          <View class="shrink-0 rounded border border-border px-1.5 py-0.5">
            <Text class="font-mono text-[9px] font-medium uppercase tracking-wider text-muted-foreground">{copy.chainBadge}</Text>
          </View>
        )}
        {props.preset.modified && <DotIcon glyph="edit" small class="text-accent" />}
        {props.compact && <Text class="ml-auto shrink-0 text-xs text-muted-foreground tabular-nums group-hover:hidden group-focus-within:hidden">{decibels()}</Text>}
      </View>
      <View class={`absolute right-0 top-0 bottom-0 w-[52px] flex-row items-center justify-end gap-1 ${REVEALED}`}>
        {props.preset.modified && <DotIconButton small glyph="undo" label={copy.revertNamed(props.preset.name)} onPress={() => act("revert", props.preset)} />}
        <DotIconButton
          small
          glyph={saved() ? "trash" : "minus"}
          label={(saved() ? copy.deleteNamed : copy.removeNamed)(props.preset.name)}
          onPress={() => {
            if (saved()) props.onDelete();
            else if (props.preset.group_key === "community") act("remove-community", props.preset);
            else command(`uninstall-${props.preset.name}`, { cmd: "uninstall", name: props.preset.name });
          }}
        />
      </View>
    </View>
  );
}

/** Asks before a saved preset's file goes. */
export function DeleteDialog() {
  const close = () => deleting.set(null);
  const remove = () => {
    act("delete", untracked(deleting)!);
    close();
  };
  return (
    <Dialog open={deleting() !== null} title={copy.deleteTitle(deleting()?.name ?? "")} variant="destructive" backdrop="dim" onClose={close}>
      <View class="py-3 gap-9">
        <Text class="text-base text-muted-foreground">{copy.deleteBody}</Text>
        <View class="flex-row justify-end gap-3">
          <Button label={copy.cancel} variant="outline" onPress={close} />
          <Button label={copy.delete} variant="accent" onPress={remove} />
        </View>
      </View>
    </Dialog>
  );
}

/** The user's presets, and the way to more of them. */
export function Sidebar(props: { status: Status; drawn: boolean; onBrowse: () => void; onSettings: () => void; onOpen: () => void; onHide: () => void; onEscape: () => void }) {
  const query = signal("");
  /** Rows stay as they are, under the pointer too, until one of them changes. */
  const rows = computed(() => JSON.stringify(rowsOf(props.status, query(), foldedGroups())));
  const toggleGroup = (group: GroupKey) => {
    const folded = untracked(foldedGroups);
    if (!reduceMotion()) LayoutAnimation.configureNext(LayoutAnimation.Presets.easeInEaseOut);
    foldedGroups.set(folded.includes(group) ? folded.filter((key) => key !== group) : [...folded, group]);
  };
  /** The row under the pointer, by its key: the row may be drawn anew there. */
  const pointed = signal<string | null>(null);
  const leave = (key: string) => {
    if (untracked(pointed) === key) pointed.set(null);
  };
  /** The rows drawn, and where the pointer is among them. */
  const cells = new Map<ViewRef, () => string>();
  let pointer: MouseEvent["pagePosition"] | null = null;
  /** Takes the row that scrolled under the pointer: a pointer that rests hears nothing of it. */
  const scrolled = async () => {
    const at = pointer;
    if (!at) return;
    const boxes = await Promise.all([...cells].map(async ([view, key]) => ({ key, box: await view.measure() })));
    if (at !== pointer) return;
    const under = boxes.find(({ box }) => box && at.y >= box.pagePosition.y && at.y < box.pagePosition.y + box.bounds.size.height);
    pointed.set(under ? untracked(under.key) : null);
  };
  /** The pointer left the list, whichever row it was last seen on. */
  const left = () => {
    pointer = null;
    pointed.set(null);
  };
  const audition = computed(() => {
    const row = (JSON.parse(rows()) as Row[]).find((row) => row.key === pointed());
    return row && "preset" in row && !row.preset.active ? JSON.stringify(row.preset) : null;
  });
  effect(() => {
    const preset = audition();
    queueMicrotask(() => void preview(preset === null ? null : JSON.parse(preset)));
  });
  cleanup(() => void preview(null));
  const create = () => {
    props.onOpen();
    if (!untracked(() => props.status.creating)) start("flat");
  };
  return (
    <View class="w-72 h-full py-6 pl-6 pr-0 gap-5" style={{ backgroundColor: css(props.status.appearance.colors.panel) }}>
      <View class="group min-h-8 flex-row items-center gap-1 pr-6">
        <Text class="flex-1 font-dot text-xl leading-6 font-black tracking-[0.02em] text-foreground truncate">{copy.presets}</Text>
        <ListOptions list={props.status.preset_list} drawn={props.drawn} accent={props.status.appearance.colors.accent} onHide={props.onHide} />
      </View>
      <View class="pr-6">
        <Search label={copy.searchPresets} value={query()} onChange={(wanted) => query.set(wanted)} onEscape={props.onEscape} onCommand={openPalette} />
      </View>
      <View class="flex-1" onMouseMove={(e) => (pointer = e.pagePosition)} onMouseLeave={left}>
        <List
          class="flex-1"
          contentClass="pr-6"
          onScroll={() => void scrolled()}
          fadingEdgeLength={24}
          each={JSON.parse(rows()) as Row[]}
          keyExtractor={(row) => row.key}
          empty={<Text class="text-sm text-muted-foreground">{query() === "" ? copy.presetsEmpty : copy.noMatches}</Text>}
        >
          {(row) => {
            const key = computed(() => row().key);
            const shown = computed(() => JSON.stringify(row()));
            // The list draws other rows in the same place as it scrolls.
            effect(() => {
              const was = key();
              cleanup(() => queueMicrotask(() => leave(was)));
            });
            const point = () => pointed.set(untracked(key));
            const drawn = (view: ViewRef) => {
              cells.set(view, key);
              cleanup(() => cells.delete(view));
            };
            return (
              <View ref={drawn} onMouseEnter={point} onMouseMove={point} onMouseLeave={() => leave(untracked(key))}>
                {[JSON.parse(shown()) as Row].map((now) =>
                  "title" in now ? (
                    <View
                      role="button"
                      accessibilityLabel={now.title}
                      class="group flex-row items-center gap-2 pt-3 pb-1"
                      onMouseEnter={() => activeGroup.set(now.key)}
                      onMouseLeave={() => {
                        if (untracked(activeGroup) === now.key) activeGroup.set(null);
                      }}
                      onFocusIn={() => activeGroup.set(now.key)}
                      onFocusOut={() => {
                        if (untracked(activeGroup) === now.key) activeGroup.set(null);
                      }}
                      onPress={() => toggleGroup(now.key)}
                    >
                      <View
                        class="flex-row items-center gap-1 rounded-md border px-1.5 py-0.5"
                        style={{
                          backgroundColor: activeGroup() === now.key ? tint(props.status.appearance.colors[GROUP_TINT[now.key]], "26") : "transparent",
                          borderColor: activeGroup() === now.key ? tint(props.status.appearance.colors[GROUP_TINT[now.key]], "99") : "transparent",
                        }}
                      >
                        <View class={`transition duration-150 ease-out ${now.folded ? "-rotate-90" : ""}`}>
                          <DotIcon glyph="chevronDown" small class="text-muted-foreground group-hover:text-foreground" />
                        </View>
                        <Text class="text-xs font-medium" style={{ color: css(props.status.appearance.colors[GROUP_TINT[now.key]]) }}>{now.title}</Text>
                      </View>
                      <Text class="ml-auto text-xs text-muted-foreground tabular-nums group-hover:text-foreground">{now.count}</Text>
                    </View>
                  ) : (
                    <PresetRow preset={now.preset} compact={props.status.preset_list.compact} onOpen={props.onOpen} onDelete={() => deleting.set(now.preset)} />
                  ),
                )}
              </View>
            );
          }}
        </List>
      </View>
      <View class="gap-2 pr-6">
        <DotButton label={copy.newPreset} glyph="plus" variant="primary" onPress={create} class="w-full" />
        <View class="flex-row gap-2">
          <DotButton label={copy.library} glyph="library" variant="quiet" size="small" onPress={props.onBrowse} class="flex-1" />
          <DotButton label={copy.settings} glyph="settings" variant="quiet" size="small" onPress={props.onSettings} class="flex-1" />
        </View>
      </View>
    </View>
  );
}

const filters = (extensions: string[]) => [{ name: copy.fileType, extensions }];
const unopened = (key: string, error: unknown) => reject(key, copy.pickerFailed(message(error)));

async function exportFile(name: string) {
  const target = opened();
  const key = `export-${target}`;
  clear(key);
  try {
    const path = await FileDialog.saveFile({ fileName: `${name}.json`, filters: filters(["json"]) });
    if (path !== null) await command(key, { cmd: "export", path, opened: target });
  } catch (error) {
    unopened(key, error);
  }
}

async function pickText(key: string) {
  clear(key);
  const [picked] = await Picker.pickFiles({ maxSize: LARGEST, filters: filters(["json", "txt"]) });
  if (!picked) return null;
  if (!picked.file) {
    reject(key, copy.fileTooLarge(picked.name));
    return null;
  }
  const bytes = await picked.file.arrayBuffer();
  try {
    return { file: picked.name, text: new TextDecoder("utf-8", { fatal: true }).decode(bytes) };
  } catch {
    reject(key, copy.notText(picked.name));
    return null;
  }
}

/** What can be done with the open preset: its edits first, the rest under the pointer. */
export function PresetActions(props: { status: Status; narrow: boolean }) {
  const saved = () => props.status.library.some((preset) => preset.active && preset.group_key === "saved");
  const menuOpen = signal(false);
  const saveCopy = () => command(`copy-${opened()}`, { cmd: "new", from: "copy", opened: opened() });
  const exportOpen = () => exportFile(untracked(() => props.status.preset.name));
  return (
    <View>
      {props.narrow ? (
        <View class="h-12 flex-row items-center gap-3">
          {props.status.preset.modified && saved() && <Button label={copy.saveChanges} variant="accent" size="small" onPress={() => actOnOpen("save")} />}
          <Dropdown
            align="end"
            onOpenChange={(open) => menuOpen.set(open)}
            trigger={<GhostIconButton glyph="more" label={copy.presetOptions} accent={props.status.appearance.colors.accent} lit={menuOpen()} />}
            items={(): DropdownItem[] => [
              ...(props.status.preset.modified ? [{ label: copy.revert, glyph: "undo" as const, onSelect: () => actOnOpen("revert") }] : []),
              { label: copy.saveCopy, glyph: "copy", onSelect: saveCopy },
              { label: copy.exportFile, glyph: "download", onSelect: exportOpen },
            ]}
          />
        </View>
      ) : (
        <View class="h-8 flex-row items-center gap-6">
          {props.status.preset.modified && saved() && <Button label={copy.saveChanges} variant="accent" size="small" onPress={() => actOnOpen("save")} />}
          {props.status.preset.modified && <Button label={copy.revert} variant="link" size="small" onPress={() => actOnOpen("revert")} />}
          <View class={`flex-row gap-6 ${REVEALED}`}>
            <Button label={copy.saveCopy} variant="link" size="small" onPress={saveCopy} />
            <Button label={copy.exportFile} variant="link" size="small" onPress={exportOpen} />
          </View>
        </View>
      )}
    </View>
  );
}

/** Names a new preset, chooses what it starts from, and saves it. */
export function Naming() {
  const save = () => actOnOpen("save", untracked(naming));
  const importFile = async () => {
    const key = `import-${opened()}`;
    const picked = await pickText(key).catch((error) => unopened(key, error));
    const imported = picked && (await command(key, { cmd: "import", ...picked }));
    if (imported) naming.set(imported.preset.name);
  };
  return (
    <View class="flex-1 gap-2">
      <View>
        <TextField label={copy.presetName} value={naming()} onChange={(e) => naming.set(e.value)} onSubmit={save} />
      </View>
      <View class="min-h-8 flex-row flex-wrap items-center gap-3">
        <Button label={copy.save} variant="accent" size="small" onPress={save} />
        <Button label={copy.cancel} variant="link" size="small" onPress={() => command(`new-${opened()}`, { cmd: "cancel-new", opened: opened() })} />
        <Button label={copy.startFlat} variant="link" size="small" onPress={() => start("flat")} />
        <Button label={copy.startCopy} variant="link" size="small" onPress={() => start("copy")} />
        <Button label={copy.importFile} variant="link" size="small" onPress={importFile} />
      </View>
    </View>
  );
}
