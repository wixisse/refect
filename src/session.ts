import { batch, cleanup, computed, signal, untracked } from "nsh";
import type { Signal } from "nsh";
import { Catalog, Session } from "refect-native";
import { copy } from "./copy";
import { showNotice } from "./notice";

export interface Band {
  index: number;
  freq: number;
  gain: number;
  q: number;
  kind_key: string;
}

export interface Output {
  name: string;
  label: string;
  selected: boolean;
  detail?: string;
  running?: boolean;
}

export type DynamicsMode = "clean" | "night" | "punch";

export interface DynamicsSettings {
  enabled: boolean;
  mode: DynamicsMode;
  amount: number;
  limiter: boolean;
}

export interface BassSettings {
  enabled: boolean;
  boost_db: number;
  mono_below_hz: number;
}

export interface OutputSettings {
  enabled: boolean;
  balance: number;
  mono: boolean;
  swap: boolean;
  sub_cutoff_hz: number;
  sub_gain_db: number;
  limiter: boolean;
}

export type SpatialMode = "crossfeed" | "wide" | "room" | "3d" | "binaural" | "upmix" | "concert" | "8d" | "quad";
export type OrbitPattern = "circle" | "figure-8" | "spiral";
export type SpatialSpace = "studio" | "small-room" | "big-hall" | "cathedral";

export interface SpatialSettings {
  enabled: boolean;
  mode: SpatialMode;
  amount: number;
  bass_cutoff: number;
  space: SpatialSpace;
  crossfeed_delay_ms: number;
  crossfeed_tone_hz: number;
  wide_focus_hz: number;
  wide_center: number;
  room_decay: number;
  room_damping: number;
  room_width: number;
  room_diffusion: number;
  three_d_rate_hz: number;
  three_d_sway: number;
  three_d_air: number;
  three_d_elevation: number;
  three_d_depth: number;
  binaural_angle: number;
  binaural_depth: number;
  upmix_width: number;
  upmix_height: number;
  upmix_depth: number;
  concert_width: number;
  concert_height: number;
  concert_depth: number;
  orbit_pattern: OrbitPattern;
  eight_d_rate_hz: number;
  eight_d_depth: number;
  eight_d_room: number;
}

export interface App {
  id: number;
  name: string;
  volume: number;
  mute: boolean;
}

export type NoiseMode = "off" | "anc" | "transparency" | "adaptive";

/** Noise control offered by the selected output's headset, when it supports any. */
export interface NoiseControl {
  device: string;
  family: string;
  mode: NoiseMode;
  modes: NoiseMode[];
}

/** A preset in My presets, Community, or an installed AutoEQ or Listening one. */
export interface Listed {
  index: number;
  name: string;
  group_key: "saved" | "autoeq" | "listening" | "community";
  subjective: boolean;
  active: boolean;
  modified: boolean;
  /** Its file; bundled presets have none. */
  file: string | null;
  /** The catalog's id, if it came from the community. */
  catalog_id: string | null;
  /** Whether the preset stores a processing chain. */
  chain: boolean;
  /** Changes with the saved contents. */
  revision: string;
  preamp: number;
}

/** Which presets the sidebar lists, and how. */
export interface PresetList {
  filter: "all" | "in-use" | "mine" | "community" | "autoeq" | "listening";
  sort: "library" | "name" | "preamp";
  compact: boolean;
}

/** How the window looks, under the names `settings.json` uses. */
export interface Look {
  theme: "system" | "dark" | "light" | "omarchy";
  theme_pack: string;
  accent: string;
  font: string;
  text_size: string;
  user_scale: number;
  corner: string;
  app_style: "default" | "pixel";
  show_grid: boolean;
  show_preamp: boolean;
  fill_curve: boolean;
  show_spectrum: boolean;
  viz: string;
  sidebar_animation: boolean;
  sidebar_pinned: boolean;
  language: string;
}

/** The look the settings resolve to; colors are `#aarrggbb`. */
export interface Appearance {
  dark: boolean;
  theme: Look["theme"];
  theme_pack: string;
  theme_pack_name: string;
  font: string;
  app_style: Look["app_style"];
  corner: string;
  text_scale: number;
  user_scale: number;
  colors: Record<"page" | "panel" | "panel_hi" | "border" | "text" | "faint" | "accent" | "ink" | "ok" | "warn" | "err" | "tint1" | "tint2", string>;
}

/** The A/B comparison's state while it is on: which slot plays, and how the engine matches them. */
export interface Ab {
  /** 0 is A, 1 is B. */
  slot: number;
  match: boolean;
  trim_db: number;
}

/** The parts of the status `refect-cli status` gives that the window shows. */
export interface Status {
  engine: "starting" | "running" | "error" | "disabled";
  error: string | null;
  /** Count of audible gaps reported by the audio engine. */
  underruns: number;
  bypass: boolean;
  /** Whether a new preset is open that has not been saved. */
  creating: boolean;
  /** `opened` changes when another preset is opened. */
  preset: { name: string; opened: number; current: number | null; modified: boolean; preamp: number; bands: Band[] };
  library: Listed[];
  /** `shown` holds the listed presets' indices, in order; `counts` how many each filter shows, in the order of its menu. */
  preset_list: PresetList & { shown: number[]; counts: number[] };
  /** Whether Refect plays where the system does by default. */
  auto_output: boolean;
  /** Headset noise control, present only when the selected output supports it. */
  noise_control?: NoiseControl | null;
  outputs: Output[];
  apps: App[];
  /** The A/B comparison while it is on. */
  ab: Ab | null;
  auto_preamp: boolean;
  /** Keep the current processing chain when switching presets. */
  chain_lock: boolean;
  /** Stereo spatial processing. */
  spatial: SpatialSettings;
  /** Dynamics: leveling, night mode and limiter. */
  dynamics: DynamicsSettings;
  /** Bass: low-end boost and mono fold-down. */
  bass: BassSettings;
  /** Final output stage: balance, mono, swap, sub and limiter. */
  output_stage: OutputSettings;
  /** The preset each output opens, by the output's name. */
  autoload: Record<string, string>;
  /** Whether the output in use opens the preset that is open now. */
  linked: boolean;
  /** Whether preset and setting suggestions are enabled. */
  suggestions: boolean;
  /** The name of the output in use; empty before one is found. */
  output: string;
  output_label: string;
  look: Look;
  appearance: Appearance;
}

const POLL = 50;
const REFUSAL_SHOWN = 10_000;

/** A change on its way to the session, merged from every edit since it set out. */
interface Wanted {
  change: object;
  show?: (status: Status, change: any) => Status;
}

/** How one kind of change reaches the session. */
interface Plan<C> {
  /** What the window shows until the answer. */
  show?: (status: Status, change: C) => Status;
  /** The next command, and what is left to send after it. */
  next: (change: C) => [command: object, left: C | null];
  /** Says so if the system did not take what the command changed. */
  untaken?: (status: Status, change: Partial<C>) => string | false;
}

/** The status as the session last gave it. */
export const actual = signal<Status | null>(null);
const wanted = signal<Record<string, Wanted>>({});
/** The status with the user's unanswered edits in it. */
export const status = computed<Status | null>(() => {
  const now = actual();
  return now && Object.values(wanted()).reduce((shown, { change, show }) => (show ? show(shown, change) : shown), now);
});
/** The rate the engine filters at, in Hz. */
export const rate = signal(48_000);
/** Why commands failed, by what they change. */
export const refused = signal<Record<string, string>>({});
/** The counts of failures that components on screen keep, by what they are about. */
export const counting = new Map<string, Set<Signal<number>>>();

/** Counts the changes under `key` that did not take while the component is there: its control, with a value of its own, then starts again. */
export function failuresOf(key: string) {
  const count = signal(0);
  const counts = counting.get(key) ?? new Set();
  counting.set(key, counts.add(count));
  cleanup(() => {
    counts.delete(count);
    if (counts.size === 0 && counting.get(key) === counts) counting.delete(key);
  });
  return count;
}
/** Whether nothing under `key` is on its way. */
export const settled = (key: string) => !(key in wanted());

let version = 0;
const waiting = new Map<string, object>();
const timers = new Map<string, number>();
const sending = new Map<string, Promise<void>>();

export const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

function without<T>(all: Record<string, T>, key: string) {
  const { [key]: _, ...others } = all;
  return others;
}

/** Takes over the session's status; a failure is shown and tried again. */
function refresh() {
  try {
    const now = Session.rate();
    if (now > 0) rate.set(now);
    const latest = Session.version();
    // A session that has not published yet, or has stopped, is at 0.
    if (latest === 0 || latest === version) return;
    actual.set(JSON.parse(Session.status()).data);
    version = latest;
  } catch (error) {
    refuse("status", message(error));
  }
}

/** Starts the session and follows it, saying why if it cannot; false while another Refect runs. */
export function start(systemDark: boolean, reducedMotion: boolean) {
  try {
    if (!Session.start(systemDark, reducedMotion)) return false;
    setInterval(refresh, POLL);
  } catch (error) {
    refused.set({ start: message(error) });
  }
  return true;
}

function accept(key: string) {
  clearTimeout(timers.get(key));
  timers.delete(key);
  refused.set(without(untracked(refused), key));
}

function refuse(key: string, error: string) {
  accept(key);
  refused.set({ ...untracked(refused), [key]: error });
  timers.set(key, setTimeout(() => accept(key), REFUSAL_SHOWN));
}

/** Sends a change, one command at a time per `key`; edits made meanwhile merge, and a failure drops them. */
function send<C extends object>(key: string, plan: Plan<C>, change: C) {
  const before = untracked(wanted)[key];
  waiting.set(key, { ...waiting.get(key), ...change });
  wanted.set({ ...untracked(wanted), [key]: { change: { ...before?.change, ...change }, show: plan.show } });
  if (!before) sending.set(key, deliver(key, plan));
}

async function deliver<C extends object>(key: string, plan: Plan<C>) {
  let error: string | null = null;
  try {
    for (let next = waiting.get(key) as C | undefined; next; next = waiting.get(key) as C | undefined) {
      const [command, left] = plan.next(next);
      if (left) waiting.set(key, left);
      else waiting.delete(key);
      const answer = JSON.parse(await Session.ask(JSON.stringify(command)));
      if (!answer.ok) throw new Error(answer.error);
      const done = Object.fromEntries(Object.entries(next).filter(([field]) => !left || !(field in left))) as Partial<C>;
      const untaken = plan.untaken?.(answer.data, done);
      if (untaken) throw new Error(untaken);
    }
  } catch (thrown) {
    error = message(thrown);
  }
  batch(() => {
    waiting.delete(key);
    sending.delete(key);
    if (error === null) accept(key);
    else {
      refuse(key, error);
      for (const count of [...(counting.get(key) ?? [])]) count.set(untracked(count) + 1);
    }
    wanted.set(without(untracked(wanted), key));
    refresh();
  });
}

type BandChange = Partial<Pick<Band, "freq" | "gain" | "q">> & { kind?: string };

/** The preset that is open now, which the user's changes are meant for. */
export const opened = () => untracked(status)?.preset.opened;

/** Presets opened most recently, newest first. */
export const recent = signal<{ name: string; file: string | null; catalog_id: string | null }[]>([]);

type BandValues = Pick<Band, "freq" | "gain" | "q" | "kind_key">;
type Step =
  | { kind: "band"; opened: number | undefined; index: number; before: BandValues; after: BandValues }
  | { kind: "preamp"; opened: number | undefined; before: number; after: number };

const past = signal<Step[]>([]);
const future = signal<Step[]>([]);
let lastKey = "";
let lastAt = 0;

export const canUndo = computed(() => {
  const steps = past();
  const top = steps[steps.length - 1];
  return top !== undefined && top.opened === opened();
});
export const canRedo = computed(() => {
  const steps = future();
  const top = steps[steps.length - 1];
  return top !== undefined && top.opened === opened();
});

function clearHistory() {
  past.set([]);
  future.set([]);
  lastKey = "";
  lastAt = 0;
}

function sameValues(a: BandValues, b: BandValues) {
  return a.freq === b.freq && a.gain === b.gain && a.q === b.q && a.kind_key === b.kind_key;
}

function recordBand(target: number | undefined, index: number, before: BandValues, after: BandValues) {
  if (sameValues(before, after)) return;
  const key = `band-${target}-${index}`;
  const now = Date.now();
  const steps = untracked(past);
  const top = steps[steps.length - 1];
  future.set([]);
  if (lastKey === key && now - lastAt < 600 && top?.kind === "band" && top.index === index && top.opened === target) {
    past.set([...steps.slice(0, -1), { ...top, after }]);
  } else {
    past.set([...steps, { kind: "band", opened: target, index, before, after }]);
  }
  lastKey = key;
  lastAt = now;
}

function sendBand(index: number, change: BandChange, target: number | undefined) {
  const plan: Plan<BandChange> = {
    show: (s, { kind, ...numbers }) => {
      if (s.preset.opened !== target) return s;
      const next = { ...numbers, ...(kind ? { kind_key: kind } : {}) };
      return { ...s, preset: { ...s.preset, bands: s.preset.bands.map((b) => (b.index === index ? { ...b, ...next } : b)) } };
    },
    next: (edits) => [{ cmd: "band", index, ...edits, opened: target }, null],
  };
  send(`band-${target}-${index}`, plan, change);
}

export function editBand(index: number, change: BandChange) {
  const target = opened();
  const band = untracked(status)?.preset.bands.find((b) => b.index === index);
  if (band) {
    const before: BandValues = { freq: band.freq, gain: band.gain, q: band.q, kind_key: band.kind_key };
    const after: BandValues = {
      freq: change.freq ?? before.freq,
      gain: change.gain ?? before.gain,
      q: change.q ?? before.q,
      kind_key: change.kind ?? before.kind_key,
    };
    recordBand(target, index, before, after);
  }
  sendBand(index, change, target);
}

/** Clears the selected band's gain to 0 dB. */
export function resetBandGain(index: number) {
  const band = untracked(status)?.preset.bands.find((b) => b.index === index);
  if (!band || band.gain === 0) return;
  editBand(index, { gain: 0 });
  showNotice(copy.bandReset(index), { label: copy.undo, run: undoEdit });
}

/** Whether the user is changing a band now. */
export const editing = () => Object.keys(wanted()).some((key) => key.startsWith("band-"));

/** The bands of the preset under the pointer, while there is one. */
export const previewed = signal<Band[] | null>(null);
let pointed = 0;

/** Shows what a listed preset would sound like, or stops with `null`. */
export async function preview(preset: Listed | null) {
  const mine = ++pointed;
  if (!preset) return previewed.set(null);
  try {
    const answer = JSON.parse(await Session.ask(JSON.stringify({ cmd: "preview", name: preset.name, file: preset.file, catalog_id: preset.catalog_id })));
    if (!answer.ok) throw new Error(answer.error);
    if (mine === pointed) previewed.set(answer.data.bands);
  } catch (error) {
    if (mine !== pointed) return;
    previewed.set(null);
    refuse("preview", message(error));
  }
}

/** The preamp of the preset `opened` set by hand, which turns the guard off, or the guard alone. */
type PreampChange = { guarded: boolean; preamp?: number; opened?: number };

const preampPlan: Plan<PreampChange> = {
  show: (s, { guarded, preamp, opened }) => ({
    ...s,
    auto_preamp: guarded,
    preset: preamp !== undefined && s.preset.opened === opened ? { ...s.preset, preamp } : s.preset,
  }),
  next: ({ guarded, preamp, opened }) => [preamp === undefined ? { cmd: "auto-preamp", on: guarded } : { cmd: "preamp", db: preamp, opened }, null],
};

function recordPreamp(target: number | undefined, before: number, after: number) {
  if (before === after) return;
  const key = `preamp-${target}`;
  const now = Date.now();
  const steps = untracked(past);
  const top = steps[steps.length - 1];
  future.set([]);
  if (lastKey === key && now - lastAt < 600 && top?.kind === "preamp" && top.opened === target) {
    past.set([...steps.slice(0, -1), { ...top, after }]);
  } else {
    past.set([...steps, { kind: "preamp", opened: target, before, after }]);
  }
  lastKey = key;
  lastAt = now;
}

function sendPreamp(preamp: number, target: number | undefined) {
  send("preamp", preampPlan, { guarded: false, preamp, opened: target });
}

export const setPreamp = (preamp: number) => {
  const target = opened();
  const before = untracked(status)?.preset.preamp;
  if (before !== undefined) recordPreamp(target, before, preamp);
  sendPreamp(preamp, target);
};

function applyStep(step: Step, direction: "undo" | "redo") {
  if (opened() !== step.opened) return false;
  if (step.kind === "band") {
    const values = direction === "undo" ? step.before : step.after;
    sendBand(step.index, { freq: values.freq, gain: values.gain, q: values.q, kind: values.kind_key }, step.opened);
  } else {
    sendPreamp(direction === "undo" ? step.before : step.after, step.opened);
  }
  return true;
}

/** Undoes the last band or preamp change of this preset. */
export function undoEdit() {
  const steps = untracked(past);
  const top = steps[steps.length - 1];
  if (!top || !applyStep(top, "undo")) return false;
  past.set(steps.slice(0, -1));
  future.set([...untracked(future), top]);
  lastKey = "";
  lastAt = 0;
  showNotice(copy.undone, { label: copy.redo, run: redoEdit });
  return true;
}

/** Redoes the last undone change of this preset. */
export function redoEdit() {
  const steps = untracked(future);
  const top = steps[steps.length - 1];
  if (!top || !applyStep(top, "redo")) return false;
  future.set(steps.slice(0, -1));
  past.set([...untracked(past), top]);
  lastKey = "";
  lastAt = 0;
  showNotice(copy.redone, { label: copy.undo, run: undoEdit });
  return true;
}

/** Runs the A/B comparison: start, stop, which slot plays, or whether the engine matches their loudness. */
export function setAb(change: { slot?: "a" | "b"; stop?: boolean; active?: boolean; match?: boolean }) {
  send("ab", { next: (c) => [{ cmd: "ab", ...c }, null] }, change);
}

/** The guard takes the place of a preamp still waiting to be set. */
export const setAutoPreamp = (on: boolean) => send("preamp", preampPlan, on ? { guarded: true, preamp: undefined } : { guarded: false });

export function setBypass(bypass: boolean) {
  const plan: Plan<{ bypass: boolean }> = {
    show: (s, change) => ({ ...s, ...change }),
    next: (change) => [{ cmd: "bypass", on: change.bypass }, null],
  };
  send("bypass", plan, { bypass });
}

export function setOutput(name: string) {
  const label = untracked(status)?.outputs.find((output) => output.name === name)?.label ?? name;
  const plan: Plan<{ name: string; label: string }> = {
    next: (change) => [{ cmd: "output", name: change.name }, null],
    untaken: (s, change) => !s.outputs.some((output) => output.name === change.name && output.selected) && copy.outputUnchanged(change.label!),
  };
  send("output", plan, { name, label });
}

export function setLook(change: Partial<Look>) {
  const plan: Plan<Partial<Look>> = {
    show: (s, look) => ({ ...s, look: { ...s.look, ...look } }),
    next: (set) => [{ cmd: "settings", set }, null],
  };
  send("look", plan, change);
}

export function setPresetList(change: Partial<PresetList>) {
  const plan: Plan<Partial<PresetList>> = {
    show: (s, list) => ({ ...s, preset_list: { ...s.preset_list, ...list } }),
    next: (list) => [{ cmd: "preset-list", ...list }, null],
  };
  send("preset-list", plan, change);
}

export function setChainLock(on: boolean) {
  const plan: Plan<{ on: boolean }> = {
    show: (s, change) => ({ ...s, chain_lock: change.on }),
    next: (change) => [{ cmd: "chain-lock", ...change }, null],
  };
  send("chain-lock", plan, { on });
}

export function setAutoOutput(on: boolean) {
  const plan: Plan<{ on: boolean }> = {
    show: (s, change) => ({ ...s, auto_output: change.on }),
    next: (change) => [{ cmd: "auto-output", ...change }, null],
  };
  send("auto-output", plan, { on });
}

export function setSpatial(change: Partial<SpatialSettings>) {
  const plan: Plan<Partial<SpatialSettings>> = {
    show: (s, spatial) => ({ ...s, spatial: { ...s.spatial, ...spatial } }),
    next: (set) => [{ cmd: "spatial", set }, null],
  };
  send("spatial", plan, change);
}

export function setDynamics(change: Partial<DynamicsSettings>) {
  const plan: Plan<Partial<DynamicsSettings>> = {
    show: (s, dynamics) => ({ ...s, dynamics: { ...s.dynamics, ...dynamics } }),
    next: (set) => [{ cmd: "dynamics", set }, null],
  };
  send("dynamics", plan, change);
}

export function setBass(change: Partial<BassSettings>) {
  const plan: Plan<Partial<BassSettings>> = {
    show: (s, bass) => ({ ...s, bass: { ...s.bass, ...bass } }),
    next: (set) => [{ cmd: "bass", set }, null],
  };
  send("bass", plan, change);
}

export function setNoiseMode(mode: NoiseMode) {
  const plan: Plan<{ mode: NoiseMode }> = {
    show: (s, change) => (s.noise_control ? { ...s, noise_control: { ...s.noise_control, mode: change.mode } } : s),
    next: (change) => [{ cmd: "noise-mode", mode: change.mode }, null],
  };
  send("noise", plan, { mode });
}

export function setOutputStage(change: Partial<OutputSettings>) {
  const plan: Plan<Partial<OutputSettings>> = {
    show: (s, output_stage) => ({ ...s, output_stage: { ...s.output_stage, ...output_stage } }),
    next: (set) => [{ cmd: "output-stage", set }, null],
  };
  send("output-stage", plan, change);
}

export function setSuggestions(on: boolean) {
  const plan: Plan<{ on: boolean }> = {
    show: (s, change) => ({ ...s, suggestions: change.on }),
    next: (change) => [{ cmd: "suggestions", ...change }, null],
  };
  send("suggestions", plan, { on });
}

export const linkKey = (output: string) => `autoload-${output}`;

/** Has `output` open the preset that is open now, or none. */
export function setAutoload(output: string, on: boolean) {
  const plan: Plan<{ on: boolean; opened?: number }> = {
    show: (s, change) => {
      if (change.on && s.preset.opened !== change.opened) return s;
      const autoload = change.on ? { ...s.autoload, [output]: s.preset.name } : without(s.autoload, output);
      return { ...s, autoload, linked: s.output === output ? change.on : s.linked };
    },
    next: (change) => [{ cmd: "autoload", output, ...(change.on ? { open: true, opened: change.opened } : { off: true }) }, null],
  };
  send(linkKey(output), plan, { on, opened: opened() });
}

export function clearAutoload() {
  for (const output of Object.keys(untracked(status)?.autoload ?? {})) setAutoload(output, false);
}

export interface AppChange {
  volume?: number;
  mute?: boolean;
}

export const appKey = (id: number) => `app-${id}`;

/** Changes an app's volume and mute; an app is never heard at its old volume on the way. */
export function setApp(id: number, change: AppChange) {
  const name = untracked(status)?.apps.find((app) => app.id === id)?.name ?? "";
  const plan: Plan<AppChange> = {
    next: ({ volume, mute }) => {
      const muting: object = { cmd: "app-mute", id, mute };
      if (volume === undefined) return [muting, null];
      const louder: object = { cmd: "app-volume", id, volume };
      if (mute === undefined) return [louder, null];
      return mute ? [muting, { volume }] : [louder, { mute }];
    },
    untaken: (s, { volume, mute }) => {
      const app = s.apps.find((a) => a.id === id);
      const taken = app && (volume === undefined || Math.abs(app.volume - volume) < 0.001) && (mute === undefined || app.mute === mute);
      return !taken && copy.appUnchanged(name);
    },
  };
  send(appKey(id), plan, change);
}

/** Asks once and shows a refusal under `key`; gives the status it left, or null. */
async function attempt(key: string, ask: () => Promise<string>): Promise<Status | null> {
  try {
    const answer = JSON.parse(await ask());
    if (!answer.ok) throw new Error(answer.error);
    accept(key);
    return answer.data;
  } catch (error) {
    refuse(key, message(error));
    return null;
  } finally {
    refresh();
  }
}

let last: Promise<unknown> = Promise.resolve();

/** Carries out preset commands in the order they were given, after the edits made before them. */
export function command(key: string, asked: object) {
  const cmd = "cmd" in asked ? (asked as { cmd?: string; name?: string; file?: string | null; catalog_id?: string | null }) : null;
  if (cmd && ["select", "new", "import", "delete", "remove-community", "uninstall", "revert", "reset", "ab"].includes(cmd.cmd ?? "")) clearHistory();
  if (cmd?.cmd === "select" && cmd.name) {
    const entry = { name: cmd.name, file: cmd.file ?? null, catalog_id: cmd.catalog_id ?? null };
    recent.set([entry, ...untracked(recent).filter((item) => item.name !== entry.name || item.file !== entry.file)].slice(0, 5));
  }
  const turn = last.then(async () => {
    await Promise.all(sending.values());
    return attempt(key, () => Session.ask(JSON.stringify(asked)));
  });
  last = turn;
  return turn;
}

export { accept as clear, refuse as reject };

let fetched: Promise<unknown> = Promise.resolve();

/** Downloads a community preset into My presets, after those asked for before it: the first of a name keeps it. */
export function download(id: string) {
  const turn = fetched.then(() => attempt(`install-${id}`, () => Catalog.install(id)));
  fetched = turn;
  return turn;
}
