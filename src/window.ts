import { platform, signal, untracked } from "nsh";
import { Session } from "refect-native";
import { Window } from "nsh/desktop";
import type { WindowRef } from "nsh/desktop";
import type { Listed } from "./session";

/** Whether the window is open; the equalizer works on without it. */
export const shown = signal(true);
/** Whether the window shows the compact set of controls. */
export const mini = signal(false);
const MINI_WIDTH = 420;
const MINI_HEIGHT = 240;
const FULL_MIN_WIDTH = 480;
const FULL_MIN_HEIGHT = 560;
const FULL_WIDTH = 1360;
const FULL_HEIGHT = 820;

type Placement = { mode?: "normal" | "maximized" | "fullScreen"; bounds: { origin: { x: number; y: number }; size: { width: number; height: number } } };
let beforeMini: Placement | null = null;
/** The window and mode its attributes were last applied to, so a re-render never resets a full window. */
let applied: { win: WindowRef; mini: boolean } | null = null;

const linux = platform.os === "linux";

function miniAttributes(win: WindowRef) {
  if (linux) {
    win.set({
      minSize: { width: MINI_WIDTH, height: MINI_HEIGHT },
      maxSize: null,
      sizeToContent: true,
      resizable: false,
      level: "floating",
      titleBar: { style: "hidden", height: 40, controls: "system" },
    });
    return;
  }
  win.set({
    minSize: { width: MINI_WIDTH, height: MINI_HEIGHT },
    maxSize: null,
    sizeToContent: true,
    resizable: false,
    movable: true,
    minimizable: true,
    maximizable: false,
    closable: true,
    level: "floating",
    titleBar: { style: "hidden", height: 40, controls: "system" },
  });
}

function fullAttributes(win: WindowRef) {
  if (linux) {
    win.set({
      minSize: { width: FULL_MIN_WIDTH, height: FULL_MIN_HEIGHT },
      maxSize: null,
      sizeToContent: false,
      resizable: true,
      level: "normal",
      titleBar: { style: "default", controls: "system", height: null },
    });
  } else {
    win.set({
      minSize: { width: FULL_MIN_WIDTH, height: FULL_MIN_HEIGHT },
      maxSize: null,
      sizeToContent: false,
      resizable: true,
      movable: true,
      minimizable: true,
      maximizable: true,
      closable: true,
      level: "normal",
      titleBar: { style: "default", controls: "system", height: null },
    });
  }
  if (beforeMini) {
    const placement = beforeMini;
    beforeMini = null;
    win.setPlacement(placement);
  } else {
    win.setBounds({ size: { width: FULL_WIDTH, height: FULL_HEIGHT }, animated: false });
  }
}

/** Hyprland floats/resizes the compact window itself; false on other desktops. */
function hyprMini(win: WindowRef, on: boolean): boolean {
  const read = (Session as { miniWindow?: (on: boolean, width: number, height: number) => boolean }).miniWindow;
  if (typeof read !== "function") return false;
  try {
    if (on) {
      const state = win.state();
      if (state && state.mode !== "normal") win.setMode("normal");
    }
    return read(on, MINI_WIDTH, MINI_HEIGHT) === true;
  } catch {
    return false;
  }
}

/** Applies the current mini/full state to the open window, whether it was open or just reopened. */
export function syncMiniWindow() {
  const win = untracked(() => Window.get("main"));
  const want = untracked(mini);
  if (!win) {
    if (!want) beforeMini = null;
    return;
  }
  if (applied && applied.win === win && applied.mini === want) return;
  const transition = applied?.win === win || applied?.mini === true;
  if (want) {
    if (linux && hyprMini(win, true)) {
      applied = { win, mini: true };
      return;
    }
    if (applied?.win === win || beforeMini === null) {
      const state = win.state();
      if (state) beforeMini = state.placement;
      if (applied?.win === win && state && state.mode !== "normal") win.setMode("normal");
    }
    miniAttributes(win);
  } else {
    if (linux && transition && hyprMini(win, false)) {
      beforeMini = null;
      applied = { win, mini: false };
      return;
    }
    // A normal window that merely opened already has the full attributes from Main; only a
    // window leaving mini mode (or one that was hidden while mini) needs them applied again.
    if (transition) fullAttributes(win);
  }
  applied = { win, mini: want };
}

/** Switches the window between the full equalizer and the compact controls, keeping the full size to return to. */
export function setMini(on: boolean) {
  if (on === untracked(mini)) return;
  const win = untracked(() => Window.get("main"));
  mini.set(on);
  if (!win && on) {
    // Choosing mini mode from the tray opens the compact window once it mounts.
    openWindow();
    return;
  }
  syncMiniWindow();
}
type Page = "equalizer" | "library" | "settings" | "checkup";
export const page = signal<Page>("equalizer");
/** Whether a narrow window shows its presets. */
export const drawer = signal(false);
/** The preset whose deletion is to be confirmed. */
export const deleting = signal<Listed | null>(null);

/** Whether the settings are to show their About section next. */
export const aboutAsked = signal(false);

/** Shows `next` with nothing over it. */
export function show(next: Page) {
  drawer.set(false);
  deleting.set(null);
  page.set(next);
}

/** Opens the window, or brings it to the front. */
export function openWindow() {
  shown.set(true);
  untracked(() => Window.get("main"))?.focus();
}

/** Opens the window where updates are installed. */
export function openAbout() {
  aboutAsked.set(true);
  show("settings");
  openWindow();
}
