import { batch, Canvas, cleanup, computed, createAnimatedValue, effect, reduceMotion, signal, token, untracked, View } from "nsh";
import type { AnimatedValue } from "nsh";
import { Equalizer, Session } from "refect-native";
import { copy, KINDS } from "./copy";
import { shown as windowShown } from "./window";
import { shortHertz, signed } from "./format";
import { editBand, editing, opened, previewed, rate, status } from "./session";
import type { Band } from "./session";

const POINTS = 160;
const RANGE = 24;
const BARS = 24;
const BANDS = 10;
const REACH = 26;
const FRAME = 16;
/** Filters without a gain; their points stay on the zero line. */
const GAINLESS = ["lo-pass", "hi-pass", "bandpass", "notch", "allpass"];
const TICKS = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];

function freqAt(share: number) {
  return 20 * 1000 ** share;
}

/** How far a band's halo grows while its range is at its loudest. */
const HALO = 22;
const FADE = 180;

/** Springs to `to`, sooner for the lows than for the highs (`share` 0 to 1), so a change runs along the curve. */
function flow(value: AnimatedValue, to: number, share: number) {
  if (reduceMotion()) return value.set(to);
  const stiffness = 320 - 210 * share;
  value.spring(to, { stiffness, damping: 1.5 * Math.sqrt(stiffness) });
}

const fade = (value: AnimatedValue, to: number) => (reduceMotion() ? value.set(to) : void value.timing(to, { duration: FADE }));

const shareOf = (freq: number) => Math.log(freq / 20) / Math.log(1000);
const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));
/** The engine's bars divide the chart's 20 Hz to 20 kHz log axis into equal bands. */
const barNear = (freq: number) => clamp(Math.floor(shareOf(freq) * BARS), 0, BARS - 1);
/** A theme colour at another alpha, as canvas writes it. */
function withAlpha(color: string, alpha: number) {
  const hex = color.replace("#", "");
  if (!/^[0-9a-f]{6}([0-9a-f]{2})?$/i.test(hex)) return color;
  const [r, g, b] = [hex.slice(0, 2), hex.slice(2, 4), hex.slice(4, 6)].map((part) => parseInt(part, 16));
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}
/** Where a gain sits, from 0 at the top to 1 at the bottom. */
const depthOf = (db: number) => (1 - clamp(db, -RANGE, RANGE) / RANGE) / 2;

const gainOf = (band: Band) => (GAINLESS.includes(band.kind_key) ? 0 : band.gain);

/** The response over the live spectrum; its points are the bands. */
export function Curve(props: { selected: number; onSelect: (index: number) => void; onReset?: () => void }) {
  const depths = Array.from({ length: POINTS }, () => createAnimatedValue(0.5));
  /** Nothing sounds above half the sample rate, so the curve ends there. */
  const end = () => Math.min(1, shareOf(rate() / 2));
  const bars = Array.from({ length: BARS }, () => createAnimatedValue(0));
  const peaks = Array.from({ length: BARS }, () => createAnimatedValue(0));
  const peakHeld = bars.map(() => 0);
  const size = signal({ width: 1, height: 1 });
  const look = () => status()?.look;
  const bands = () => (status()?.preset.bands ?? []).filter((band) => band.kind_key !== "off");
  /** A press on the preset open then: where it went down and is now, the bands it can take, and the one it holds with the place that one was seen at. */
  type Press = {
    opened: number | undefined;
    bands: Band[];
    x: number;
    y: number;
    now: { x: number; y: number };
    lifted: boolean;
    held: { band: Band; from: { x: number; y: number } } | null;
    across: boolean;
    along: boolean;
  };
  let press: Press | null = null;

  const spots = Array.from({ length: BANDS }, (_, i) => ({ x: createAnimatedValue((i + 0.5) / BANDS), y: createAnimatedValue(0.5) }));
  /** How far the curve of the preset under the pointer is from this one, and how much of it shows. */
  const apart = Array.from({ length: POINTS }, () => createAnimatedValue(0));
  const ghost = createAnimatedValue(0);
  const solid = createAnimatedValue(1);
  const lively = createAnimatedValue(1);

  const freqs = computed(() => depths.map((_, i) => freqAt((i / (POINTS - 1)) * end())));

  function depthsOf(shape: Band[]) {
    const values = shape.flatMap((b) => [b.freq, b.gain, b.q, KINDS.findIndex((kind) => kind.key === b.kind_key)]);
    return Equalizer.response(0, values, freqs(), rate()).map(depthOf);
  }

  /** What the curve is drawn from; other changes of the status leave its motion alone. */
  const shape = computed(() => JSON.stringify(status() && { bypass: status()!.bypass, bands: status()!.preset.bands }));
  const now = computed(() => JSON.parse(shape()) as { bypass: boolean; bands: Band[] } | null);
  /** Where the curve is heading. */
  const goal = computed(() => now() && (now()!.bypass ? depths.map(() => 0.5) : depthsOf(now()!.bands)));
  // Under the user's hand it follows at once.
  const move = (value: AnimatedValue, to: number, share: number) => (untracked(editing) ? value.set(to) : flow(value, to, share));

  function moveSpot(band: Band, i: number) {
    const share = shareOf(band.freq);
    move(spots[i].x, share, share);
    move(spots[i].y, depthOf(gainOf(band)), share);
  }

  effect(() => {
    const to = goal();
    if (!to) return;
    depths.forEach((depth, i) => move(depth, to[i], i / (POINTS - 1)));
    now()!.bands.forEach(moveSpot);
    fade(lively, now()!.bypass ? 0.35 : 1);
  });

  // The preview parts from the curve as it is drawn, and folds back onto it.
  effect(() => {
    const [to, bands] = [goal(), previewed()];
    if (!to) return;
    fade(solid, bands ? 0.25 : 1);
    fade(ghost, bands ? 1 : 0);
    const aim = bands ? depthsOf(bands) : to;
    apart.forEach((value, i) => move(value, aim[i] - to[i], i / (POINTS - 1)));
  });

  const shown = bars.map(() => 0);
  const metered = computed(() => look()?.show_spectrum === true);
  effect(() => {
    if (!metered() || !windowShown()) return;
    const meter = setInterval(() => {
      const levels = Session.spectrum();
      const trackPeaks = untracked(() => look()?.viz) === "peaks";
      batch(() => {
        bars.forEach((bar, i) => {
          const level = levels[i] ?? 0;
          if (level !== shown[i]) {
            shown[i] = level;
            if (untracked(reduceMotion)) bar.set(level);
            else bar.timing(level, { duration: FRAME });
          }
          if (trackPeaks) {
            const held = peakHeld[i];
            const next = level >= held ? level : Math.max(0, held - 0.02);
            if (next !== held) {
              peakHeld[i] = next;
              peaks[i].set(next);
            }
          }
        });
      });
    }, FRAME);
    cleanup(() => clearInterval(meter));
  });

  /** Stops the points to see where they are drawn and takes the nearest; the others go on. */
  async function grab(x: number, y: number) {
    letGo();
    const mine: Press = (press = { opened: opened(), bands: untracked(bands), x, y, now: { x, y }, lifted: false, held: null, across: false, along: false });
    const seen = await Promise.all(spots.map((spot) => Promise.all([spot.x.stop(), spot.y.stop()])));
    const { width, height } = untracked(size);
    const near = mine.bands
      .map((band) => ({ band, from: { x: seen[band.index - 1][0].value, y: seen[band.index - 1][1].value } }))
      .map((point) => ({ ...point, away: Math.hypot(point.from.x * width - x, point.from.y * height - y) }))
      .sort((a, b) => a.away - b.away)[0];
    const current = press === mine && opened() === mine.opened;
    if (current && near && near.away <= REACH) mine.held = near;
    untracked(now)?.bands.forEach((band, i) => i + 1 !== press?.held?.band.index && moveSpot(band, i));
    if (!current) return;
    if (near) props.onSelect(near.band.index);
    drag(mine.now.x, mine.now.y);
    if (mine.lifted) letGo();
  }

  /** Moves the held band as far as the pointer went; a direction not taken stays as it was. */
  function drag(x: number, y: number) {
    if (!press) return;
    if (opened() !== press.opened) return letGo();
    press.now = { x, y };
    if (!press.held) return;
    const { band, from } = press.held;
    press.across ||= x !== press.x;
    press.along ||= y !== press.y && !GAINLESS.includes(band.kind_key);
    const freq = Math.round(freqAt(clamp(from.x + (x - press.x) / size().width, 0, 1)));
    const gain = Math.round((1 - 2 * clamp(from.y + (y - press.y) / size().height, 0, 1)) * RANGE * 10) / 10;
    if (press.across || press.along) editBand(band.index, { ...(press.across && { freq }), ...(press.along && { gain }) });
  }

  /** Ends the press; the point it held goes to its place. */
  function letGo() {
    const index = press?.held?.band.index;
    press = null;
    if (index) moveSpot(untracked(now)!.bands[index - 1], index - 1);
  }

  /** A press let go before its point was found still counts. */
  function release() {
    if (press?.held) letGo();
    else if (press) press.lifted = true;
  }

  return (
    <View class="flex-1 min-w-0 gap-3 rounded-xl border border-border bg-card p-4">
      <View
        testID="curve"
        class="flex-1"
        accessibilityLabel={copy.curve}
        onLayout={(e) => size.set(e.bounds.size)}
        onStartShouldSetResponder={() => true}
        onResponderGrant={(e) => void grab(e.locationX, e.locationY)}
        onResponderMove={(e) => drag(e.locationX, e.locationY)}
        onResponderRelease={release}
        onResponderTerminate={letGo}
        onPress={(e) => {
          if (e.clickCount === 2 && props.onReset) props.onReset();
        }}
      >
        <Canvas
          class="absolute inset-0"
          draw={(cx, { width, height }) => {
            const step = width / BARS;
            /** Each bar measures one equal log-frequency band; its centre sits half a band in. */
            const bandX = (i: number) => (i + 0.5) * step;
            const edge = 3;
            const barLeft = (i: number) => i * step + edge;
            const barWidth = Math.max(1, step - edge * 2);
            const accent = token("accent");
            const viz = look()?.viz;
            if (metered() && viz === "dots") {
              const rows = 12;
              const pitchY = height / rows;
              const dot = Math.max(2, Math.min(3.4, Math.min(step * 0.3, pitchY * 0.42)));
              cx.fillStyle = token("muted-foreground");
              cx.globalAlpha = 0.11;
              for (let i = 0; i < BARS; i++) {
                const x = bandX(i);
                for (let row = 0; row < rows; row++) {
                  const y = height - (row + 0.5) * pitchY;
                  cx.fillRect(x - dot / 2, y - dot / 2, dot, dot);
                }
              }
              cx.fillStyle = accent;
              bars.forEach((bar, i) => {
                const x = bandX(i);
                for (let row = 0; row < rows; row++) {
                  const y = height - (row + 0.5) * pitchY;
                  cx.globalAlpha = bar.interpolate({ inputRange: [row / rows, (row + 1) / rows], outputRange: [0, 0.56], extrapolate: "clamp" });
                  cx.fillRect(x - dot / 2, y - dot / 2, dot, dot);
                }
              });
              cx.globalAlpha = 1;
            } else if (metered() && viz === "line") {
              cx.strokeStyle = withAlpha(accent, 0.62);
              cx.lineWidth = 1.5;
              cx.lineJoin = "round";
              cx.beginPath();
              cx.moveTo(0, bars[0].mul(-height).add(height));
              bars.forEach((bar, i) => cx.lineTo(bandX(i), bar.mul(-height).add(height)));
              cx.lineTo(width, bars[BARS - 1].mul(-height).add(height));
              cx.stroke();
            } else if (metered() && viz === "blocks") {
              const rows = 8;
              const gap = 2;
              const blockW = Math.max(3, step - 5);
              const blockH = Math.max(2, height / rows - gap);
              const blockX = (i: number) => i * step + (step - blockW) / 2;
              cx.fillStyle = token("muted-foreground");
              cx.globalAlpha = 0.065;
              for (let i = 0; i < BARS; i++) {
                const x = blockX(i);
                for (let r = 0; r < rows; r++) cx.fillRect(x, height - (r + 1) * (height / rows) + gap / 2, blockW, blockH);
              }
              // One soft vertical gradient, brightest toward the peaks, so the curve stays dominant.
              const glow = cx.createLinearGradient(0, height, 0, 0);
              glow.addColorStop(0, withAlpha(accent, 0.12));
              glow.addColorStop(1, withAlpha(accent, 0.38));
              cx.fillStyle = glow;
              for (let i = 0; i < BARS; i++) {
                const bar = bars[i];
                const x = blockX(i);
                for (let r = 0; r < rows; r++) {
                  cx.globalAlpha = bar.interpolate({ inputRange: [r / rows, (r + 1) / rows], outputRange: [0, 1], extrapolate: "clamp" });
                  cx.fillRect(x, height - (r + 1) * (height / rows) + gap / 2, blockW, blockH);
                }
              }
              cx.globalAlpha = 1;
            } else if (metered() && viz === "peaks") {
              cx.fillStyle = token("foreground");
              cx.globalAlpha = 0.14;
              bars.forEach((bar, i) => cx.fillRect(barLeft(i), bar.mul(-height).add(height), barWidth, bar.mul(height)));
              cx.fillStyle = accent;
              peaks.forEach((peak, i) => {
                cx.globalAlpha = peak.interpolate({ inputRange: [0.01, 0.05], outputRange: [0, 0.78], extrapolate: "clamp" });
                cx.fillRect(barLeft(i), peak.mul(-height).add(height - 1), barWidth, 2);
              });
              cx.globalAlpha = 1;
            } else if (metered() && viz === "ribbon") {
              const half = height * 0.42;
              cx.beginPath();
              cx.moveTo(0, bars[0].mul(-half).add(height / 2));
              bars.forEach((bar, i) => cx.lineTo(bandX(i), bar.mul(-half).add(height / 2)));
              cx.lineTo(width, bars[BARS - 1].mul(-half).add(height / 2));
              cx.lineTo(width, bars[BARS - 1].mul(half).add(height / 2));
              for (let i = BARS - 1; i >= 0; i--) cx.lineTo(bandX(i), bars[i].mul(half).add(height / 2));
              cx.lineTo(0, bars[0].mul(half).add(height / 2));
              cx.closePath();
              cx.fillStyle = accent;
              cx.globalAlpha = 0.09;
              cx.fill();
              cx.globalAlpha = 0.42;
              cx.strokeStyle = accent;
              cx.lineWidth = 1.25;
              cx.lineJoin = "round";
              cx.stroke();
              cx.globalAlpha = 1;
            } else if (metered()) {
              const mirror = viz === "mirror";
              if (mirror) {
                const glow = cx.createLinearGradient(0, 0, 0, height);
                glow.addColorStop(0, withAlpha(accent, 0.32));
                glow.addColorStop(0.5, withAlpha(accent, 0.07));
                glow.addColorStop(1, withAlpha(accent, 0.32));
                cx.fillStyle = glow;
              } else {
                const glow = cx.createLinearGradient(0, height, 0, 0);
                glow.addColorStop(0, withAlpha(accent, 0.10));
                glow.addColorStop(1, withAlpha(accent, 0.40));
                cx.fillStyle = glow;
              }
              const [foot, share] = mirror ? [height / 2, height / 2] : [height, height];
              bars.forEach((bar, i) => cx.fillRect(barLeft(i), bar.mul(-share).add(foot), barWidth, bar.mul(height)));
            }
            cx.fillStyle = token("border");
            cx.fillRect(0, height / 2, width, 1);
            if (look()?.show_grid) {
              TICKS.slice(1, -1).forEach((freq) => cx.fillRect(shareOf(freq) * width, 0, 1, height));
              [-RANGE / 2, RANGE / 2].forEach((db) => cx.fillRect(0, depthOf(db) * height, width, 1));
            }
            const preamp = status()?.preset.preamp ?? 0;
            if (look()?.show_preamp && !status()?.bypass && preamp !== 0) {
              cx.fillStyle = token("accent");
              cx.fillRect(0, depthOf(preamp) * height, width, 1);
            }
            if (look()?.fill_curve) {
              cx.beginPath();
              cx.moveTo(0, height / 2);
              depths.forEach((depth, i) => cx.lineTo((i / (POINTS - 1)) * end() * width, depth.mul(height)));
              cx.lineTo(end() * width, height / 2);
              cx.closePath();
              cx.globalAlpha = solid.mul(0.08);
              cx.fillStyle = token("foreground");
              cx.fill();
            }
            cx.globalAlpha = solid;
            cx.strokeStyle = token(status()?.bypass ? "muted-foreground" : "foreground");
            cx.lineWidth = 3;
            cx.lineJoin = "round";
            cx.beginPath();
            depths.forEach((depth, i) => cx.lineTo((i / (POINTS - 1)) * end() * width, depth.mul(height)));
            cx.stroke();
            cx.globalAlpha = ghost;
            cx.strokeStyle = token("accent");
            cx.beginPath();
            apart.forEach((away, i) => cx.lineTo((i / (POINTS - 1)) * end() * width, depths[i].add(away).mul(height)));
            cx.stroke();
          }}
        />
        <Canvas
          class="absolute inset-0"
          draw={(cx, { width, height }) => {
            for (const band of bands()) {
              const spot = spots[band.index - 1];
              const [x, y] = [spot.x.mul(width), spot.y.mul(height)];
              const chosen = band.index === props.selected;
              if (metered()) {
                cx.globalAlpha = lively.mul(solid).mul(0.12);
                cx.beginPath();
                cx.arc(x, y, bars[barNear(band.freq)].mul(HALO).add(6), 0, Math.PI * 2);
                cx.fillStyle = token("foreground");
                cx.fill();
              }
              cx.globalAlpha = lively.mul(solid);
              cx.beginPath();
              cx.arc(x, y, chosen ? 9 : 6, 0, Math.PI * 2);
              cx.fillStyle = token(chosen ? "accent" : "background");
              cx.fill();
              cx.lineWidth = 2;
              cx.strokeStyle = token(chosen ? "background" : "foreground");
              cx.stroke();
            }
            cx.globalAlpha = 1;
            cx.fillStyle = token("muted-foreground");
            cx.font = `12px ${token("font-sans")}`;
            cx.textBaseline = "top";
            cx.fillText(`+${RANGE}`, 0, 0);
          }}
        />
        <Canvas
          class="absolute inset-0"
          style={{ pointerEvents: "none" }}
          draw={(cx, { width, height }) => {
            const band = (status()?.preset.bands ?? []).find((b) => b.index === props.selected);
            if (!band) return;
            const x = shareOf(band.freq) * width;
            const y = depthOf(gainOf(band)) * height;
            const text = `${band.index} · ${shortHertz(band.freq)} · ${signed(gainOf(band))} dB · Q ${band.q.toFixed(2)}`;
            cx.font = `11px ${token("font-mono")}`;
            const boxW = cx.measureText(text).width + 16;
            const boxH = 22;
            const left = Math.min(Math.max(4, x - boxW / 2), Math.max(4, width - boxW - 4));
            const top = y - 34 < 4 ? y + 16 : y - 34;
            cx.fillStyle = token("popover");
            cx.strokeStyle = token("border");
            cx.lineWidth = 1;
            cx.beginPath();
            cx.roundRect(left, top, boxW, boxH, 4);
            cx.fill();
            cx.stroke();
            cx.fillStyle = token("foreground");
            cx.textAlign = "left";
            cx.textBaseline = "middle";
            cx.fillText(text, left + 8, top + boxH / 2);
            cx.textBaseline = "top";
          }}
        />
      </View>
      <Canvas
        class="h-4"
        draw={(cx, { width }) => {
          cx.fillStyle = token("muted-foreground");
          cx.font = `12px ${token("font-sans")}`;
          cx.textBaseline = "top";
          TICKS.forEach((freq, i) => {
            cx.textAlign = i === 0 ? "left" : i === TICKS.length - 1 ? "right" : "center";
            cx.fillText(shortHertz(freq), shareOf(freq) * width, 0);
          });
        }}
      />
    </View>
  );
}
