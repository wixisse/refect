# Refect Beta

This branch is the next beta line of Refect (`0.3.1-beta.1`). It installs beside stable Refect and keeps its own settings, presets, cache, lock and control channel.

## What is new in beta.1

- **Suggested for this output** — the Library suggests profiles that match the connected headphones or audio device by name, and profiles that are close to the listener's saved presets and edits. Matches can be installed or opened in one step, kept for that output, or dismissed. A small hint in the profile list also offers to turn on auto preamp when the current curve would peak above 0 dB. Everything is computed locally; turn suggestions off or restore dismissed ones under Settings → Suggestions.
- **Spatial audio** — the last row on the main equalizer screen, with a toggle and settings that appear when it is on. Every mode shares **Amount 0–100** (1% steps) and **Bass mono 0–400 Hz** (10 Hz steps; 0 turns it off), plus precise mode controls: **Crossfeed** (Linkwitz-style blend with fractional delay, 700 Hz tone, high-end compensation) adds **Delay 0.05–1.00 ms** and **Tone 300–2000 Hz**; **Wide** (mid/side widening up to +120%) adds **Focus 60–1000 Hz** (lows below it stay narrow) and **Center 50–150%**; **Room** (8-line Jot–Schroeder Hadamard feedback-delay reverb with input all-pass diffusion, early reflections, per-line damping, subtle modulation and **Studio**, **Small room**, **Big hall** and **Cathedral** sizes) adds **Decay 40–200%**, **Damping 0–100%** and **Width 50–150%**; **3D** (experimental surround-like spatializer: decorrelated side ambience slowly sways between the ears while the centre stays solid) adds **Speed 0.02–0.40 Hz**, **Sway 0–100%** and **Air 0–100%**. Amount changes are smoothed, it runs after EQ/preamp with a gentle safety saturator, is bypassed by the global bypass switch, and has CLI controls: `refect-cli spatial on|off`, `spatial mode crossfeed|wide|room|3d`, `spatial space studio|small-room|big-hall|cathedral`, `spatial amount 0-100`, `spatial bass <hz|off>`.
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
