# Refect Beta

This branch is the next beta line of Refect (`0.3.1-beta.1`). It installs beside stable Refect and keeps its own settings, presets, cache, lock and control channel.

## What is new in beta.1

- **Suggested for this output** — the Library suggests profiles that match the connected headphones or audio device by name, and profiles that are close to the listener's saved presets and edits. Matches can be installed or opened in one step, kept for that output, or dismissed. The suggestion card clearly marks device matches and taste matches, labels the output device, and uses proper action buttons. A small hint in the profile list also offers to turn on auto preamp when the current curve would peak above 0 dB. Everything is computed locally; turn suggestions off or restore dismissed ones under Settings → Suggestions.
- **Spatial audio** — the last row on the main equalizer screen, with a toggle and settings that appear when it is on. Every mode shares **Amount 0–200%** (100% is the full normal effect; up to 200% pushes extreme) and **Bass mono 0–800 Hz** (10 Hz steps; 0 turns it off), plus precise mode controls: **Crossfeed** (Linkwitz-style blend with fractional delay, 700 Hz tone, high-end compensation) adds **Delay 0.05–2.00 ms** and **Tone 200–6000 Hz**; **Wide** (mid/side widening with a 12 dB/oct focus split) adds **Focus 20–2000 Hz** (lows below it stay narrow) and **Center 0–200%**; **Room** (8-line Jot–Schroeder Hadamard feedback-delay network with input all-pass diffusion, early reflections, per-line damping, subtle modulation and **Studio**, **Small room**, **Big hall** and **Cathedral** sizes) adds **Decay 20–400%**, **Damping 0–100%** and **Width 0–200%**; **3D** (decorrelated diffuse side bed, space-scaled early reflections, air tilt, dry-side widening and slow opposite-ear sway while the centre stays solid; **Studio**, **Small room**, **Big hall** and **Cathedral** scale its reflection timing and depth) adds **Speed 0.02–1.50 Hz**, **Sway 0–200%** and **Air 0–200%**; **Binaural** (headphone HRTF-style rendering with interaural delay, head-shadow cross path, pinna air tilt, a 7.5 ms front-wall centre reflection and bass bypass that keeps the centre solid) adds **Angle 15–90°**, **Depth 0–200%** and **Air 0–200%**; **Upmix** (stereo-to-immersive stage with a grounded centre, widened side image, high-frequency height ambience through decorrelating all-pass chains, space-scaled rear cross reflections and **Studio**, **Small room**, **Big hall**, **Cathedral** sizes) adds **Width 0–200%**, **Height 0–200%** and **Depth 0–200%**. **Room** also adds **Diffusion 0–200%** (0 keeps transients sharp, 100 natural, 200 dense and smeared). **3D** also adds **Elevation 0–200%** (a bright, partly shared height layer above the side image) and **Depth 0–200%** (reflection and ambience depth), with wider dry-side impact and stronger sway. **Concert** combines the hall's own diffusion and late tail with height, rear reflections and a wide stage, with **Width**, **Height**, **Depth**, **Decay**, **Damping**, **Diffusion** and **Space** controls. Binaural and Upmix have stronger angle/depth/height response, including a more audible front-wall reflection. Slider dragging reads the pointer in window coordinates so the thumb never fights back, and every control has an audible, bounded effect with clean bypass, soft safety saturation, and CLI controls: `refect-cli spatial on|off`, `spatial mode crossfeed|wide|room|3d|binaural|upmix|concert`, `spatial space studio|small-room|big-hall|cathedral`, `spatial amount 0-200`, `spatial bass <hz|off>`, `spatial diffusion 0-200`, `spatial elevation 0-200`, `spatial 3d-depth 0-200`, `spatial angle 15-90`, `spatial binaural-depth 0-200`, `spatial upmix-width|upmix-height|upmix-depth 0-200`, and `spatial concert-width|concert-height|concert-depth 0-200`.
- **Spectrum visualisers** — seven styles (Bars, Line, Mirror, Dots, Blocks, Peaks and Ribbon) now share the equalizer chart’s 20 Hz–20 kHz logarithmic axis, so each of the 24 measured bands sits at its true frequency across the full chart. Their softer styling keeps the EQ curve, handles, grid and band label clear on top.
- **Native window frame and sound controls** — Windows and macOS show the system title bar, border and window buttons so drag, double-click zoom, maximize, tiling/Snap and floating work as usual (Linux keeps its translucent backdrop). Windows follows the system volume and mute keys on the playback output, and macOS keeps per-app volume and mute controls working even while an app is paused or silent. On Linux the system volume and mute keys control Refect's output volume and mute, including volumes above 100%, without feedback loops or losing mute state. On Windows, volume keys that also unmute the held output no longer toggle the playback mute or race with Refect's capture mute, and the chosen mute survives quitting. On macOS, system volume and mute changes are mirrored to Refect's selected output even when it differs from the system default, while per-app sliders keep working independently. The menu layer on Windows and macOS renders the app's menus inside the app window instead of native popup windows. **Mini mode** shrinks to a compact resizable window with the system controls on Windows and macOS, fills the window at any size, floats and restores its full size and place under Hyprland, and returns to the full equalizer with Escape, Full mode, maximizing it, or resizing it to its largest compact size. When the sidebar is hidden or auto-hidden by a narrow window, hovering the left edge of the window for about half a second reveals it until the pointer leaves.
- **New preset** — naming a new preset opens the full editor straight away, with no setup choice to make first.
- **Cream & Persimmon app icon** — the beta app and launcher use a macOS-style squircle with a soft shadow and persimmon-to-amber dotted columns, in a warm cream light icon and an espresso dark icon. Install the dark one with `REFECT_BETA_ICON=dark ./scripts/install-beta.sh`.
- **Lower overhead** — spectrum and meter polling pause while the window is closed, blur checks run less often while visible, catalog search reuses precomputed lowercase text, and the Linux change watcher exits with Refect instead of lingering as an orphan.
- **Setup check** — a plain-language diagnostic page for engine state, output, preset, apps, theme, sample rate and platform-specific setup hints, including an Omarchy theme fix hint. Open it from the command palette.
- **Language support** — over 30 languages ship in `locales/` (including English, French, Spanish, German, Italian, Portuguese, Dutch, Polish, the Nordic languages, Czech, Turkish, Greek, Russian, Ukrainian, Arabic, Hebrew, Hindi, Bengali, Indonesian, Vietnamese, Thai, Japanese, Korean, Simplified and Traditional Chinese, Persian, Hungarian and Romanian). The app follows the desktop's preferred languages automatically, including regional tags, with right-to-left layout for Arabic, Hebrew and Persian; pick a language, or **System**, under Settings → Appearance → Language.
- **Omarchy inline-comment support** — theme files such as Rose Meridian with trailing comments on each color now load correctly.
- **Beta channel** — beta builds use the `io.github.wixisse.refect.beta` app id and `REFECT_CHANNEL=beta` for `refect-beta`, so stable `refect` and beta can be installed and run side by side.

## Install beta on Linux

From this checkout:

```sh
./scripts/install-beta.sh
# Or pick the dark icon:
REFECT_BETA_ICON=dark ./scripts/install-beta.sh
```

This builds the app and CLI and installs:

- `~/.local/bin/refect-beta` and `~/.local/bin/refect-beta-cli`
- the app under `~/.local/share/refect-beta/app`
- a **Refect Beta** launcher in the applications menu
- beta settings/presets under `~/.config/refect-beta`, seeded from stable on first install

Stable Refect (`refect`, `refect-cli`, `~/.local/share/refect`) is left untouched.

## Run

Launch **Refect Beta** from the applications menu, or:

```sh
refect-beta
refect-beta-cli status
```

Set `REFECT_CHANNEL=beta` when invoking binaries directly. Without it, the shared `refect-cli` reads and controls stable Refect.

## Adding a language

Add a JSON file under `locales/` named with its BCP 47 tag (for example `locales/de.json`) with the same `copy` keys as `locales/en.json`, keep `%{placeholders}` intact, and add it to `languageChoices` in `src/settings.tsx`.
