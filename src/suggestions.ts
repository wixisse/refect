import { effect, signal, untracked } from "nsh";
import { Session } from "refect-native";
import { copy } from "./copy";
import { dismissNotice, showNotice } from "./notice";
import { command, download, message, setAutoPreamp, setAutoload, status } from "./session";
import { show } from "./window";

export interface SuggestionOutput {
  name: string;
  label: string;
  category: "headphones" | "speaker" | "display" | "external" | "unknown";
}

export interface Suggestion {
  id: string;
  kind: "device" | "taste" | "setting";
  name: string;
  creator: string;
  details: string;
  group_key: string;
  installed: boolean;
  file: string | null;
  catalog_id: string | null;
  setting: string | null;
  score: number;
}

export interface SuggestionData {
  enabled: boolean;
  output: SuggestionOutput;
  items: Suggestion[];
}

export const suggestionData = signal<SuggestionData | null>(null);
export const suggestionBusy = signal<string | null>(null);
export const suggestionError = signal("");

let requests = 0;

async function ask(commandObject: object) {
  const answer = JSON.parse(await Session.ask(JSON.stringify(commandObject)));
  if (!answer.ok) throw new Error(answer.error);
  return answer.data;
}

/** Fetches fresh suggestions for the current output; only the latest answer wins. */
export async function refreshSuggestions() {
  const mine = ++requests;
  try {
    const answer = JSON.parse(await Session.ask(JSON.stringify({ cmd: "suggest" })));
    if (!answer.ok) throw new Error(answer.error);
    if (mine !== requests) return;
    suggestionData.set(answer.data);
    suggestionError.set("");
  } catch (error) {
    if (mine === requests) suggestionError.set(message(error));
  }
}

/** Installs and opens a suggested preset, or turns on the suggested setting. */
export async function useSuggestion(item: Suggestion, output: string, always = false) {
  if (untracked(suggestionBusy) !== null) return;
  suggestionBusy.set(item.id);
  try {
    if (item.kind === "setting") {
      if (item.setting === "auto-preamp") setAutoPreamp(true);
      return;
    }
    if (!item.installed) {
      const done = item.catalog_id ? await download(item.catalog_id) : await command(`suggest-install-${item.id}`, { cmd: "install", name: item.name });
      if (!done) return;
    }
    const target: Record<string, unknown> = { name: item.name };
    if (item.file) target.file = item.file;
    if (item.catalog_id) target.catalog_id = item.catalog_id;
    const selected = await command(`suggest-select-${item.id}`, { cmd: "select", ...target });
    if (selected && always && output !== "") setAutoload(output, true);
  } catch (error) {
    suggestionError.set(message(error));
  } finally {
    suggestionBusy.set(null);
    void refreshSuggestions();
  }
}

export async function dismissSuggestion(id: string) {
  try {
    await ask({ cmd: "suggest-dismiss", id });
    await refreshSuggestions();
  } catch (error) {
    suggestionError.set(message(error));
  }
}

export async function resetDismissedSuggestions() {
  try {
    await ask({ cmd: "suggestions-reset" });
    await refreshSuggestions();
  } catch (error) {
    suggestionError.set(message(error));
  }
}

/** Refreshes suggestions when the output or presets change, and notes useful discoveries on a new output. */
export function watchSuggestions() {
  let lastOutput: string | null = null;
  let lastFingerprint = "";
  let timer: ReturnType<typeof setTimeout> | undefined;
  effect(() => {
    const now = status();
    if (!now) return;
    const library = now.library.map((preset) => `${preset.name}:${preset.revision}:${preset.active}:${preset.modified}`).join(",");
    const bands = now.preset.bands.map((band) => `${band.freq}:${band.gain}:${band.q}:${band.kind_key}`).join(",");
    const fingerprint = `${now.output}|${now.suggestions}|${now.preset.opened}|${now.preset.modified}|${bands}|${library}`;
    if (fingerprint === lastFingerprint) return;
    lastFingerprint = fingerprint;
    let changedOutput = false;
    if (now.output !== "") {
      if (lastOutput === null) lastOutput = now.output;
      else if (lastOutput !== now.output) {
        lastOutput = now.output;
        changedOutput = true;
      }
    }
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      void refreshSuggestions().then(() => {
        const data = untracked(suggestionData);
        const current = untracked(status);
        if (!changedOutput || !current?.suggestions || !data?.enabled) return;
        const count = data.items.filter((item) => item.kind !== "setting").length;
        if (count === 0) return;
        showNotice(copy.suggestNotice(count), { label: copy.suggestView, run: () => { dismissNotice(); show("library"); } }, 6000);
      });
    }, changedOutput ? 0 : 120);
  });
}