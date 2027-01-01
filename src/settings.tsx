import { appInfo, computed, effect, platform, Scroll, signal, Text, untracked, View } from "nsh";
import type { ViewRef } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import { availableLocales } from "nsh/i18n";
import { Button, SegmentedControl, Switch } from "ely/ui";
import { Session } from "refect-native";
import { copy } from "./copy";
import { Underline } from "./underline";
import { DotButton, DotIcon, DotIconButton } from "./icons";
import { css } from "./look";
import { Dropdown } from "./menu";
import type { DropdownItem } from "./menu";
import { Search } from "./search";
import { clear, clearAutoload, command, failuresOf, linkKey, message, reject, setAb, setAutoload, setAutoPreamp, setChainLock, setLook, setSuggestions } from "./session";
import type { Look, Status } from "./session";
import { narrow } from "./slide";
import { resetDismissedSuggestions } from "./suggestions";
import { check, download, openRelease, restart, step, update, updateError } from "./updates";
import { aboutAsked } from "./window";

const FOLDER = "folder";

interface Theme {
  id: string;
  name: string;
  colors: string[];
}

type Choice = [value: string, name: string];

const schemeChoices = (): Choice[] => [["system", copy.schemeSystem], ["dark", copy.schemeDark], ["light", copy.schemeLight]];
const omarchyChoice = (): Choice => ["omarchy", copy.schemeOmarchy];
const accentNames = (): Record<string, string> => ({ amber: copy.accentAmber, blue: copy.accentBlue, teal: copy.accentTeal, rose: copy.accentRose });
const fontChoices = (): Choice[] => [["sans", copy.fontSans], ["mono", copy.fontMono]];
/** Fonts Refect does not ship, which older settings may name. */
const otherFontChoices = (): Choice[] => [["poppins", copy.fontPoppins], ["noto", copy.fontNoto]];
const sizeChoices = (): Choice[] => [["small", copy.sizeSmall], ["default", copy.sizeDefault], ["large", copy.sizeLarge]];
const styleChoices = (): Choice[] => [["bars", copy.vizBars], ["line", copy.vizLine], ["mirror", copy.vizMirror], ["dots", copy.vizDots], ["blocks", copy.vizBlocks], ["peaks", copy.vizPeaks], ["ribbon", copy.vizRibbon]];

/** Each language named in its own script, so it is easy to find whichever language the app is showing. */
const LANGUAGE_NAMES: Record<string, string> = {
  ar: "العربية",
  bn: "বাংলা",
  cs: "Čeština",
  da: "Dansk",
  de: "Deutsch",
  el: "Ελληνικά",
  en: "English",
  es: "Español",
  fa: "فارسی",
  fi: "Suomi",
  fr: "Français",
  he: "עברית",
  hi: "हिन्दी",
  hu: "Magyar",
  id: "Bahasa Indonesia",
  it: "Italiano",
  ja: "日本語",
  ko: "한국어",
  nb: "Norsk bokmål",
  nl: "Nederlands",
  pl: "Polski",
  pt: "Português",
  ro: "Română",
  ru: "Русский",
  sv: "Svenska",
  th: "ไทย",
  tr: "Türkçe",
  uk: "Українська",
  vi: "Tiếng Việt",
  zh: "简体中文",
  "zh-Hant": "繁體中文",
};

const languageName = (code: string) => LANGUAGE_NAMES[code] ?? code;
/** Regional aliases kept so system tags like zh-TW or no resolve to the right translation, but not listed twice. */
const LANGUAGE_ALIASES = new Set(["no", "zh-TW", "zh-HK"]);

function Section(props: { title: string; children?: JSX.Element }) {
  return (
    <View class={narrow() ? "group gap-4" : "group flex-row items-start gap-12"}>
      <View class={narrow() ? "gap-2" : "w-36 shrink-0 gap-2 pt-1"}>
        <Text class="text-lg font-semibold text-foreground">{props.title}</Text>
        <Underline hover />
      </View>
      <View class={narrow() ? "min-w-0 gap-6 rounded-sm border border-foreground bg-card p-6" : "min-w-0 flex-1 gap-6 rounded-sm border border-foreground bg-card p-6"}>{props.children}</View>
    </View>
  );
}

function Controls(props: { children?: JSX.Element }) {
  return <View class="flex-row flex-wrap items-start gap-x-8 gap-y-6">{props.children}</View>;
}

function Choose(props: { label: string; choices: Choice[]; value: string; onChoose: (value: string) => void }) {
  return (
    <SegmentedControl
      label={props.label}
      items={props.choices.map(([, name]) => name)}
      value={props.choices.findIndex(([value]) => value === props.value)}
      onChange={(e) => props.onChoose(props.choices[e.index][0])}
    />
  );
}

function Toggle(props: { label: string; on: boolean; onChange: (on: boolean) => void }) {
  return <Switch label={props.label} on={copy.switchOn} off={copy.switchOff} checked={props.on} onChange={(e) => props.onChange(e.value)} />;
}

/** A compact, scrollable language picker that lists every shipped locale by its native name. */
function LanguageSelect(props: { value: string }) {
  const value = () => (props.value === "" ? "system" : props.value);
  const chosen = () => (value() === "system" ? copy.languageSystem : languageName(value()));
  const languages = () => [...new Set(availableLocales())].filter((code) => !LANGUAGE_ALIASES.has(code)).sort((a, b) => languageName(a).localeCompare(languageName(b)));
  return (
    <View class="gap-2">
      <Text class="font-mono text-xs uppercase font-medium text-foreground">{copy.language}</Text>
      <Dropdown
        align="start"
        trigger={
          <View
            role="button"
            accessibilityLabel={copy.language}
            accessibilityValue={{ text: chosen() }}
            class="h-10 w-56 flex-row items-center justify-between gap-3 rounded-md border border-border bg-card px-3 transition duration-100 ease-out hover:bg-muted"
          >
            <Text class="min-w-0 flex-1 truncate text-sm font-semibold text-foreground">{chosen()}</Text>
            <DotIcon glyph="chevronDown" class="text-muted-foreground" />
          </View>
        }
        scroll
        items={(): DropdownItem[] => {
          const current = value();
          return [
            { key: "system", role: "menuitemradio", label: copy.languageSystem, checked: current === "system", onSelect: () => setLook({ language: "system" }) },
            ...languages().map((code) => ({
              key: code,
              role: "menuitemradio" as const,
              label: languageName(code),
              checked: current === code,
              onSelect: () => setLook({ language: code }),
            })),
          ];
        }}
      ></Dropdown>
    </View>
  );
}

function ThemeTile(props: { theme: Theme; chosen: boolean }) {
  const name = () => props.theme.name || copy.themeDefault;
  return (
    <View class="group w-32 gap-2" role="radio" accessibilityLabel={name()} accessibilityState={{ checked: props.chosen }} onPress={() => setLook({ theme_pack: props.theme.id })}>
      <View class={`h-12 p-1 rounded-lg border-2 ${props.chosen ? "border-accent" : "border-transparent group-hover:border-border"}`}>
        <View class="flex-1 flex-row rounded-md border border-border overflow-hidden">
          {props.theme.colors.map((color) => <View class="flex-1" style={{ backgroundColor: css(color) }} />)}
        </View>
      </View>
      <Text class={`px-1.5 text-xs truncate ${props.chosen ? "font-semibold text-foreground" : "text-muted-foreground"}`}>{name()}</Text>
    </View>
  );
}

function Swatch(props: { color: string; name: string; chosen: boolean; onPress: () => void }) {
  return (
    <View class={`size-8 p-0.5 rounded-full border-2 ${props.chosen ? "border-foreground" : "border-transparent hover:border-border"}`} role="radio" accessibilityLabel={props.name} accessibilityState={{ checked: props.chosen }} onPress={props.onPress}>
      <View class="flex-1 rounded-full" style={{ backgroundColor: props.color }} />
    </View>
  );
}

/** The accents of the built-in look, or the one its theme brings. */
function Accent(props: { status: Status }) {
  const look = () => props.status.appearance;
  const from = computed(() => (look().theme === "omarchy" ? copy.schemeOmarchy : look().theme_pack === "" ? null : look().theme_pack_name));
  const dark = computed(() => look().dark);
  const accents = computed<{ id: string; color: string }[]>(() => JSON.parse(Session.accents(dark())));
  return (
    <View class="gap-2">
      <Text class="font-mono text-xs uppercase font-medium text-foreground">{copy.accent}</Text>
      {from() === null ? (
        <View class="h-10 flex-row items-center gap-3" role="radiogroup" accessibilityLabel={copy.accent}>
          {accents().map(({ id, color }) => <Swatch color={css(color)} name={accentNames()[id]} chosen={props.status.look.accent === id} onPress={() => setLook({ accent: id })} />)}
        </View>
      ) : (
        <View class="h-10 flex-row items-center gap-3">
          <View class="size-6 rounded-full bg-accent" />
          <Text class="text-sm text-muted-foreground">{copy.accentFrom(from()!)}</Text>
        </View>
      )}
    </View>
  );
}

/** Every theme as a strip of its colors, in the light or dark that shows now. */
function Themes(props: { status: Status }) {
  const query = signal("");
  const dark = computed(() => props.status.appearance.dark);
  const accent = computed(() => props.status.look.accent);
  const themes = computed<Theme[]>(() => JSON.parse(Session.themes(accent(), dark())));
  const found = computed(() => {
    const wanted = query().trim().toLowerCase();
    return themes().filter(({ id, name }) => [id, name || copy.themeDefault].some((text) => text.toLowerCase().includes(wanted)));
  });
  return (
    <View class="gap-5">
      <View class="w-72 max-w-full">
        <Search label={copy.themePlaceholder} value={query()} onChange={(wanted) => query.set(wanted)} />
      </View>
      <View class="flex-row flex-wrap gap-x-4 gap-y-5" role="radiogroup" accessibilityLabel={copy.theme}>
        {found().map((theme) => <ThemeTile theme={theme} chosen={props.status.look.theme_pack === theme.id} />)}
        {found().length === 0 && <Text class="text-sm text-muted-foreground">{copy.themeEmpty}</Text>}
      </View>
    </View>
  );
}

function AppearanceSettings(props: { look: Look; status: Status }) {
  const omarchy = computed(() => props.look.theme === "omarchy");
  const schemes = () => (platform.os === "linux" || omarchy() ? [...schemeChoices(), omarchyChoice()] : schemeChoices());
  const fonts = () => [...fontChoices(), ...otherFontChoices().filter(([font]) => font === props.look.font)];
  return (
    <Section title={copy.appearance}>
      <Controls>
        <Choose label={copy.scheme} choices={schemes()} value={props.look.theme} onChoose={(theme) => setLook({ theme: theme as Look["theme"] })} />
        <Accent status={props.status} />
        <Choose label={copy.font} choices={fonts()} value={props.look.font} onChoose={(font) => setLook({ font })} />
        <Choose label={copy.textSize} choices={sizeChoices()} value={props.look.text_size} onChoose={(text_size) => setLook({ text_size })} />
        <LanguageSelect value={props.look.language} />
        <Toggle label={copy.sidebarAnimation} on={props.look.sidebar_animation} onChange={(sidebar_animation) => setLook({ sidebar_animation })} />
      </Controls>
      {!omarchy() && (
        <View class="border-t border-border pt-6">
          <Themes status={props.status} />
        </View>
      )}
      <View class="flex-row items-center justify-end border-t border-border pt-5">
        <Button label={copy.resetLook} variant="outline" size="small" onPress={() => setLook(JSON.parse(Session.defaultLook()))} />
      </View>
    </Section>
  );
}

function GraphSettings(props: { look: Look }) {
  return (
    <Controls>
      <Toggle label={copy.grid} on={props.look.show_grid} onChange={(show_grid) => setLook({ show_grid })} />
      <Toggle label={copy.preampLine} on={props.look.show_preamp} onChange={(show_preamp) => setLook({ show_preamp })} />
      <Toggle label={copy.curveFill} on={props.look.fill_curve} onChange={(fill_curve) => setLook({ fill_curve })} />
      <Toggle label={copy.spectrum} on={props.look.show_spectrum} onChange={(show_spectrum) => setLook({ show_spectrum })} />
      {props.look.show_spectrum && <Choose label={copy.spectrumStyle} choices={styleChoices()} value={props.look.viz} onChoose={(viz) => setLook({ viz })} />}
    </Controls>
  );
}

/** Whether `output` opens the preset that is open now. */
function LinkToggle(props: { output: string; status: Status }) {
  const failures = failuresOf(linkKey(untracked(() => props.output)));
  return <View>{[failures()].map(() => <Toggle label={copy.autoload(props.status.output_label)} on={props.status.linked} onChange={(on) => setAutoload(props.output, on)} />)}</View>;
}

function PresetSettings(props: { status: Status }) {
  const output = computed(() => props.status.output);
  const labelOf = (name: string) => props.status.outputs.find((known) => known.name === name)?.label ?? name;
  // Compared as text: a new list would take the focus from its keys.
  const saved = computed(() => JSON.stringify(props.status.autoload));
  const links = computed(() => Object.entries<string>(JSON.parse(saved())));
  return (
    <Section title={copy.presetSettings}>
      {output() !== "" && (
        <View class="gap-6">
          {[output()].map((name) => <LinkToggle output={name} status={props.status} />)}
          <View class="border-t border-border" />
        </View>
      )}
      <View class="gap-3">
        <Text class="text-sm text-muted-foreground">{links().length ? copy.autoloadList : copy.autoloadEmpty}</Text>
        {links().map(([name, preset]) => (
          <View class="group h-10 flex-row items-center gap-6 rounded-lg px-2 -mx-2 hover:bg-muted">
            <Text class={`text-base font-semibold text-foreground truncate ${narrow() ? "flex-1" : "w-60"}`}>{labelOf(name)}</Text>
            <Text class="flex-1 text-base text-muted-foreground truncate">{preset}</Text>
            <View class="opacity-0 group-hover:opacity-100 group-focus-within:opacity-100">
              <DotIconButton glyph="minus" label={copy.autoloadRemove(labelOf(name))} onPress={() => setAutoload(name, false)} />
            </View>
          </View>
        ))}
      </View>
      <View class="flex-row flex-wrap items-center gap-3 border-t border-border pt-5">
        <Button label={copy.rescan} variant="outline" size="small" onPress={() => command("rescan", { cmd: "rescan" })} />
        {links().length > 0 && <Button label={copy.autoloadClear} variant="link" size="small" onPress={clearAutoload} />}
      </View>
    </Section>
  );
}

async function openFolder() {
  clear(FOLDER);
  try {
    await Session.openFolder();
  } catch (error) {
    reject(FOLDER, copy.folderFailed(message(error)));
  }
}

function SuggestionSettings(props: { status: Status }) {
  return (
    <Section title={copy.suggestions}>
      <View class="gap-5">
        <Toggle label={copy.suggestToggle} on={props.status.suggestions} onChange={setSuggestions} />
        <Text class="max-w-[640px] text-sm leading-6 text-muted-foreground">{copy.suggestHint}</Text>
      </View>
      <View class="flex-row flex-wrap items-center gap-3 border-t border-border pt-5">
        <Button label={copy.suggestReset} variant="outline" size="small" onPress={() => void resetDismissedSuggestions()} />
      </View>
    </Section>
  );
}

/** The one thing to do about updates now. */
function UpdateButton() {
  if (step() === "ready") return <Button label={copy.updateRestart} variant="primary" size="small" onPress={restart} />;
  if (step() === "installing") return <Button label={copy.updateInstalling} variant="primary" size="small" disabled />;
  if (step() === "checking") return <Button label={copy.updateChecking} variant="outline" size="small" disabled />;
  if (step() !== "available") return <Button label={copy.updateCheck} variant="outline" size="small" onPress={check} />;
  if (update()!.canInstall) return <Button label={copy.updateInstall} variant="primary" size="small" onPress={download} />;
  return <Button label={copy.updateOpen} variant="primary" size="small" onPress={openRelease} />;
}

function Updates() {
  const news = () => (update() ? copy.updateAvailable(update()!.version) : step() === "current" ? copy.updateCurrent : "");
  return (
    <View class="gap-5">
      <View class="flex-row flex-wrap items-baseline gap-x-4 gap-y-1">
        <Text class="text-sm text-muted-foreground tabular-nums">{copy.version(appInfo().version ?? "")}</Text>
        {news() !== "" && <Text class="text-sm font-semibold text-foreground tabular-nums">{news()}</Text>}
      </View>
      {updateError() !== "" && <Text role="alert" class="text-sm text-destructive">{updateError()}</Text>}
      <View class="flex-row flex-wrap items-center gap-3">
        {[step()].map(() => <UpdateButton />)}
        <Button label={copy.openFolder} variant="outline" size="small" onPress={openFolder} />
      </View>
    </View>
  );
}

/** Everything that is set once and left alone. */
export function Settings(props: { status: Status; onBack: () => void }) {
  let about!: ViewRef;
  const [lookFailures, preampFailures] = [failuresOf("look"), failuresOf("preamp")];
  effect(() => {
    if (!aboutAsked()) return;
    queueMicrotask(() => {
      aboutAsked.set(false);
      about.reveal({ animated: false });
    });
  });
  return (
    <View class="w-full max-w-[1024px] flex-1 gap-8">
      <View class="flex-row items-center gap-9">
        <Text class="flex-1 font-dot text-4xl leading-[48px] font-black tracking-[0.02em] text-foreground">{copy.settings}</Text>
        <DotButton label={copy.back} glyph="arrowLeft" variant="quiet" onPress={props.onBack} />
      </View>
      <Scroll class="flex-1" fadingEdgeLength={24}>
        <View class="gap-10 pt-1 pb-12 pr-12">
          {[lookFailures()].map(() => <AppearanceSettings look={props.status.look} status={props.status} />)}
          <Section title={copy.equalizer}>
            {[lookFailures()].map(() => <GraphSettings look={props.status.look} />)}
            <View class="flex-row flex-wrap items-start gap-x-8 gap-y-6 border-t border-border pt-6">
              {[preampFailures()].map(() => <Toggle label={copy.autoPreamp} on={props.status.auto_preamp} onChange={setAutoPreamp} />)}
              <View class="max-w-[280px] gap-2">
                <Toggle label={copy.chainLock} on={props.status.chain_lock} onChange={setChainLock} />
                <Text class="text-xs leading-4 text-muted-foreground">{copy.chainLockHint}</Text>
              </View>
              {props.status.ab && <Toggle label={copy.abMatch} on={props.status.ab.match} onChange={(match) => setAb({ match })} />}
            </View>
          </Section>
          <PresetSettings status={props.status} />
          <SuggestionSettings status={props.status} />
          <View ref={(view) => (about = view)}>
            <Section title={copy.about}>
              <Updates />
            </Section>
          </View>
        </View>
      </Scroll>
    </View>
  );
}
