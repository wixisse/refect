import { cleanup, effect, keymap, Overlay, platform, Scroll, signal, Text, untracked, View, windowSize } from "nsh";
import type { JSX, MouseEvent, ViewProps, ViewRef } from "nsh";
import { Menu, MenuItem, Submenu } from "nsh/base";
import type { OpenChangeReason } from "nsh/base";
import { DotIcon } from "./icons";
import type { DotGlyph } from "./icons";

/** How long the pointer may rest on its way to a submenu before the item under it opens instead. */
const REST = 300;
/** How long a submenu stays after the pointer left the menus, as NSH has it over a plain item. */
const CLOSE_DELAY = 300;
/** The least movement, in points, that tells a direction. */
const STRIDE = 6;

/** An item with the space around it, so that the pointer is on some item wherever it is in a menu. */
const ITEM = "group p-1";
const ROW = "h-8 flex-row items-center gap-2 px-2.5 rounded-md transition duration-100 ease-out group-hover:bg-muted group-focus:bg-muted";
interface Point {
  x: number;
  y: number;
}

/** A submenu's box in the window. */
interface Box extends Point {
  width: number;
  height: number;
}

/** Whether `at` lies in the triangle from `from` to the ends of the box's nearer edge. */
export function headsFor(from: Point, at: Point, box: Box) {
  const edge = from.x < box.x + box.width / 2 ? box.x : box.x + box.width;
  const along = (at.x - from.x) / (edge - from.x);
  if (!(along > 0 && along <= 1)) return false;
  const reach = (end: number) => from.y + (end - from.y) * along;
  return at.y >= reach(box.y) && at.y <= reach(box.y + box.height);
}

/** Which submenu is open: the pointer may cross other items on its way into it. */
export function safeTriangle() {
  const open = signal<string | null>(null);
  /** Where each submenu shown since the menu opened is. */
  const boxes = new Map<string, Box>();
  let last: Point | null = null;
  /** Where the pointer was a stride ago at least, or as the submenu opened, and the stride's end. */
  let apex: Point | null = null;
  let anchor: Point | null = null;
  let crossing = false;
  let movedAt = 0;
  let held: { key: string; change: () => void } | null = null;
  let resting: number | undefined;
  let leaving: number | undefined;

  const drop = () => {
    clearTimeout(resting);
    held = null;
  };
  const carryOut = () => {
    const due = held;
    drop();
    due?.change();
  };
  const hold = (next: { key: string; change: () => void }) => {
    drop();
    held = next;
    resting = setTimeout(carryOut, Math.max(0, movedAt + REST - Date.now()));
  };
  const show = (key: string | null) => {
    crossing = false;
    apex = anchor = last;
    open.set(key);
  };
  const stay = () => clearTimeout(leaving);
  cleanup(() => {
    drop();
    stay();
  });
  return {
    open,
    drop,
    /** The pointer came into the menu or a submenu. */
    enter: stay,
    /** The pointer left them; the submenu closes unless it comes back or the keyboard goes on. */
    leave() {
      stay();
      const left = untracked(open);
      leaving = setTimeout(() => untracked(open) === left && show(null), CLOSE_DELAY);
    },
    /** An item has the keyboard focus: what the pointer began elsewhere is off. `key` is the submenu it opens. */
    focus(key?: string) {
      stay();
      if (held && held.key !== key) drop();
    },
    reset() {
      drop();
      stay();
      boxes.clear();
      last = null;
      show(null);
    },
    move({ pagePosition: at }: MouseEvent) {
      movedAt = Date.now();
      last = at;
      if (!anchor) apex = anchor = at;
      else if (Math.hypot(at.x - anchor.x, at.y - anchor.y) >= STRIDE) [apex, anchor] = [anchor, at];
      const box = boxes.get(untracked(open) ?? "");
      crossing = apex !== null && box !== undefined && headsFor(apex, at, box);
      if (!held) return;
      if (crossing) hold(held);
      else carryOut();
    },
    async place(key: string, view: ViewRef) {
      const placed = await view.measure();
      if (placed) boxes.set(key, { ...placed.pagePosition, ...placed.bounds.size });
    },
    box(key: string, at: Box) {
      boxes.set(key, at);
    },
    ask(key: string, next: boolean, reason: OpenChangeReason) {
      const change = () => {
        if (next) show(key);
        else if (untracked(open) === key) show(null);
      };
      if (reason === "hover" && crossing) return hold({ key, change });
      drop();
      stay();
      change();
    },
  };
}

const integrated = platform.os === "windows" || platform.os === "macos";

export interface DropdownItem {
  key?: string;
  label: string;
  glyph?: DotGlyph;
  checked?: boolean;
  count?: number;
  detail?: string;
  closeOnSelect?: boolean;
  role?: "menuitemradio";
  onSelect: () => void;
}

function itemKey(item: DropdownItem) {
  return item.key ?? item.label;
}

/** An in-window menu: it fills the app window (not a native popup window) and lays its panel out at the trigger. */
function IntegratedDropdown(props: {
  trigger: JSX.Element;
  align?: "start" | "end";
  onOpenChange?: (open: boolean) => void;
  items: () => DropdownItem[];
  empty?: string;
  scroll?: boolean;
} & Pick<ViewProps, "onMouseMove" | "onMouseEnter" | "onMouseLeave">) {
  const open = signal(false);
  const activeKey = signal<string | null>(null);
  let anchor: ViewRef | undefined;
  let panel: ViewRef | undefined;
  const anchorBox = signal<{ x: number; y: number; w: number; h: number } | null>(null);
  const panelSize = signal({ w: 0, h: 0 });

  const close = () => {
    if (!untracked(open)) return;
    open.set(false);
    activeKey.set(null);
    props.onOpenChange?.(false);
  };
  const measure = async () => {
    const placed = await anchor?.measure();
    if (placed) anchorBox.set({ x: placed.pagePosition.x, y: placed.pagePosition.y, w: placed.bounds.size.width, h: placed.bounds.size.height });
  };
  const show = () => {
    if (untracked(open)) return;
    activeKey.set(null);
    open.set(true);
    props.onOpenChange?.(true);
    queueMicrotask(() => void measure());
  };
  const toggle = () => (untracked(open) ? close() : show());
  const step = (direction: 1 | -1) => {
    const list = props.items();
    if (list.length === 0) return;
    const now = list.findIndex((item) => itemKey(item) === untracked(activeKey));
    const next = now < 0 ? (direction > 0 ? 0 : list.length - 1) : Math.min(list.length - 1, Math.max(0, now + direction));
    activeKey.set(itemKey(list[next]));
  };
  const choose = () => {
    const item = props.items().find((candidate) => itemKey(candidate) === untracked(activeKey));
    if (!item) return;
    item.onSelect();
    if (item.closeOnSelect !== false) close();
  };
  effect(() => {
    windowSize();
    if (untracked(open)) queueMicrotask(() => void measure());
  });
  effect(() => {
    if (!open()) return;
    const remove = [
      keymap.bind("escape", close, { when: "always" }),
      keymap.bind("up", () => step(-1), { when: "always" }),
      keymap.bind("down", () => step(1), { when: "always" }),
      keymap.bind("enter", choose, { when: "always" }),
    ];
    cleanup(() => remove.forEach((unbind) => unbind()));
  });
  const position = () => {
    const at = anchorBox();
    const area = windowSize();
    const width = panelSize().w || 196;
    const height = panelSize().h || 0;
    if (!at) return { x: 8, y: 8 };
    let x = props.align === "end" ? at.x + at.w - width : at.x;
    x = Math.max(8, Math.min(x, Math.max(8, area.width - width - 8)));
    let y = at.y + at.h + 6;
    if (height > 0 && y + height > area.height - 8) y = Math.max(8, at.y - height - 6);
    return { x, y };
  };
  const rows = () => [props.items()].map((list) => list.map((item) => {
    const key = itemKey(item);
    const active = () => activeKey() === key;
    const complete = () => {
      item.onSelect();
      if (item.closeOnSelect !== false) close();
    };
    const labelClass = item.checked === true ? "text-[13px] font-medium text-foreground truncate" : "text-[13px] text-muted-foreground truncate";
    return (
      <View
        role={item.role ?? "menuitem"}
        accessibilityLabel={item.label}
        accessibilityDescription={item.count?.toString()}
        class={`${ITEM} ${active() ? "bg-muted" : ""}`}
        onMouseEnter={() => activeKey.set(key)}
        onFocusIn={() => activeKey.set(key)}
        onPress={complete}
      >
        <View class={`${item.detail ? "h-10" : "h-8"} flex-row items-center gap-2 px-2.5 rounded-md ${active() ? "bg-muted" : ""}`}>
          {item.checked !== undefined ? (
            <View class={item.checked ? "" : "opacity-0"}>
              <DotIcon glyph="check" class="text-accent" />
            </View>
          ) : item.glyph !== undefined ? (
            <DotIcon glyph={item.glyph} class="text-muted-foreground" />
          ) : null}
          {item.detail !== undefined ? (
            <View class="min-w-0 flex-1 gap-0">
              <Text class={`${labelClass} flex-none`}>{item.label}</Text>
              <Text class="text-[11px] text-muted-foreground truncate">{item.detail}</Text>
            </View>
          ) : (
            <Text class={`${labelClass} flex-1`}>{item.label}</Text>
          )}
          {item.count !== undefined && <Text class="text-[13px] text-muted-foreground tabular-nums">{item.count}</Text>}
        </View>
      </View>
    );
  }));
  return (
    <View ref={(view) => (anchor = view)} onPress={toggle} class="flex">
      {props.trigger}
      {open() ? (
        <Overlay style={{ left: 0, top: 0, right: 0, bottom: 0 }} onCancel={close}>
          <View class="absolute inset-0" onPress={close} />
          <View
            ref={(view) => (panel = view)}
            class="absolute min-w-[196px] rounded-lg border border-border bg-popover shadow-lg"
            style={{ left: position().x, top: position().y }}
            onLayout={(e) => panelSize.set({ w: e.bounds.size.width, h: e.bounds.size.height })}
            onMouseMove={props.onMouseMove}
            onMouseEnter={props.onMouseEnter}
            onMouseLeave={props.onMouseLeave}
          >
            {props.empty !== undefined && <Text class="px-3 py-2 text-[13px] text-muted-foreground">{props.empty}</Text>}
            {props.scroll ? (
              <Scroll class="max-h-[360px] w-64" contentClass="gap-0">{rows()}</Scroll>
            ) : rows()}
          </View>
        </Overlay>
      ) : null}
    </View>
  );
}

/** The OptionsMenu for Windows and macOS: flat in-window panels, no separate popup windows. */
function IntegratedOptionsMenu(props: { trigger: JSX.Element; options: Options[]; actions?: MenuAction[]; onOpenChange: (open: boolean) => void }) {
  const aim = safeTriangle();
  const open = signal(false);
  const closing = signal(false);
  const row = signal<number | null>(null);
  const choice = signal<number | null>(null);
  const anchorBox = signal<{ x: number; y: number; w: number; h: number } | null>(null);
  const panelSize = signal({ w: 0, h: 0 });
  const subSize = signal({ w: 0, h: 0 });
  const subPos = signal<{ x: number; y: number } | null>(null);
  let anchor: ViewRef | undefined;
  let panel: ViewRef | undefined;
  let pendingHover: number | null = null;
  const rowRefs = new Map<string, ViewRef>();
  const keys = untracked(() => props.options.map((option) => option.key));
  const total = () => props.options.length + (props.actions?.length ?? 0);

  let closeTimer: number | undefined;
  const finish = () => {
    closeTimer = undefined;
    open.set(false);
    closing.set(false);
    row.set(null);
    choice.set(null);
    subPos.set(null);
  };
  cleanup(() => {
    if (closeTimer !== undefined) clearTimeout(closeTimer);
  });
  const close = () => {
    if (!untracked(open) || untracked(closing)) return;
    aim.reset();
    closing.set(true);
    props.onOpenChange(false);
    closeTimer = setTimeout(finish, 150);
  };
  const changed = (next: boolean) => {
    if (next) {
      if (closeTimer !== undefined) {
        clearTimeout(closeTimer);
        closeTimer = undefined;
      }
      if (untracked(open) && !untracked(closing)) return;
      closing.set(false);
    } else {
      close();
      return;
    }
    aim.reset();
    row.set(null);
    choice.set(null);
    open.set(true);
    props.onOpenChange(true);
    queueMicrotask(async () => {
      const placed = await anchor?.measure();
      if (placed) anchorBox.set({ x: placed.pagePosition.x, y: placed.pagePosition.y, w: placed.bounds.size.width, h: placed.bounds.size.height });
    });
  };
  const toggle = () => changed(!untracked(open));
  effect(() => {
    windowSize();
    if (untracked(open)) queueMicrotask(async () => {
      const placed = await anchor?.measure();
      if (placed) anchorBox.set({ x: placed.pagePosition.x, y: placed.pagePosition.y, w: placed.bounds.size.width, h: placed.bounds.size.height });
    });
  });
  const position = () => {
    const at = anchorBox();
    const area = windowSize();
    const width = panelSize().w || 196;
    const height = panelSize().h || 0;
    if (!at) return { x: 8, y: 8 };
    const x = Math.max(8, Math.min(at.x, Math.max(8, area.width - width - 8)));
    let y = at.y + at.h + 6;
    if (height > 0 && y + height > area.height - 8) y = Math.max(8, at.y - height - 6);
    return { x, y };
  };
  effect(() => {
    const key = aim.open();
    if (key === null) {
      subPos.set(null);
      return;
    }
    const at = rowRefs.get(key);
    queueMicrotask(async () => {
      const placed = await at?.measure();
      const area = windowSize();
      const main = position();
      const width = subSize().w || 196;
      let x = main.x + (panelSize().w || 196) + 4;
      if (x + width > area.width - 8) x = main.x - width - 4;
      x = Math.max(8, x);
      const top = placed ? placed.pagePosition.y - 6 : main.y;
      const height = subSize().h || 0;
      const y = Math.max(8, Math.min(top, area.height - height - 8));
      subPos.set({ x, y });
      aim.box(key, { x, y, width, height });
      if (subSize().h === 0) aim.box(key, { x, y, width, height: 0 });
    });
  });
  const focusRow = (i: number | null) => {
    if (untracked(closing)) return;
    row.set(i);
    choice.set(null);
    const current = aim.open();
    if (i === null || i >= props.options.length) {
      if (current !== null) aim.ask(current, false, "focus");
      aim.focus();
      return;
    }
    const key = props.options[i].key;
    aim.focus(key);
    if (current !== null && current !== key) aim.ask(current, false, "focus");
  };
  const enterRow = (i: number) => {
    if (untracked(closing)) return;
    row.set(i);
    if (i >= props.options.length) {
      choice.set(null);
      pendingHover = null;
      return;
    }
    const key = props.options[i].key;
    aim.focus(key);
    pendingHover = i;
  };
  const openByKeyboard = () => {
    if (untracked(closing)) return;
    const i = untracked(row);
    if (i === null || i >= props.options.length) return;
    const key = props.options[i].key;
    aim.focus(key);
    aim.ask(key, true, "focus");
    choice.set(0);
  };
  const choose = () => {
    if (untracked(closing)) return;
    const i = untracked(row);
    if (i === null) return;
    if (i >= props.options.length) {
      props.actions?.[i - props.options.length]?.onSelect();
      changed(false);
      return;
    }
    const key = props.options[i].key;
    if (untracked(choice) === null || untracked(aim.open) !== key) return;
    const at = untracked(choice)!;
    props.options[i].onChoose(props.options[i].choices[at].key);
    changed(false);
  };
  effect(() => {
    if (!open()) return;
    const move = (direction: 1 | -1) => {
      const i = untracked(row);
      const openKey = untracked(aim.open);
      const atChoice = untracked(choice);
      if (openKey !== null && i !== null && i < props.options.length && atChoice !== null) {
        const choices = props.options[i].choices;
        const next = Math.min(choices.length - 1, Math.max(0, atChoice + direction));
        if (next !== atChoice) choice.set(next);
        return;
      }
      const count = total();
      if (count === 0) return;
      const now = i === null ? (direction > 0 ? 0 : count - 1) : (i + direction + count) % count;
      focusRow(now);
    };
    const remove = [
      keymap.bind("escape", close, { when: "always" }),
      keymap.bind("up", () => move(-1), { when: "always" }),
      keymap.bind("down", () => move(1), { when: "always" }),
      keymap.bind("right", openByKeyboard, { when: "always" }),
      keymap.bind("enter", choose, { when: "always" }),
    ];
    cleanup(() => remove.forEach((unbind) => unbind()));
  });
  const subKey = () => aim.open();
  const subOption = () => props.options.find((option) => option.key === subKey());
  const pickChoice = (option: Options, choiceKey: string) => {
    if (untracked(closing)) return;
    option.onChoose(choiceKey);
    changed(false);
  };
  return (
    <View ref={(view) => (anchor = view)} onPress={toggle} class="flex">
      {props.trigger}
      {open() ? (
        <Overlay style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: closing() ? "none" : "auto" }} onCancel={close}>
          <View class="absolute inset-0" onPress={close} />
          <View
            ref={(view) => (panel = view)}
            class="absolute min-w-[196px] rounded-lg border border-border bg-popover shadow-lg"
            style={{ left: position().x, top: position().y }}
            onLayout={(e) => panelSize.set({ w: e.bounds.size.width, h: e.bounds.size.height })}
            onMouseMove={(e) => {
              aim.move(e);
              if (pendingHover !== null) {
                const i = pendingHover;
                pendingHover = null;
                if (i < props.options.length) {
                  const key = props.options[i].key;
                  if (untracked(aim.open) !== key) aim.ask(key, true, "hover");
                }
              }
            }}
            onMouseEnter={aim.enter}
            onMouseLeave={aim.leave}
          >
            {keys.map((key, i) => {
              const option = () => props.options[i];
              const lit = () => row() === i || subKey() === key;
              return (
                <View
                  ref={(view) => {
                    rowRefs.set(key, view);
                  }}
                  role="menuitem"
                  accessibilityLabel={option().label}
                  class={`${ITEM} ${lit() ? "bg-muted" : ""}`}
                  onMouseEnter={() => enterRow(i)}
                  onMouseLeave={() => {
                    pendingHover = null;
                    aim.drop();
                  }}
                  onFocusIn={() => {
                    focusRow(i);
                    aim.focus(key);
                  }}
                  onPress={() => {
                    if (untracked(closing)) return;
                    if (untracked(aim.open) === key) {
                      choice.set(0);
                    } else {
                      row.set(i);
                      aim.focus(key);
                      aim.ask(key, true, "focus");
                      choice.set(0);
                    }
                  }}
                >
                  <View class={`${ROW} ${lit() ? "bg-muted" : ""}`}>
                    <Text class="flex-1 text-[13px] text-foreground">{option().label}</Text>
                    <Text class="text-[13px] text-muted-foreground">{option().choices.find((c) => c.key === option().value)?.label}</Text>
                    <View testID={`${key}-arrow`} class="text-muted-foreground">
                      <DotIcon glyph="chevronRight" />
                    </View>
                  </View>
                </View>
              );
            })}
            {(props.actions ?? []).map((action, k) => {
              const i = keys.length + k;
              const lit = () => row() === i;
              return (
                <View
                  role="menuitem"
                  accessibilityLabel={action.label}
                  class={`${ITEM} ${k === 0 ? "mt-1" : ""} ${lit() ? "bg-muted" : ""}`}
                  onMouseEnter={() => focusRow(i)}
                  onFocusIn={() => focusRow(i)}
                  onPress={() => {
                    if (untracked(closing)) return;
                    action.onSelect();
                    changed(false);
                  }}
                >
                  <View class={`${ROW} ${lit() ? "bg-muted" : ""}`}>
                    {action.glyph && <DotIcon glyph={action.glyph} class="text-muted-foreground" />}
                    <Text class="flex-1 text-[13px] text-foreground truncate">{action.label}</Text>
                  </View>
                </View>
              );
            })}
          </View>
          {subPos() !== null && subOption() ? (
            <View
              class="absolute min-w-[196px] rounded-lg border border-border bg-popover shadow-lg"
              style={{ left: subPos()!.x, top: subPos()!.y }}
              onLayout={(e) => {
                subSize.set({ w: e.bounds.size.width, h: e.bounds.size.height });
                if (subOption() && subPos()) {
                  const key = subOption()!.key;
                  const at = subPos()!;
                  aim.box(key, { x: at.x, y: at.y, width: e.bounds.size.width, height: e.bounds.size.height });
                }
              }}
              onMouseEnter={aim.enter}
              onMouseLeave={aim.leave}
            >
              {untracked(() => subOption()!.choices).map((item, j) => {
                const chosen = subOption()!.value === item.key;
                const lit = () => choice() === j;
                return (
                  <View
                    role="menuitemradio"
                    accessibilityLabel={item.label}
                    accessibilityDescription={subOption()!.counts?.[j]?.toString()}
                    class={`${ITEM} ${lit() ? "bg-muted" : ""}`}
                    onMouseEnter={() => {
                      aim.enter();
                      choice.set(j);
                    }}
                    onFocusIn={() => {
                      choice.set(j);
                      aim.focus();
                    }}
                    onPress={() => pickChoice(subOption()!, item.key)}
                  >
                    <View class={`${ROW} ${lit() ? "bg-muted" : ""}`}>
                      <View class={chosen ? "" : "opacity-0"}>
                        <DotIcon glyph="check" class="text-accent" />
                      </View>
                      <Text class={`${chosen ? "text-[13px] font-medium text-foreground truncate" : "text-[13px] text-muted-foreground truncate"} flex-1`}>{item.label}</Text>
                      {subOption()!.counts?.[j] !== undefined && <Text class="text-[13px] text-muted-foreground tabular-nums">{subOption()!.counts![j]}</Text>}
                    </View>
                  </View>
                );
              })}
            </View>
          ) : null}
        </Overlay>
      ) : null}
    </View>
  );
}

export interface Choice {
  key: string;
  label: string;
}

export interface MenuAction {
  label: string;
  glyph?: DotGlyph;
  onSelect: () => void;
}

export interface Options {
  key: string;
  label: string;
  value: string;
  /** They stay as they are while the menu is there. */
  choices: Choice[];
  /** How many things each choice shows. */
  counts?: number[];
  onChoose: (key: string) => void;
}

/** An item that shows a check while it is on. */
export function CheckItem(props: { label: string; checked: boolean; count?: number; detail?: string; closeOnSelect?: boolean; role?: "menuitemradio"; class?: string; onFocusIn?: () => void; onSelect: () => void }) {
  const row = props.detail ? "h-10 flex-row items-center gap-2 px-2.5 rounded-md group-hover:bg-muted group-focus:bg-muted" : ROW;
  const labelClass = props.checked ? "text-[13px] font-medium text-foreground truncate" : "text-[13px] text-muted-foreground truncate";
  return (
    <MenuItem class={`${ITEM} ${props.class ?? ""}`} role={props.role} checked={props.checked} closeOnSelect={props.closeOnSelect ?? true} accessibilityLabel={props.label} accessibilityDescription={props.count?.toString()} onFocusIn={props.onFocusIn} onSelect={props.onSelect}>
      <View class={row}>
        <View class={props.checked ? "" : "opacity-0"}>
          <DotIcon glyph="check" class="text-accent" />
        </View>
        {props.detail ? (
          <View class="min-w-0 flex-1 gap-0">
            <Text class={`${labelClass} flex-none`}>{props.label}</Text>
            <Text class="text-[11px] text-muted-foreground truncate">{props.detail}</Text>
          </View>
        ) : (
          <Text class={`${labelClass} flex-1`}>{props.label}</Text>
        )}
        {props.count !== undefined && <Text class="text-[13px] text-muted-foreground tabular-nums">{props.count}</Text>}
      </View>
    </MenuItem>
  );
}

export function ActionItem(props: { label: string; glyph?: DotGlyph; class?: string; onSelect: () => void }) {
  return (
    <MenuItem class={`${ITEM} ${props.class ?? ""}`} accessibilityLabel={props.label} onSelect={props.onSelect}>
      <View class={ROW}>
        {props.glyph && <DotIcon glyph={props.glyph} class="text-muted-foreground" />}
        <Text class="flex-1 text-[13px] text-foreground truncate">{props.label}</Text>
      </View>
    </MenuItem>
  );
}

/** A menu in the window's look. */
export function Dropdown(props: {
  trigger: JSX.Element;
  align?: "start" | "end";
  onOpenChange?: (open: boolean) => void;
  items?: () => DropdownItem[];
  empty?: string;
  scroll?: boolean;
  children?: JSX.Element;
} & Pick<ViewProps, "onMouseMove" | "onMouseEnter" | "onMouseLeave">) {
  if (integrated) return <IntegratedDropdown {...props} items={props.items ?? (() => [])} />;
  const rows = () => {
    const items = props.items;
    if (!items) return null;
    const list = () => [items()].map((entries) => entries.map((item) =>
      item.checked !== undefined ? (
        <CheckItem
          role={item.role}
          label={item.label}
          checked={item.checked}
          count={item.count}
          detail={item.detail}
          closeOnSelect={item.closeOnSelect}
          onSelect={item.onSelect}
        />
      ) : (
        <ActionItem label={item.label} glyph={item.glyph} onSelect={item.onSelect} />
      ),
    ));
    return (
      <>
        {props.empty !== undefined && <Text class="px-3 py-2 text-[13px] text-muted-foreground">{props.empty}</Text>}
        {props.scroll ? <Scroll class="max-h-[360px] w-64" contentClass="gap-0">{list()}</Scroll> : list()}
      </>
    );
  };
  return (
    <Menu
      placement="bottom"
      align={props.align}
      offset={6}
      popupClass="min-w-[196px] rounded-lg bg-popover border border-border shadow-lg transition duration-150 ease-out"
      popupStartingClass="opacity-0 -translate-y-1"
      popupEndingClass="opacity-0"
      trigger={props.trigger}
      onOpenChange={(e) => props.onOpenChange?.(e.open)}
    >
      <View onMouseMove={props.onMouseMove} onMouseEnter={props.onMouseEnter} onMouseLeave={props.onMouseLeave}>
        {props.items ? rows() : props.children}
      </View>
    </Menu>
  );
}

/** A menu of settings, each with its choices in a submenu. */
export function OptionsMenu(props: { trigger: JSX.Element; options: Options[]; actions?: MenuAction[]; onOpenChange: (open: boolean) => void }) {
  if (integrated) return <IntegratedOptionsMenu {...props} />;
  const aim = safeTriangle();
  const keys = untracked(() => props.options.map((option) => option.key));
  const changed = (open: boolean) => {
    aim.reset();
    props.onOpenChange(open);
  };
  return (
    <Dropdown trigger={props.trigger} onOpenChange={changed} onMouseMove={aim.move} onMouseEnter={aim.enter} onMouseLeave={aim.leave}>
      {keys.map((key, i) => {
        const option = () => props.options[i];
        let list: ViewRef;
        return (
          <Submenu
            open={aim.open() === key}
            offset={6}
            onOpenChange={(e) => aim.ask(key, e.open, e.reason)}
            trigger={
              <MenuItem class={ITEM} accessibilityLabel={option().label} onFocusIn={() => aim.focus(key)} onMouseLeave={aim.drop}>
                <View class={`${ROW} ${aim.open() === key ? "bg-muted" : ""}`}>
                  <Text class="flex-1 text-[13px] text-foreground">{option().label}</Text>
                  <Text class="text-[13px] text-muted-foreground">{option().choices.find((choice) => choice.key === option().value)?.label}</Text>
                  <View testID={`${key}-arrow`} class="text-muted-foreground">
                    <DotIcon glyph="chevronRight" />
                  </View>
                </View>
              </MenuItem>
            }
          >
            <View ref={(view) => (list = view)} onLayout={() => aim.place(key, list)} onMouseEnter={aim.enter} onMouseLeave={aim.leave}>
              {untracked(() => option().choices).map((choice, at) => (
                <CheckItem role="menuitemradio" label={choice.label} checked={option().value === choice.key} count={option().counts?.[at]} onFocusIn={() => aim.focus()} onSelect={() => option().onChoose(choice.key)} />
              ))}
            </View>
          </Submenu>
        );
      })}
      {(props.actions ?? []).map((action, i) => (
        <ActionItem class={i === 0 ? "mt-1" : ""} label={action.label} glyph={action.glyph} onSelect={action.onSelect} />
      ))}
    </Dropdown>
  );
}
