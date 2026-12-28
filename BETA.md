# Refect Beta

This branch is the next beta line of Refect (`0.3.0-beta.1`). It installs beside stable Refect and keeps its own settings, presets, cache, lock and control channel.

## What is new in beta.1

- **Simple mode** — a clean, full-window view with the current preset, previous/next preset buttons, bypass, A/B comparison, output picker, level meter, quick app list and a direct route into the full editor. It can be toggled from the header, the command palette, or Settings stays reachable from the Simple view. The choice is saved in `settings.json`.
- **Setup check** — a plain-language diagnostic page for engine state, output, preset, running apps, theme, sample rate and platform-specific setup hints, including a fix hint for Omarchy theme parsing errors. Open it from Simple mode, the command palette, or the presets page.
- **Omarchy inline-comment support** — theme files such as Rose Meridian with trailing comments on each color now load correctly.
- **Beta channel** — beta builds use the `io.github.wixisse.refect.beta` app id and `REFECT_CHANNEL=beta` for `refect-beta`, so stable `refect` and beta can be installed together.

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
