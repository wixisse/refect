<img src="assets/refect-128.png" width="64" align="right" alt="Refect icon">

# Refect

Refect is a desktop 10-band parametric equalizer for Linux (PipeWire, including Omarchy), Windows, and macOS 14.2+. The interface is built with **[NSH 0.11.0](https://nsh.dev)** (TSX) and **[ELY NSH UI](https://github.com/ELY-Open-Source/ELY-NSH-Components)**; the audio engine, presets, state, and local control channel are Rust.

Refect 0.3 is the NSH + ELY rewrite.

**[Website](https://wixisse.github.io/refect/)** · **[Install](#install)** · **[Documentation](https://wixisse.github.io/refect/PRESETS.html)** · **[NSH gallery](https://nsh.dev/gallery)** · **[ELY gallery](https://elynsh-shadcn.elydora.com/gallery/)**

<img src="docs/media/refect-hero.gif" alt="Refect — Shape what you hear">

## Built with NSH and ELY

- **NSH 0.11.0** provides the native desktop host and TSX UI runtime: windows, tray and single-instance behavior, dialogs, menus, native animation, updater, and cross-platform packaging for Linux, Windows, and macOS.
- **ELY NSH UI** supplies the audio and interface controls — bypass rocker, faders, knobs, segment and sparkline readouts, volume controls, buttons, fields, dialogs, and segmented controls — vendored read-only in `vendor/ely`.
- **Refect's visual language** combines ELY's neutral, flat controls with Doto headings, a custom dotted icon set, pixel-dot loading/clip indicators, and a dotted spectrum mode.
- **Rust** runs the audio engine and state machine: `crates/refect-core`, `refect-dsp`, `refect-audio`, `refect-cli`, and the `refect-native` bridge.

## Features

- **10-band parametric EQ**: live response curve, draggable band points, floating band inspector, faders and knobs, preamp, bypass, auto preamp, and volume-matched A/B comparison
- **Spatial audio**: nine modes on the main equalizer page — **Crossfeed** (Linkwitz-style channel blend with fractional delay, 700 Hz tone and high-end compensation; Delay 0.05–2.00 ms, Tone 200–6000 Hz), **Wide** (mid/side widening with a 12 dB/oct focus split; Focus 20–2000 Hz, Center 0–200%), **Room** (8-line Jot–Schroeder Hadamard feedback-delay reverb with diffusion, early reflections, damping and modulation; Decay 20–400%, Damping 0–100%, Width 0–200%, Diffusion 0–200%), **3D** (decorrelated diffuse side bed with space-scaled reflections, bright elevation layer and slow opposite-ear sway; Speed 0.02–1.50 Hz, Sway 0–200%, Air 0–200%, Elevation 0–200%, Depth 0–200%), **Binaural** (interaural delay, head shadow, pinna air tilt, front-wall reflection and bass bypass; Angle 15–90°, Depth 0–200%, Air 0–200%), **Upmix** (grounded centre, widened side, diffuse height layer and rear cross-reflections; Width, Height and Depth 0–200%), **Concert** (hall diffusion and late tail combined with height, rear reflections and a wide stage; Width, Height, Depth, Decay, Damping, Diffusion 0–200% and Space), **8D** (smooth Circle, Figure 8 and Spiral orbits with equal-power panning, interaural delay, head shadow, loudness compensation, an anchored Linkwitz–Riley bass split and subtle room; Rate 0.02–1.50 Hz, Depth 0–200%, Room mix 0–100%), and **Quad** (four points of sound spaced 90° apart turning around the listener, each about 3 dB quieter than the last, with equal-power panning, head shadow, shared interaural delay and the same Rate, Depth and Room mix). Every mode has a small flat live visualization in its header; Room, 3D, Upmix and Concert share Studio/Small room/Big hall/Cathedral sizes; every mode shares Amount 0–200% and Bass mono 0–800 Hz. It follows EQ/preamp, respects global bypass, and is controllable from `refect-cli spatial` including `8d-pattern`, `8d-rate`, `8d-depth` and `8d-room` (shared by Quad as well as 8D)
- **Dynamics, Bass and Output stages**: flat processing stages stacked below the bands — **Dynamics** with Clean, Night and Punch compression, amount, limiter and a live gain-reduction history; **Bass** with a ±12 dB low shelf and mono fold-down below a frequency plus a live 8-band low-frequency spectrum; **Output** with balance, mono, channel swap, sub crossover/level, limiter and a live segmented headroom meter. All stages save inside preset chains, with a CHAIN badge, chain lock and per-device chain memory.
- **Live meters and visualizations**: output LedBar plus compact flat stage meters — gain-reduction history, bass spectrum, centre-out stereo width, output headroom and a small mode-specific plot for every spatial mode (8D/Quad orbits, 3D sway/elevation, binaural speaker geometry, room reflections, upmix height/rear, concert venue, wide focus and crossfeed)
- **Headset noise control (Linux)**: when the selected output is a supported Bluetooth headset, Refect shows that headset's own noise control in the processing stack — Off, Noise cancelling, Transparency and Adaptive where the device supports them — and hides the panel entirely for speakers, non-ANC models and unsupported devices. Supports AirPods and Beats (Apple Accessory Protocol over L2CAP), Sony (MDR over RFCOMM SPP), Bose (BMAP), Anker Soundcore and Samsung Galaxy Buds, with model-specific capability gating. Also available as `refect-cli noise <off|anc|transparency|adaptive>`.
- **Fast editing**: undo/redo for band and preamp changes, reset band gain, band enable/disable, and band selection shortcuts
- **Command palette** (`Ctrl/Cmd+K`): search and jump to pages, presets, outputs, actions, and themes
- **Keyboard shortcuts sheet** (`?`) covering navigation, EQ editing, A/B, and undo/redo
- **Mini mode**: a resizable floating compact window starting at 420×240 with preset switching, compact bypass and A/B, clickable output picker, headset noise-control chip when connected, preamp stepper/wheel with AUTO state, full-width level meter, and an icon button back to the full equalizer. Wide compact layouts add a live response curve and quick Dynamics/Bass/Spatial/Output stage switches. On Windows and macOS it remembers the compact size/placement, keeps caption keys/traffic lights in their native spots, and offers a keep-on-top toggle; maximizing or stretching it to its largest compact size promotes it to the full equalizer
- **App-drawn window controls (Windows & macOS)**: Refect draws its own title bar and controls inside the native window frame — caption keys on Windows, traffic lights on macOS, in both full and mini mode — with native drag, double-click maximize/zoom, Windows 11 Snap Layouts over the maximize key, shadows, resize borders, full screen and Mission Control/Stage Manager
- **Preset sidebar**: collapsible color-coded groups with counts, active-preset marker, hover curve preview, search, filter/sort/density options, and a drawer below 1100 px width that reveals on left-edge hover
- **Library**: bundled AutoEQ and Listening packs plus the optional OPRA Community catalog (12,594 headphone profiles, loaded in batches of 100), with creator/measurement details and clear installed styling
- **Suggested for this output**: matches connected headphones and audio devices by name against bundled, installed and catalog profiles, and ranks nearby installed profiles by similarity to saved presets and edits. Suggestions stay on-device, can be installed or opened in one step, kept for that output, dismissed, and turned off or restored under **Settings → Suggestions**
- **Setup check**: a plain-language diagnostic page for engine state, output, preset, apps, theme, sample rate and platform-specific next steps, opened from the command palette
- **Languages**: 31 languages with a native-name picker, automatic system-language following (including regional tags), and right-to-left layout for Arabic, Hebrew and Persian
- **Preset workflow**: New preset opens the full editor straight away with flat, copy or import starting points; per-preset drafts, revert, save changes, save copy, delete confirmation, EasyEffects JSON export, and recent presets in the palette
- **Live audio routing**: per-app volume and mute, output selection, and automatic headphone switching — new headphones take over, unplugging returns to the previous speaker or interface, video outputs and docks are left alone, and the last output is remembered until you choose another; Linux PipeWire virtual sink (two-way system volume/mute sync between the Refect sink and playback hardware, including above 100%), Windows loopback (native endpoint mix rate up to 96 kHz so shared-mode capture avoids double resampling, headset/DAC default kept as the output by moving capture to another endpoint, playback volume drift reconciled, volume keys followed without toggling mute), macOS 14.2+ Core Audio process tap (aggregate-device alive wait, unused hardware inputs disabled, system volume/mute mirrored to the selected output with drift reconciliation)
- **Settings**: color schemes, accent, searchable gallery of Default + 46 themes, Sans/Mono fonts, text size, language, equalizer display options, spectrum styles (Bars, Line, Mirror, Dots), output links, suggestion controls, About/updates, and system blur with translucent surfaces when the desktop enables blur
- **Omarchy integration**: live theme following on Linux, including themes with inline comments such as Rose Meridian
- **CLI and updates**: `refect-cli` for live control and offline preset editing; GitHub Releases update checks with SHA-256 verification and tray indicators
- **Tray persistence**: closing the window keeps Refect running; launching again reopens it
- **Icons and overhead**: Cream & Persimmon light and dark macOS-style squircle app icons; spectrum/meter polling pauses while the window is closed, blur checks run only when visible, catalog search reuses precomputed text, and the Linux change watcher exits with Refect

## Screenshots

[Watch the 28-second Refect 0.4.9 film](docs/media/refect-0.4.9.mp4) — 8D orbits, live mode plots, processing stages, preset chains and volume sync in a Bloodshot film. Music: Neon Floor (CC0, wsos.app).

| Spatial audio & 8D visualisation | Processing stages & live meters |
| --- | --- |
| ![Spatial audio with 8D mode and live orbit visualisation](docs/images/spatial.png) | ![Dynamics, Bass, Spatial audio and Output stages with live meters](docs/images/stages.png) |

| Response curve | Extra theme picker |
| --- | --- |
| ![Curve and faders](docs/images/eq.png) | ![Appearance and theme picker](docs/images/appearance.png) |

| New preset | Preset catalog |
| --- | --- |
| ![New preset with the full editor open](docs/images/new-preset.png) | ![Preset library](docs/images/catalog.png) |

| Edited preset | Narrow window |
| --- | --- |
| ![Edited preset draft](docs/images/edited.png) | ![Narrow layout](docs/images/narrow.png) |

| Mini mode | Command palette |
| --- | --- |
| ![Mini mode](docs/images/mini.png) | ![Command palette](docs/images/palette.png) |

| Keyboard shortcuts | Matrix extra theme |
| --- | --- |
| ![Keyboard shortcuts sheet](docs/images/shortcuts.png) | ![Matrix extra theme](docs/images/themes-matrix.png) |

More screenshots are in [docs/images](docs/images/).

## Requirements

Release installs need no build tools:

- Linux: PipeWire, `pipewire-pulse`, `pactl` (`pulseaudio-utils` on Debian/Ubuntu, `libpulse` on Arch), GTK 4, and the PipeWire runtime library
- Windows: Windows 10 or 11 (x64 or ARM64) with at least two audio outputs (Refect captures through one output and plays into the other; when the Windows default is a headset, USB DAC or Bluetooth speaker, Refect keeps it as the audio output by moving capture to a second output and restores the original default on exit; a crash-left mute or switch is recovered on the next launch)
- macOS: macOS 14.2+ (Apple Silicon or Intel) and system audio recording permission on first launch

Building from source additionally needs Rust stable 1.97+, NSH CLI 0.11.0, the `vendor/ely` submodule (`git submodule update --init --depth 1`), and on Linux the build packages `clang`, `libclang-dev`, `libpipewire-0.3-dev`, `pkg-config`, `libgtk-4-dev`, `libxkbcommon-dev`.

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

One command downloads the latest release archive, verifies its SHA-256 checksum against the release manifest, and installs per-user without admin rights.

**Linux** (x86_64 or arm64):

```sh
curl -fsSL https://wixisse.github.io/refect/install.sh | sh
```

**macOS** (14.2+, Apple Silicon or Intel; installs `Refect.app` into `/Applications` when writable, otherwise `~/Applications`):

```sh
curl -fsSL https://wixisse.github.io/refect/install.sh | sh
```

**Windows** (10/11 x64 or ARM64, PowerShell 5.1+; installs into `%LOCALAPPDATA%\Programs\Refect` and adds a Start menu shortcut):

```powershell
irm https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | iex
```

To pin a release, run `... | sh -s -- --version 0.4.10` on Linux or macOS, or set `$env:REFECT_VERSION = '0.4.10'` before the Windows command. On Windows, quit Refect from the tray before updating: a forced exit can leave the system default output muted or swapped until Refect starts again.

Release downloads include `tar.gz` and AppImage builds for Linux (x86_64 and arm64), `.zip` archives with `Refect.exe` for Windows (x64 and ARM64), and `tar.gz` plus DMG images for macOS (Apple Silicon and Intel).

On Linux the installer places the app in `~/.local/share/refect/app`, links `refect` into `~/.local/bin`, and installs the app icon, metainfo and desktop launcher (`BIN_DIR`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME` apply). `refect-cli` is not bundled in release archives; build it with `cargo build --release -p refect-cli`. Cloning the repository and running `./install.sh` on Linux still builds from source and also installs `refect-cli` and the agent skill. Source installs accept `REFECT_ICON=dark ./install.sh` for the espresso dark icon variant (the default is the warm cream light icon).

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

See the [CLI guide](https://wixisse.github.io/refect/CLI.html) for the full command list and JSON formats.

## Documentation

The website is **[wixisse.github.io/refect](https://wixisse.github.io/refect/)** — interactive EQ demo, NSH × ELY control gallery, screenshots and install commands. The manual is published alongside it:

- [Preset guide](https://wixisse.github.io/refect/PRESETS.html) — browse, install, create, edit and remove presets
- [JSON guide](https://wixisse.github.io/refect/JSON.html) — preset formats, settings and runtime status data
- [Build and install](https://wixisse.github.io/refect/BUILDING.html) — release installers, requirements, NSH and Cargo builds, platform notes
- [App updates](https://wixisse.github.io/refect/UPDATES.html) — GitHub release checks, integrity verification and supported packages
- [Architecture](https://wixisse.github.io/refect/ARCHITECTURE.html) — UI, audio backends, state, control channel and preset storage
- [Themes](https://wixisse.github.io/refect/THEMES.html) — color schemes, typography, languages, themes and appearance synchronization
- [CLI](https://wixisse.github.io/refect/CLI.html) — live control, offline preset commands, JSON output and file paths
- [AI skill](https://wixisse.github.io/refect/AI.html) — install the agent skill for OpenCode, Claude Code and other AI assistants
- [NSH gallery](https://nsh.dev/gallery) and [ELY NSH Shadcn gallery](https://elynsh-shadcn.elydora.com/gallery/) — the component galleries this interface builds on
- The markdown sources live in [docs/](docs/), with screenshots in [docs/images](docs/images/)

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
- `skills/refect/` — agent skill for `refect-cli`
- `docs/` — manual and screenshots

## Credits

- **[Raiden-MeixElysia (雷电芽衣)](https://github.com/Raiden-MeixElysia)** — NSH/ELY gallery
- **[NSH](https://nsh.dev)** — native desktop host, TSX runtime, animation, tray, updater, and cross-platform packaging

## License

MIT — see [LICENSE](LICENSE).
