import { signal, untracked } from "nsh";
import { Window } from "nsh/desktop";
import type { Listed } from "./session";

/** Whether the window is open; the equalizer works on without it. */
export const shown = signal(true);
/** Whether the window shows the compact set of controls. */
export const mini = signal(false);
const MINI_WIDTH = 420;
const MINI_HEIGHT = 240;
let beforeMini: { mode?: "normal" | "maximized" | "fullScreen"; bounds: { origin: { x: number; y: number }; size: { width: number; height: number } } } | null = null;

/** Switches the window between the full equalizer and the compact controls, keeping the full size to return to. */
export function setMini(on: boolean) {
  if (on === untracked(mini)) return;
  const win = untracked(() => Window.get("main"));
  mini.set(on);
  if (!win) return;
  if (on) {
    const state = win.state();
    if (state) beforeMini = state.placement;
    if (state && state.mode !== "normal") win.setMode("normal");
    win.set({ minSize: { width: MINI_WIDTH, height: MINI_HEIGHT }, maxSize: null, sizeToContent: true, resizable: false, level: "floating", titleBar: { style: "hidden", height: 40, controls: "system" } });
  } else {
    win.set({ minSize: { width: 480, height: 560 }, maxSize: null, sizeToContent: false, resizable: true, level: "normal", titleBar: { style: "default", controls: "system", height: null } });
    if (beforeMini) {
      win.setPlacement(beforeMini);
      beforeMini = null;
    } else {
      win.setBounds({ size: { width: 1360, height: 820 }, animated: false });
    }
  }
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
