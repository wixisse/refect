---
layout: default
title: AI skill
---

# AI skill

Refect ships an agent skill that teaches AI assistants how to build and tune presets, import AutoEQ and EasyEffects files, and control a running Refect app through `refect-cli`. It is a single Markdown file with YAML front matter that follows the Agent Skills convention, so any assistant that reads `SKILL.md` skills can use it.

- **[Download the skill](https://wixisse.github.io/refect/skills/refect/SKILL.md)**
- [View it on GitHub](https://github.com/wixisse/refect/blob/main/skills/refect/SKILL.md)

## What the assistant can do

- **Inspect before editing** — read `refect-cli status` for the engine state, active preset, bands, output, apps, bypass and A/B state.
- **Build and tune presets** — create presets, adjust frequency, gain, Q and filter type per band, set preamp, run `auto-preamp`, save, reset drafts and export.
- **Use measurements** — search the bundled AutoEQ catalog, install or remove presets, and import AutoEQ ParametricEQ text, EasyEffects JSON or Refect JSON.
- **Control playback** — bypass on/off, A/B comparison, outputs (`output`, `output next`, `output auto on/off`), per-app volume and mute, and autoload links.
- **Work offline too** — create, import, export, show and delete presets with the app closed; a running app rescans automatically.

## Requirements

- **Refect** for live control, and **`refect-cli`** on your `PATH`.
- `refect-cli` is not included in release archives. Build it from a checkout:
  ```sh
  git clone https://github.com/wixisse/refect
  cd refect
  cargo build --release -p refect-cli
  ```
  Then put `target/release/refect-cli` on your `PATH`. On Linux, `./install.sh` in a checkout builds and installs the app, `refect-cli` and the skill in one step.
- An assistant that loads `SKILL.md` skills, such as **OpenCode** or **Claude Code**. Other assistants can be pointed at the file directly.

## Install the skill

### OpenCode

```sh
mkdir -p ~/.config/opencode/skills/refect
curl -fsSL https://wixisse.github.io/refect/skills/refect/SKILL.md \
  -o ~/.config/opencode/skills/refect/SKILL.md
```

Running `./install.sh` from a Linux checkout writes the skill to this same folder automatically.

### Claude Code

```sh
mkdir -p ~/.claude/skills/refect
curl -fsSL https://wixisse.github.io/refect/skills/refect/SKILL.md \
  -o ~/.claude/skills/refect/SKILL.md
```

### Other assistants

Copy [SKILL.md](https://wixisse.github.io/refect/skills/refect/SKILL.md) into the skills directory your assistant reads, or check it into the skills folder your assistant uses for a project (for example `.opencode/skills/refect/SKILL.md` for OpenCode) so it travels with that repository.

## Using it

Once the skill is installed, ask in plain language:

- *"Make a Late Night preset for my HD 650 with a little more sub-bass and less 6 kHz sizzle, save it, then let me A/B it."*
- *"Import ~/Downloads/AutoEq.txt as HD 600 studio and select it."*
- *"Switch Refect to my headphones, bypass it, and tell me which app is playing."*
- *"Export my Bass lift preset as EasyEffects JSON."*

The assistant reads `SKILL.md`, runs `refect-cli` commands, reads their JSON output, and checks the resulting status after each change.

## How it works

- **Local and private** — `refect-cli` controls Refect over a local control channel: a Unix socket on Linux and macOS, or a named pipe on Windows. No cloud service or network port is involved.
- **The skill is documentation** — it tells the assistant which commands to run and how to tune a preset sensibly. The actual work is done by `refect-cli` and the app.
- **Safe by default** — bundled AutoEQ presets stay read-only, imports refuse to overwrite them, and edits remain drafts until you save or select them. Review commands before letting an assistant change a live session.
- **Stays in sync** — CLI changes appear in the open Refect window, and manual app changes appear in `refect-cli status` and `status.json`.

The full skill covers the preset JSON format, live control commands, offline preset work, tuning guidance and troubleshooting: **[skills/refect/SKILL.md](https://wixisse.github.io/refect/skills/refect/SKILL.md)**. For every command, see the [command line guide](CLI.html).
