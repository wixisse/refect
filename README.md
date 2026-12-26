<img src="assets/refect-128.png" width="64" align="right" alt="Refect icon">

# Refect

Refect is a desktop 10-band parametric equalizer for Linux (PipeWire, including Omarchy), Windows, and macOS 14.4+. The interface is built with **[NSH 0.11.0](https://nsh.dev)** (TSX) and **[ELY NSH UI](https://github.com/ELY-Open-Source/ELY-NSH-Components)**; the audio engine, presets, state, and local control channel are Rust.

**Originally created by [Raiden-MeixElysia (雷电芽衣)](https://github.com/Raiden-MeixElysia).** Refect 0.2 is the NSH + ELY rewrite, built on Raiden's audio engine, preset system, CLI, and NSH/ELY rewrite foundation.

![Refect equalizer](docs/images/eq.png)

## Built with NSH and ELY

- **NSH 0.11.0** provides the native desktop host and TSX UI runtime: windows, tray and single-instance behavior, dialogs, menus, native animation, updater, and cross-platform packaging for Linux, Windows, and macOS.
- **ELY NSH UI** supplies the audio and interface controls — bypass rocker, faders, knobs, segment and sparkline readouts, volume controls, buttons, fields, dialogs, and segmented controls — vendored read-only in `vendor/ely`.
- **Refect's visual language** combines ELY's neutral, flat controls with Doto headings, a custom dotted icon set, pixel-dot loading/clip indicators, and a dotted spectrum mode.
- **Rust** runs the audio engine and state machine: `crates/refect-core`, `refect-dsp`, `refect-audio`, `refect-cli`, and the `refect-native` bridge.

## Features

- **10-band parametric EQ**: live response curve, draggable band points, floating band inspector, faders and knobs, preamp, bypass, auto preamp, and volume-matched A/B comparison
- **Headroom readout**: live dB-to-clip LED readout, recent level bars, peak hold, sticky clip state with a dotted indicator, and click-to-reset
- **Fast editing**: undo/redo for band and preamp changes, reset band gain, band enable/disable, and band selection shortcuts
- **Command palette** (`Ctrl/Cmd+K`): search and jump to pages, presets, outputs, actions, and themes
- **Keyboard shortcuts sheet** (`?`) covering navigation, EQ editing, A/B, and undo/redo
- **Mini mode**: a compact floating 420×240 window with preset switching, bypass, A/B, output, preamp stepper, headroom readout, and a Full mode return
- **Preset sidebar**: collapsible color-coded groups with counts, active-preset marker, hover curve preview, search, filter/sort/density options, and a drawer below 1100 px width
- **Library**: bundled AutoEQ and Listening packs plus the optional OPRA Community catalog (12,594 headphone profiles, loaded in batches of 100), with creator/measurement details and clear installed styling
- **Preset workflow**: per-preset drafts, revert, save changes, save copy, delete confirmation, EasyEffects JSON export, and recent presets in the palette
- **Live audio routing**: per-app volume and mute, output selection, and automatic output following — Linux PipeWire virtual sink, Windows loopback, macOS 14.4+ Core Audio process tap
- **Settings**: color schemes, accent, searchable gallery of Default + 46 themes, Sans/Mono fonts, text size, equalizer display options, spectrum styles (Bars, Line, Mirror, Dots), output links, and About/updates
- **Omarchy integration**: optional panel plugin and live theme following on Linux
- **CLI and updates**: `refect-cli` for live control and offline preset editing; GitHub Releases update checks with SHA-256 verification and tray indicators
- **Tray persistence**: closing the window keeps Refect running; launching again reopens it

## Screenshots

| Response curve | Extra theme picker |
| --- | --- |
| ![Curve and faders](docs/images/eq.png) | ![Appearance and theme picker](docs/images/appearance.png) |

| Preset catalog | Edited preset |
| --- | --- |
| ![Preset library](docs/images/catalog.png) | ![Edited preset draft](docs/images/edited.png) |

| Narrow window | Mini mode |
| --- | --- |
| ![Narrow layout](docs/images/narrow.png) | ![Mini mode](docs/images/mini.png) |

| Command palette | Keyboard shortcuts |
| --- | --- |
| ![Command palette](docs/images/palette.png) | ![Keyboard shortcuts sheet](docs/images/shortcuts.png) |

Extra themes apply across the window and Omarchy plugin:

| Matrix extra theme | Refect icon |
| --- | --- |
| ![Matrix extra theme](docs/images/themes-matrix.png) | ![Refect dotted equalizer icon](assets/refect-512.png) |

More screenshots are in [docs/images](docs/images/).

## Requirements

- Rust stable 1.97+ and NSH CLI 0.11.0
- Submodule `vendor/ely`: `git submodule update --init --depth 1`
- Linux: PipeWire, `pipewire-pulse`, `pactl` (`pulseaudio-utils` on Debian/Ubuntu, `libpulse` on Arch); build packages `clang`, `libclang-dev`, `libpipewire-0.3-dev`, `pkg-config`, `libgtk-4-dev`, `libxkbcommon-dev`
- Windows: at least two audio outputs (Refect mutes the system default output and routes to another output; if the default stays muted after a crash, reopen and quit Refect to restore it)
- macOS: macOS 14.4+ and system audio recording permission on first launch

## Build and run

```sh
git submodule update --init --depth 1
nsh run
```

Checks and packaging:

```sh
nsh check
nsh test App.test.tsx
nsh package --target linux .    # or windows, macos; output in .nsh/out
cargo build --release -p refect-cli
cargo test -p refect-core -p refect-dsp -p refect-audio -p refect-cli -p refect-native
```

Closing the window keeps audio running in the system tray. Launching Refect again focuses the existing window on Windows and Linux; on macOS the second process exits.

## Install

On Linux, `./install.sh` packages the app into `~/.local/share/refect/app`, places `refect` and `refect-cli` in `~/.local/bin`, and installs icons, the desktop launcher, and the agent skill (`BIN_DIR`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME` apply). When Omarchy is detected, it also installs the bar plugin and restarts the shell.

Release archives ship native packages for Linux (x86_64 and arm64 `.tar.gz`), macOS (x86_64 and arm64), and Windows (x86_64 `.zip`). `refect-cli` is not bundled in release archives; build it with `cargo build --release -p refect-cli`.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl/Cmd+K` | Command palette |
| `?` | Keyboard shortcuts sheet |
| `Space` | Toggle bypass |
| `[` / `]` | Previous / next band |
| `=` / `-` | Raise / lower selected band gain |
| `0` | Reset selected band gain |
| `D` | Enable / disable selected band |
| `A` / `B` | Play A / B slot while comparing |
| `Ctrl/Cmd+Z` | Undo |
| `Ctrl/Cmd+Shift+Z` | Redo |
| `Esc` | Close overlay / go back; exits Mini mode |

## Themes and appearance

Settings has a searchable theme gallery with `Default` and 46 named themes, each shown with a color strip. `Vercel` is active on first run. When a named theme is selected, the accent row shows its color and `From <theme>`. On Linux, the `Omarchy` color scheme follows the active Omarchy theme live. Existing settings files with older appearance fields are still read for compatibility. See [docs/THEMES.md](docs/THEMES.md).

Icons follow Omarchy's Papercraft icon language: a rounded body tile with a hard shadow and Refect's four dotted equalizer columns in the theme palette. See [assets/README.md](assets/README.md).

## CLI examples

```sh
refect-cli --json status
refect-cli appearance
refect-cli install "Sennheiser HD 600"
refect-cli bypass on
refect-cli preset "Sennheiser HD 600"
refect-cli output next
refect-cli auto-preamp on
refect-cli autoload "Sennheiser HD 600"
```

See [docs/CLI.md](docs/CLI.md) for the full command list and JSON formats.

## Documentation

The full manual is published at **[Refect Documentation](https://wixisse.github.io/refect/)**.

- [Preset guide](docs/PRESETS.md) — browse, install, create, edit and remove presets
- [JSON guide](docs/JSON.md) — preset formats, settings and runtime status data
- [Build guide](docs/BUILDING.md) — requirements, NSH and Cargo builds, Linux installer and platform notes
- [App updates](docs/UPDATES.md) — GitHub release checks, integrity verification and supported packages
- [Architecture](docs/ARCHITECTURE.md) — UI, audio backends, state, control channel and preset storage
- [Themes](docs/THEMES.md) — color schemes, typography, themes and appearance synchronization
- [CLI](docs/CLI.md) — live control, offline preset commands, JSON output and file paths
- [Omarchy plugin](docs/PLUGIN.md) — plugin controls, installation, status sync and troubleshooting
- [docs/images](docs/images/) — screenshots

Settings and presets live in `$XDG_CONFIG_HOME/refect` (`~/.config/refect`) on Linux and macOS, or `%APPDATA%\refect` on Windows. Status cache lives in `$XDG_CACHE_HOME/refect` (`~/.cache/refect`) or `%LOCALAPPDATA%\refect`.

## Repository layout

- `App.tsx`, `Main.tsx`, `src/` — NSH 0.11.0 desktop UI, tray, updates, mini mode, command palette, and session bridge
- `ext/refect-native/` — Rust native bridge for TSX: session thread, commands, OPRA catalog
- `crates/refect-core/` — preset library, settings, state machine, themes, and local control channel
- `crates/refect-dsp/` — parametric filters and preset formats
- `crates/refect-audio/` — audio engine with per-platform backends
- `crates/refect-cli/` — command-line client
- `vendor/ely/` — ELY NSH UI component library submodule (read-only)
- `assets/` — dotted Papercraft icon templates, generated icons, tray icons, and bundled fonts
- `plugins/othmane.refect/` — Omarchy bar plugin source
- `skills/refect/` — agent skill for `refect-cli`
- `docs/` — manual and screenshots

## Credits

- **[Raiden-MeixElysia (雷电芽衣)](https://github.com/Raiden-MeixElysia)** — creator of the original Refect; audio engine, audio backends, preset system, CLI, and the NSH/ELY rewrite foundation
- **[NSH](https://nsh.dev)** — native desktop host, TSX runtime, animation, tray, updater, and cross-platform packaging
- **[ELY NSH UI](https://github.com/ELY-Open-Source/ELY-NSH-Components)** — audio and interface component library
- Contributors to Refect and the OPRA preset catalog

## License

MIT — see [LICENSE](LICENSE).
