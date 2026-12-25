import { cleanup, signal, Text, untracked, View } from "nsh";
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
export function Dropdown(props: { trigger: JSX.Element; align?: "start" | "end"; onOpenChange?: (open: boolean) => void; children: JSX.Element } & Pick<ViewProps, "onMouseMove" | "onMouseEnter" | "onMouseLeave">) {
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
        {props.children}
      </View>
    </Menu>
  );
}

/** A menu of settings, each with its choices in a submenu. */
export function OptionsMenu(props: { trigger: JSX.Element; options: Options[]; actions?: MenuAction[]; onOpenChange: (open: boolean) => void }) {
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
