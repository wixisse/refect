import { platform, signal, untracked } from "nsh";
import { Session } from "refect-native";
import { Window } from "nsh/desktop";
import type { WindowRef } from "nsh/desktop";
import { TITLE_BAR_HEIGHT, customChrome } from "./chrome";
import type { Listed } from "./session";

/** Whether the window is open; the equalizer works on without it. */
export const shown = signal(true);
/** Whether the window shows the compact set of controls. */
export const mini = signal(false);
/** Whether the compact window stays above other windows on Windows/macOS. */
export const miniPinned = signal(true);
const MINI_WIDTH = 420;
const MINI_HEIGHT = 240;
const MINI_MIN_WIDTH = 360;
const MINI_MIN_HEIGHT = 220;
const MINI_MAX_WIDTH = 860;
const MINI_MAX_HEIGHT = 640;
const FULL_MIN_WIDTH = 480;
const FULL_MIN_HEIGHT = 560;
const FULL_WIDTH = 1360;
const FULL_HEIGHT = 820;

type Placement = { mode?: "normal" | "maximized" | "fullScreen"; bounds: { origin: { x: number; y: number }; size: { width: number; height: number } } };
let beforeMini: Placement | null = null;
let lastMiniSize = { width: MINI_WIDTH, height: MINI_HEIGHT };
let lastMiniPlacement: Placement | null = null;

/** Whether a compact window has been resized to its largest size, so it should become the full equalizer. */
export function miniMaxed(size: { width: number; height: number }) {
  return size.width >= MINI_MAX_WIDTH || size.height >= MINI_MAX_HEIGHT;
}

function fittedFull(placement: Placement): Placement {
  const { origin, size } = placement.bounds;
  return {
    ...placement,
    bounds: {
      origin,
      size: {
        width: Math.max(FULL_MIN_WIDTH, size.width),
        height: Math.max(FULL_MIN_HEIGHT, size.height),
      },
    },
  };
}
/** The window and mode its attributes were last applied to, so a re-render never resets a full window. */
let applied: { win: WindowRef; mini: boolean } | null = null;

const linux = platform.os === "linux";

function miniSizeAttributes(win: WindowRef) {
  win.set({
    minSize: { width: MINI_MIN_WIDTH, height: MINI_MIN_HEIGHT },
    maxSize: null,
    sizeToContent: false,
    resizable: true,
    movable: true,
    minimizable: true,
    maximizable: true,
    closable: true,
  });
}

function miniAttributes(win: WindowRef) {
  win.set({
    minSize: { width: MINI_MIN_WIDTH, height: MINI_MIN_HEIGHT },
    maxSize: null,
    sizeToContent: false,
    resizable: true,
    movable: true,
    minimizable: true,
    maximizable: true,
    closable: true,
    level: miniPinned() ? "floating" : "normal",
    titleBar: {
      style: "hidden",
      height: customChrome ? TITLE_BAR_HEIGHT : 40,
      controls: customChrome ? "app" : "system",
    },
  });
}

/** Undefined placement restores the full window, null leaves placement as the desktop restored it. */
function fullAttributes(win: WindowRef, placement?: Placement | null) {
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
    titleBar: customChrome
      ? { style: "hidden", controls: "app", height: TITLE_BAR_HEIGHT }
      : { style: "default", controls: "system", height: null },
  });
  if (placement === null) {
    beforeMini = null;
    return;
  }
  const restore = placement ?? beforeMini;
  beforeMini = null;
  if (restore) {
    win.setPlacement(fittedFull(restore));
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
export function syncMiniWindow(preserve?: Placement | null) {
  const win = untracked(() => Window.get("main"));
  const want = untracked(mini);
  if (!win) {
    if (!want) beforeMini = null;
    return;
  }
  if (applied && applied.win === win && applied.mini === want) return;
  const transition = applied?.win === win || applied?.mini === true;
  if (want) {
    const state = win.state();
    if (!linux && transition && state) beforeMini = state.placement;
    if (state && state.mode !== "normal") win.setMode("normal");
    if (linux) {
      miniSizeAttributes(win);
      if (hyprMini(win, true)) {
        applied = { win, mini: true };
        // Let the host apply the smaller minimum before asking Hyprland for the compact size once more.
        setTimeout(() => {
          if (untracked(mini) && Window.get("main") === win) hyprMini(win, true);
        }, 100);
        return;
      }
    }
    miniAttributes(win);
    if (!beforeMini && state) beforeMini = state.placement;
    if (!linux && lastMiniPlacement) {
      win.setPlacement({ ...lastMiniPlacement, mode: "normal" });
    } else {
      const size = linux ? { width: MINI_WIDTH, height: MINI_HEIGHT } : lastMiniSize;
      win.setBounds({ size, animated: false });
    }
  } else if (transition) {
    if (linux) {
      const restored = hyprMini(win, false);
      fullAttributes(win, preserve ?? (restored ? null : undefined));
    } else {
      const state = win.state();
      if (state && state.mode === "normal" && !miniMaxed(state.bounds.size)) {
        lastMiniSize = {
          width: Math.max(MINI_MIN_WIDTH, Math.min(MINI_MAX_WIDTH - 1, Math.round(state.bounds.size.width))),
          height: Math.max(MINI_MIN_HEIGHT, Math.min(MINI_MAX_HEIGHT - 1, Math.round(state.bounds.size.height))),
        };
        lastMiniPlacement = state.placement;
      }
      fullAttributes(win, preserve ?? undefined);
    }
  }
  applied = { win, mini: want };
}

/** Switches the window between the full equalizer and the compact controls, keeping the full size to return to. */
/** Toggles whether the compact window stays above other windows on Windows/macOS. */
export function setMiniPinned(on: boolean) {
  if (on === untracked(miniPinned)) return;
  miniPinned.set(on);
  if (untracked(mini) && platform.os !== "linux") {
    untracked(() => Window.get("main"))?.set({ level: on ? "floating" : "normal" });
  }
}

export function setMini(on: boolean, options?: { keepPlacement?: boolean }) {
  if (on === untracked(mini)) return;
  const win = untracked(() => Window.get("main"));
  const preserve = !on && options?.keepPlacement ? win?.state()?.placement ?? null : null;
  mini.set(on);
  if (!win && on) {
    // Choosing mini mode from the tray opens the compact window once it mounts.
    openWindow();
    return;
  }
  syncMiniWindow(preserve);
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
