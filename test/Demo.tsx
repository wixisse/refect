import "../Main";
import { actual } from "../src/session";

const LIGHT = { page: "#ffffffff", panel: "#fff8f8f8", panel_hi: "#ffefefef", border: "#24171717", text: "#ff171717", faint: "#ff828282", accent: "#ff006ae6", ink: "#fffcfdff", ok: "#ff0b751b", tint1: "#ff3d9be0", warn: "#ffb0973d", tint2: "#ffb03de0", err: "#ffc4252b" };

const FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const GAINS = [6, 4.5, 2, -1.5, -3, -1, 1.5, 3.5, 5, 2.5];

actual.set({
  engine: "running",
  error: null,
  underruns: 0,
  bypass: false,
  creating: false,
  library: [
    { index: 40, name: "Late Night", group_key: "saved", subjective: false, active: true, modified: true, file: "late-night.json", catalog_id: null, chain: true, revision: "0", preamp: -6 },
    { index: 41, name: "Desk Speakers", group_key: "saved", subjective: false, active: false, modified: false, file: "desk-speakers.json", catalog_id: null, chain: false, revision: "1", preamp: -2.5 },
    { index: 3, name: "Sennheiser HD 600", group_key: "autoeq", subjective: false, active: false, modified: false, file: null, catalog_id: null, chain: false, revision: "0", preamp: -6.1 },
    { index: 7, name: "Sony WH-1000XM4", group_key: "autoeq", subjective: false, active: false, modified: true, file: null, catalog_id: null, chain: false, revision: "0", preamp: -4.3 },
  ],
  preset: { name: "Late Night", opened: 3, current: 40, modified: true, preamp: -6, bands: FREQS.map((freq, i) => ({ index: i + 1, freq, gain: GAINS[i], q: 1.1, kind_key: "bell" })) },
  preset_list: { filter: "all", sort: "library", compact: true, shown: [40, 41, 3, 7], counts: [4, 2, 2, 0, 2, 0] },
  auto_output: true,
  auto_preamp: false,
  chain_lock: false,
  autoload: { a: "Late Night", b: "Desk Speakers" },
  linked: true,
  suggestions: true,
  output: "a",
  output_label: "Studio Monitors",
  look: { theme: "light", theme_pack: "vercel", accent: "amber", font: "sans", text_size: "default", user_scale: 1, corner: "default", app_style: "default", show_grid: true, show_preamp: true, fill_curve: true, show_spectrum: true, viz: "bars", sidebar_animation: true, sidebar_pinned: true, language: "system" },
  appearance: { dark: false, theme: "light", theme_pack: "vercel", theme_pack_name: "Vercel", font: "sans", app_style: "default", corner: "default", text_scale: 1, user_scale: 1, colors: LIGHT },
  outputs: [{ name: "a", label: "Studio Monitors", selected: true }, { name: "b", label: "Headphones", selected: false }],
  ab: null,
  spatial: {
    enabled: false, mode: "crossfeed", amount: 50, bass_cutoff: 120, space: "small-room",
    crossfeed_delay_ms: 0.3, crossfeed_tone_hz: 700, wide_focus_hz: 150, wide_center: 100,
    room_decay: 100, room_damping: 50, room_width: 100, room_diffusion: 100,
    three_d_rate_hz: 0.11, three_d_sway: 85, three_d_air: 50, three_d_elevation: 100, three_d_depth: 100,
    binaural_angle: 30, binaural_depth: 100, upmix_width: 100, upmix_height: 100, upmix_depth: 100,
    concert_width: 140, concert_height: 120, concert_depth: 120,
    orbit_pattern: "circle", eight_d_rate_hz: 0.125, eight_d_depth: 100, eight_d_room: 35,
  },
  dynamics: { enabled: false, mode: "clean", amount: 50, limiter: true },
  bass: { enabled: false, boost_db: 0, mono_below_hz: 0 },
  output_stage: { enabled: false, balance: 0, mono: false, swap: false, sub_cutoff_hz: 0, sub_gain_db: 0, limiter: true },
  apps: [{ id: 1, name: "Music", volume: 0.8, mute: false }, { id: 2, name: "Browser", volume: 0.45, mute: false }],
});
