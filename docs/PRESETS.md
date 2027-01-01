---
layout: default
title: Presets
---

# Presets

Presets are parametric equalizer settings: one preamp value and up to 10 editable filter bands in the current desktop editor. A preset can correct measured headphone response, tune a particular output, or apply a subjective tonal preference. Keep those purposes clear in the name and description so listeners know what the values mean.

## Browse and install

The **Preset library** lists bundled `AutoEQ` and `Listening` presets. Choose **Install** to add a preset to the sidebar. **Remove** removes a bundled preset from the installed list while keeping it available in the library. `My presets` holds saved and imported presets.

The app also includes a downloadable OPRA community catalog containing **12,594 headphone and in-ear EQ profiles across 6,230 products**. Opening the library fetches the searchable index; choosing **Install** downloads that profile under `Community` with `"source": "community"` and a `catalog_id` linking it to the catalog record, separate from `My presets`.

The library shows how many bundled presets are installed. Community results load in batches of 100; choose **Show 100 more** at the bottom of the list to load the next batch, or search by product, brand, creator, or measurement details. Installed community presets can be removed from the same row.

OPRA data is licensed under CC BY-SA 4.0. The catalog source and generator are in [`catalog/opra/`](https://github.com/wixisse/refect/tree/main/catalog/opra) and [`scripts/import_opra.py`](https://github.com/wixisse/refect/blob/main/scripts/import_opra.py).

## Suggested profiles

The top of the Library can show a **Suggested for this output** panel. It ranks two kinds of ideas:

- **Output matches** — the name and detail your system reports for the current output (for example `Sony WH-1000XM5` or `Sennheiser HD 650`) are matched against bundled, installed and cached OPRA profiles. Speaker and display outputs skip headphone corrections.
- **Taste matches** — saved presets in `My presets`, plus unsaved edits to the open preset, form a tone-shape target. Installed and bundled presets closest to that shape are suggested as alternatives.

A profile can be opened with **Use** (or **Install & use** for an uninstalled catalog or bundled profile), or linked with **Always** so that output opens it automatically. **Dismiss** hides an item; restore dismissed items or switch suggestions off under **Settings → Suggestions**. When the current curve peaks above 0 dB with auto preamp off, a small suggestion offers to enable **Auto preamp**.

All matching happens locally; no audio or usage data leaves the device. Dismissed ids live in `suggestions.json` in the config directory.

## Create a preset

Open **New preset** from the sidebar. The form provides a name field and three starting points, with the full editor already open:

1. Choose **Start flat**, **Copy current**, or **Import file**.
2. Enter a clear name, such as `HD 600 · soft bass lift` or `Jazz · warm and relaxed`.
3. Edit the response curve, faders, filter knobs, and optional spatial audio settings if needed.
4. Save the preset. It is written to the `presets/` folder in your config directory and becomes active.

Keep measured headphone corrections distinct from subjective listening presets by naming the model and source when known.

### Editing bands

Each band has a filter type, center frequency, gain, and Q. Drag band points on the response curve to adjust frequency and gain, use the faders for band gains and the preamp knob for preamp, or set exact values with the band controls.

### Spatial audio

The **Spatial audio** row sits below the bands on the main equalizer page. Enable it and choose one of nine modes: **Crossfeed** (Linkwitz-style channel blend with fractional delay and high-end compensation; Delay 0.05–2.00 ms, Tone 200–6000 Hz), **Wide** (mid/side widening with a 12 dB/oct focus split; Focus 20–2000 Hz, Center 0–200%), **Room** (8-line Jot–Schroeder Hadamard feedback-delay reverb with input diffusion, early reflections, per-line damping and subtle modulation; Decay 20–400%, Damping 0–100%, Width 0–200%, Diffusion 0–200%), **3D** (decorrelated diffuse side bed, space-scaled reflections, air tilt, bright elevation layer and slow opposite-ear sway; Speed 0.02–1.50 Hz, Sway 0–200%, Air 0–200%, Elevation 0–200%, Depth 0–200%), **Binaural** (headphone HRTF-style interaural delay, head shadow, pinna air tilt, front-wall reflection and bass bypass; Angle 15–90°, Depth 0–200%, Air 0–200%), **Upmix** (grounded centre, widened side image, diffuse height layer and rear cross-reflections; Width, Height and Depth 0–200%), **Concert** (hall diffusion and late tail combined with height, rear reflections and a wide stage; Width, Height, Depth, Decay, Damping, Diffusion 0–200% and Space), **8D** (smooth Circle, Figure 8 and Spiral orbits with equal-power panning, interaural delay, head shadow, loudness compensation, an anchored bass split and subtle room; Rate 0.02–1.50 Hz, Depth 0–200%, Room mix 0–100%), and **Quad** (four points of sound spaced 90° apart turning around the listener, each about 3 dB quieter than the last, with equal-power panning, head shadow, shared interaural delay and the same Rate, Depth and Room mix). **Room**, **3D**, **Upmix** and **Concert** share **Studio**, **Small room**, **Big hall** and **Cathedral** sizes. Every mode shares **Amount 0–200%** (100% is the normal effect) and **Bass mono 0–800 Hz** (10 Hz steps; 0 turns it off), and every mode has a small flat live visualization in its header. Spatial audio runs after Dynamics, Bass and EQ/preamp, respects global bypass, and is controlled from the CLI with `refect-cli spatial on`, `spatial mode 8d`, `spatial 8d-pattern figure-8`, `spatial 8d-rate 0.25`, `spatial amount 65`, and `spatial bass 120`.

### Dynamics, Bass and Output

Below the bands, **Dynamics** shapes loudness with Clean, Night and Punch modes, an Amount control, a safety limiter and a live gain-reduction history. **Bass** adds a low shelf up to ±12 dB and folds bass below a crossover to mono, with a live low-frequency spectrum. **Output** adds balance, mono, channel swap, sub crossover/level and a limiter, with a segmented output headroom meter. Saving a preset can include this whole processing chain; presets with one carry a **CHAIN** badge, **chain lock** keeps the current processing while switching presets, and each output remembers its own chain.

Descriptions, authorship, and categories are not separate fields in saved Refect JSON. Community downloads retain creator attribution in the preset name and display creator and measurement details in the library.

## Edit and revert

Selecting a preset opens a working copy. Edits apply to the live audio immediately and are tracked per preset while you switch between presets. **Save changes** overwrites only the currently open preset in `My presets`; bundled `AutoEQ`, `Listening`, and `Community` originals are read-only, so choose **Revert** to discard unsaved edits or **Save copy** to save an edited copy into `My presets`.

To save a modified preset under a new name, choose **Save copy** or **New preset → Copy current**. Using a name that already exists in `My presets` overwrites that file without prompting. Saved presets in `My presets` can be deleted from their sidebar row (the delete button appears on hover or focus) after confirmation; installed `Community` presets can be removed directly from their sidebar row or in **Library** without deleting `My presets`. Exports write EasyEffects JSON.

In the sidebar, search filters presets by name or group. The options menu next to **Presets** has `Show` (`All`, `In use`, `My presets`, `Community`, `AutoEQ`, `Listening`), `Sort`, and `Rows` (`Compact` and `Detailed`) submenus.

## CLI workflow

```sh
refect-cli create "Desk speakers · gentle" --preamp -2 \
  --band 80,2.0,0.7,lo-shelf \
  --band 250,-1.0,1.0,bell \
  --band 8000,1.0,0.8,hi-shelf

refect-cli show "Desk speakers · gentle"
refect-cli preset "Desk speakers · gentle"
refect-cli export "Desk speakers · gentle" ./desk-speakers.json
```

Create commands accept repeated `--band freq,gain[,q[,kind]]`. A missing Q uses the default, and omitted bands are filled flat. See [CLI](CLI.html) for all commands.

## Import and export

Supported imports are Refect preset JSON, EasyEffects equalizer JSON, and AutoEQ `ParametricEQ.txt`. Use **Import file** in the New preset page or `refect-cli import`. Exports can target Refect JSON or EasyEffects-compatible JSON. See [JSON and file formats](JSON.html) for examples and conversion limits.

## Online sources and attribution

OPRA is a community-maintained headphone EQ database. Its generated database has product and EQ records, and its maintainers ask clients to use/cache their published data endpoint rather than repeatedly fetch individual GitHub records. Refect's mirror contains the exported profile files and a compact index; keep creator and source metadata with each profile. The UI shows creator and measurement/details next to the profile name.

If the online list does not load, choose **Retry**. Refect caches the catalog index at `$XDG_CACHE_HOME/refect/catalog-index.json` (`~/.cache/refect/catalog-index.json`) on Linux and macOS, or `%LOCALAPPDATA%\refect\catalog-index.json` on Windows, so previously cached names remain browsable offline. Installing any community profile requires a network connection, even if it was previously installed and removed.

Measured headphone correction is model-specific. The current OPRA data covers headphones and earphones; it is not a laptop speaker database. Laptop and room/speaker correction requires measurements for actual hardware and placement. Generic EQs should be labelled as listening-style preferences, not corrections. Jazz, vocal, bass and similar presets are subjective starting points, so Refect keeps them editable and easy to reset. A separate style pack can add those taste-based presets without mixing them with measured product corrections.
