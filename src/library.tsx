import { computed, List, signal, Text, untracked, View } from "nsh";
import { Button } from "ely/ui";
import { Catalog, Session } from "refect-native";
import { copy } from "./copy";
import { DotButton, DotIcon, DotIconButton } from "./icons";
import { css } from "./look";
import { DottedLoader } from "./pixel";
import { Search } from "./search";
import { clear, command, download, message, reject } from "./session";
import type { Listed, Status } from "./session";
import { dismissSuggestion, refreshSuggestions, suggestionBusy, suggestionData, suggestionError, useSuggestion } from "./suggestions";
import type { Suggestion } from "./suggestions";

const CATALOG = "catalog";
const PAGE = 100;

interface Offer {
  name: string;
  installed: boolean;
  /** The installed community entry. */
  community?: Listed;
  /** The catalog's id; bundled presets have none. */
  id?: string;
  creator?: string;
  details?: string;
}

type BundledEntry = { name: string; group_key: "autoeq" | "listening" };

type Row = { key: string; title: string; count?: string; tint: keyof Status["appearance"]["colors"] } | { key: string; offer: Offer };

type Found = { total: number; profiles: { id: string; name: string; creator: string; details: string }[] };

const loading = signal(false);
/** How often the community catalog was read; 0 before the first time. */
const loads = signal(0);
const failed = signal(false);
const busy = signal<string[]>([]);
const bundledCatalog = signal<BundledEntry[] | null>(null);

async function loadBundled() {
  try {
    const answer = JSON.parse(await Session.ask(JSON.stringify({ cmd: "catalog" })));
    if (answer.ok && Array.isArray(answer.data?.presets)) {
      bundledCatalog.set(answer.data.presets.map((p: { name: string; group_key: "autoeq" | "listening" }) => ({ name: p.name, group_key: p.group_key })));
    }
  } catch {
    // Fall back to Catalog.bundled() when catalog command is unavailable.
  }
}

async function load() {
  if (untracked(loading)) return;
  clear(CATALOG);
  loading.set(true);
  failed.set(false);
  try {
    const warning = await Catalog.load();
    if (warning) reject(CATALOG, warning);
    loads.set(untracked(loads) + 1);
    void refreshSuggestions();
  } catch (error) {
    failed.set(true);
    reject(CATALOG, message(error));
  }
  loading.set(false);
}

async function install({ name, id }: Offer) {
  const key = id ?? name;
  if (untracked(busy).includes(key)) return;
  busy.set([...untracked(busy), key]);
  await (id === undefined ? command(`install-${name}`, { cmd: "install", name }) : download(id));
  busy.set(untracked(busy).filter((other) => other !== key));
}

function OfferRow(props: { offer: Offer }) {
  const installing = () => busy().includes(props.offer.id ?? props.offer.name);
  const change = () => {
    const { offer } = props;
    if (!offer.installed) install(offer);
    else if (offer.community) command(`remove-community-${offer.community.file ?? offer.community.name}`, { cmd: "remove-community", name: offer.community.name, file: offer.community.file, catalog_id: offer.community.catalog_id });
    else command(`uninstall-${offer.name}`, { cmd: "uninstall", name: offer.name });
  };
  const name = props.offer.name.toLowerCase();
  const meta = [props.offer.creator, props.offer.details].filter((text) => text && text.trim() !== "" && !name.includes(text.trim().toLowerCase())).join(" · ");
  return (
    <View class="group h-14 flex-row items-center gap-4">
      <View class="flex-1 min-w-0 gap-0.5">
        <View class="flex-row items-center gap-2 min-w-0">
          <Text class={`shrink min-w-0 truncate text-base ${props.offer.installed ? "font-medium text-accent opacity-75 group-hover:opacity-100" : "text-foreground opacity-80 group-hover:opacity-100"}`}>{props.offer.name}</Text>
          {props.offer.installed && <DotIcon glyph="check" small class="text-accent opacity-75 group-hover:opacity-100" />}
        </View>
        {meta !== "" && <Text class="text-xs text-muted-foreground truncate">{meta}</Text>}
      </View>
      <View class={`shrink-0 flex-row items-center gap-2 ${installing() ? "" : "opacity-70 group-hover:opacity-100 group-focus-within:opacity-100"}`}>
        {installing() && <DottedLoader count={3} class="text-accent" />}
        <Button
          label={installing() ? copy.installing : props.offer.installed ? copy.remove : copy.install}
          accessibilityLabel={(props.offer.installed ? copy.removeNamed : copy.installNamed)(props.offer.name)}
          variant="link"
          size="small"
          disabled={installing()}
          onPress={change}
        />
      </View>
    </View>
  );
}

function groupName(key: string) {
  switch (key) {
    case "saved": return copy.saved;
    case "autoeq": return copy.autoeq;
    case "listening": return copy.listening;
    case "community": return copy.community;
    default: return "";
  }
}

function SuggestionRow(props: { item: Suggestion; output: string; outputLabel: string; first: boolean }) {
  const item = () => props.item;
  const busy = () => suggestionBusy() === props.item.id;
  const title = () => (item().kind === "setting" ? copy.autoPreamp : item().name);
  const reason = () => (item().kind === "device" ? copy.suggestReasonMatches : item().kind === "taste" ? copy.suggestReasonTaste : copy.suggestAutoPreampDetail);
  const meta = () => {
    if (item().kind === "setting") return "";
    const source = item().creator || groupName(item().group_key);
    const parts = [source, item().details].filter((text) => text && text.trim() !== "" && !item().name.toLowerCase().includes(text.trim().toLowerCase()));
    return [...new Set(parts)].join(" · ");
  };
  const action = () => (item().kind === "setting" ? copy.suggestEnable : item().installed ? copy.suggestUse : copy.suggestInstallUse);
  const detail = () => {
    if (item().kind === "setting") return reason();
    return meta();
  };
  return (
    <View class={`group flex-row items-center gap-4 px-4 py-3 transition duration-100 ease-out hover:bg-muted ${props.first ? "" : "border-t border-border"}`}>
      <View class="min-w-0 flex-1 gap-1">
        <View class="flex-row items-center gap-2 min-w-0">
          <Text class="truncate text-base font-semibold leading-5 text-foreground">{title()}</Text>
          {item().kind === "device" && (
            <View class="shrink-0 rounded-full border border-border px-2 py-0.5">
              <Text class="text-[10px] font-medium uppercase tracking-wide text-accent">{copy.suggestReasonMatches}</Text>
            </View>
          )}
          {item().kind === "taste" && (
            <View class="shrink-0 rounded-full border border-border px-2 py-0.5">
              <Text class="text-[10px] font-medium uppercase tracking-wide text-muted-foreground">{copy.suggestReasonTaste}</Text>
            </View>
          )}
        </View>
        <Text class="truncate text-xs leading-4 text-muted-foreground">{detail()}</Text>
      </View>
      {busy() ? (
        <View class="w-24 items-center"><DottedLoader count={3} class="text-accent" /></View>
      ) : (
        <View class="shrink-0 flex-row items-center gap-2">
          <Button
            label={action()}
            accessibilityLabel={item().kind === "setting" ? copy.autoPreamp : `${action()} ${item().name}`}
            variant={item().kind === "setting" ? "outline" : "accent"}
            size="small"
            onPress={() => void useSuggestion(item(), props.output)}
          />
          {item().kind !== "setting" && props.output !== "" && (
            <Button
              label={copy.suggestAlways}
              accessibilityLabel={copy.suggestAlwaysLabel(props.outputLabel)}
              variant="outline"
              size="small"
              onPress={() => void useSuggestion(item(), props.output, true)}
            />
          )}
          <DotIconButton glyph="close" label={copy.suggestDismiss} small onPress={() => void dismissSuggestion(item().id)} />
        </View>
      )}
    </View>
  );
}

function SuggestionPanel(props: { status: Status; query: string }) {
  const items = () => {
    if (!props.status.suggestions || props.query.trim() !== "") return [];
    const data = suggestionData();
    return data?.enabled ? data.items : [];
  };
  const label = () => suggestionData()?.output.label || props.status.output_label;
  return (
    <View>
      {[items()].map((list) => (
        list.length === 0 ? null : (
          <View class="overflow-hidden rounded-md border border-border bg-card">
            <View class="flex-row items-center gap-3 border-b border-border bg-muted px-4 py-3">
              <View class="size-2 shrink-0 rounded-full bg-accent" />
              <View class="min-w-0 flex-1 flex-row items-center gap-2">
                <Text class="text-sm font-semibold leading-5 text-foreground">{copy.suggestedTitle}</Text>
              </View>
              <View class="shrink-0 max-w-[240px] rounded-full border border-border bg-card px-2.5 py-0.5">
                <Text class="truncate text-[11px] font-medium text-muted-foreground">{label()}</Text>
              </View>
            </View>
            <View class="gap-0">
              {list.map((item, index) => (
                <SuggestionRow item={item} output={suggestionData()?.output.name ?? props.status.output} outputLabel={label()} first={index === 0} />
              ))}
            </View>
          </View>
        )
      ))}
      {[suggestionError()].map((error) => (error === "" ? null : <Text role="alert" class="pt-2 text-xs text-destructive">{error}</Text>))}
    </View>
  );
}

/** Every preset there is to install: the bundled ones, then the community's. */
export function Library(props: { status: Status; onBack: () => void }) {
  const query = signal("");
  const limit = signal(PAGE);
  const bundled = Catalog.bundled();
  if (untracked(loads) === 0) load();
  if (untracked(bundledCatalog) === null) void loadBundled();
  void refreshSuggestions();

  const found = computed<Found>(() => (loads() === 0 ? { total: 0, profiles: [] } : JSON.parse(Catalog.search(query(), limit()))));
  const rows = computed<Row[]>(() => {
    const autoeqInstalled = new Set(props.status.library.filter((preset) => preset.group_key === "autoeq").map((preset) => preset.name));
    const listeningInstalled = new Set(props.status.library.filter((preset) => preset.group_key === "listening").map((preset) => preset.name));
    const community = new Map([...props.status.library].filter((preset) => preset.group_key === "community").reverse().map((preset) => [preset.catalog_id, preset]));
    const wanted = query().trim().toLowerCase();
    const entries = bundledCatalog() ?? bundled.map((name) => ({ name, group_key: "autoeq" as const }));
    const autoeq = entries
      .filter((entry) => entry.group_key === "autoeq" && entry.name.toLowerCase().includes(wanted))
      .map(({ name }) => ({ key: `autoeq:${name}`, offer: { name, installed: autoeqInstalled.has(name) } }));
    const listening = entries
      .filter((entry) => entry.group_key === "listening" && entry.name.toLowerCase().includes(wanted))
      .map(({ name }) => ({ key: `listening:${name}`, offer: { name, installed: listeningInstalled.has(name) } }));
    const others = found().profiles.map(({ id, name, creator, details }) => ({ key: id, offer: { id, name, installed: community.has(id), community: community.get(id), creator, details } }));
    return [
      ...(autoeq.length ? [{ key: "autoeq", title: copy.autoeq, count: copy.installedCount(autoeqInstalled.size), tint: "accent" as const }, ...autoeq] : []),
      ...(listening.length ? [{ key: "listening", title: copy.listening, count: copy.installedCount(listeningInstalled.size), tint: "ok" as const }, ...listening] : []),
      ...(others.length ? [{ key: "community", title: copy.community, tint: "warn" as const }, ...others] : []),
    ];
  });
  const search = (text: string) => {
    query.set(text);
    limit.set(PAGE);
  };
  const more = computed(() => limit() < found().total);
  return (
    <View class="flex-1 gap-6 w-full max-w-[680px] mx-auto">
      <View class="flex-row items-center gap-6">
        <Text class="flex-1 font-dot text-4xl leading-[48px] font-black tracking-[0.02em] text-foreground">{copy.library}</Text>
        <DotButton label={copy.back} glyph="arrowLeft" variant="quiet" onPress={props.onBack} />
      </View>
      <Search large label={copy.searchLibrary} value={query()} onChange={search} onEscape={props.onBack} />
      <SuggestionPanel status={props.status} query={query()} />
      <View class="flex-1">
        <List
          class="flex-1"
          fadingEdgeLength={24}
          each={rows()}
          keyExtractor={(row) => row.key}
          empty={<Text class="py-16 text-center text-sm text-muted-foreground">{loading() ? "" : copy.noMatches}</Text>}
          footer={
            <View class="py-6 items-center gap-2">
              {loading() && (
                <View class="flex-row items-center gap-2 text-muted-foreground">
                  <DottedLoader count={4} />
                  <Text class="text-sm text-muted-foreground">{copy.catalogLoading}</Text>
                </View>
              )}
              {more() && <Button label={copy.loadMore} variant="outline" size="small" onPress={() => limit.set(untracked(limit) + PAGE)} />}
              {failed() && <Button label={copy.retry} variant="outline" size="small" onPress={load} />}
            </View>
          }
        >
          {(row) => {
            const shown = computed(() => row());
            return (
              <View>
                {[shown()].map((now) =>
                  "title" in now ? (
                    <View class="pt-5 pb-2 flex-row items-baseline gap-3">
                      <Text class="text-sm font-medium" style={{ color: css(props.status.appearance.colors[now.tint]) }}>{now.title}</Text>
                      {now.count && <Text class="text-sm text-muted-foreground tabular-nums">{now.count}</Text>}
                    </View>
                  ) : (
                    <OfferRow offer={now.offer} />
                  ),
                )}
              </View>
            );
          }}
        </List>
      </View>
    </View>
  );
}
