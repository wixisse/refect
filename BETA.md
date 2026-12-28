# Refect Beta

This branch is the next beta line of Refect (`0.3.0-beta.1`). It installs beside stable Refect and keeps its own settings, presets, cache, lock and control channel.

## What is new in beta.1

- **Simple mode** — a guided listening view rather than a larger Mini mode:
  - current profile with previous/next, live response curve preview, bypass and A/B comparison
  - **Fine tune** faders for Bass, Mids and Treble on top of the current profile, with reset
  - quick profile picks from My presets / installed profiles, plus Browse all profiles
  - sound output, level meter, live app list and a Check setup shortcut
  - "Full editor" opens the complete workspace at any time; the choice is saved in `settings.json`
- **Setup check** — a plain-language diagnostic page for engine state, output, preset, apps, theme, sample rate and platform-specific setup hints, including an Omarchy theme fix hint. Open it from Simple mode, the issues banner or the command palette.
- **Language support** — translations ship in `locales/`: English, French and Spanish. The app follows the desktop's preferred languages by default; pick **System**, **English**, **Français** or **Español** under Settings → Appearance → Language.
- **Omarchy inline-comment support** — theme files such as Rose Meridian with trailing comments on each color now load correctly.
- **Beta channel** — beta builds use the `io.github.wixisse.refect.beta` app id and `REFECT_CHANNEL=beta` for `refect-beta`, so stable `refect` and beta can be installed and run side by side.

## Install beta on Linux

From this checkout:

```sh
./scripts/install-beta.sh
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
