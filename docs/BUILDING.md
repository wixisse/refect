---
layout: default
title: Build and install
---

# Build and install

## Install a release

No build tools are needed. Each installer downloads the official GitHub release archive, verifies its SHA-256 checksum against the release manifest, and installs for the current user without admin rights.

**Linux** (x86_64 or arm64):

```sh
curl -fsSL https://wixisse.github.io/refect/install.sh | sh
```

**macOS** (14.2+, Apple Silicon or Intel):

```sh
curl -fsSL https://wixisse.github.io/refect/install.sh | sh
```

**Windows** (10/11 x64 or ARM64, PowerShell 5.1 or newer):

```powershell
irm https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | iex
```

Pin a release by appending `sh -s -- --version 0.4.10` on Linux or macOS, or by setting `$env:REFECT_VERSION = '0.4.10'` before the Windows command.

- **Linux** installs the app under `~/.local/share/refect/app`, links `refect` into `~/.local/bin`, and adds the icon, metainfo and desktop launcher. `BIN_DIR`, `XDG_DATA_HOME` and `XDG_CONFIG_HOME` override the defaults. PipeWire, `pipewire-pulse`, `pactl` and GTK 4 are required at runtime.
- **macOS** installs `Refect.app` into `/Applications` when writable, otherwise `~/Applications` (or `REFECT_APP_DIR`).
- **Windows** installs into `%LOCALAPPDATA%\Programs\Refect` (or `REFECT_INSTALL_DIR`) and adds a Start menu shortcut. Quit Refect from the tray before updating; a forced exit can leave the default output muted.

Release assets include `tar.gz` and AppImage files for Linux (x86_64 and aarch64), `.zip` archives with `Refect.exe` for Windows (x86_64 and ARM64), and `tar.gz` plus DMG images for macOS (Apple Silicon and Intel).

`refect-cli` is not bundled in release archives; build it from source with `cargo build --release -p refect-cli`. To let an AI assistant drive Refect, install the [AI skill](AI.html).

## Build from source

### Requirements

- Rust stable 1.97 or later
- NSH CLI 0.11.0:
  - Linux and macOS: `curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.11.0 sh`
  - Windows PowerShell: `$env:NSH_VERSION='v0.11.0'; irm https://nsh.dev/install.ps1 | iex`
- Component submodule: `git submodule update --init --depth 1`
- Linux: `pipewire-pulse` and `pactl` (`pulseaudio-utils` on Debian/Ubuntu, `libpulse` on Arch), plus build packages `clang`, `libclang-dev`, `libpipewire-0.3-dev`, `pkg-config`, `libgtk-4-dev`, `libxkbcommon-dev` (Debian/Ubuntu)
- macOS: macOS 14.2 or later
- Windows: at least two audio outputs (a connected headset or DAC can be the Windows default; Refect captures through the other output so the headset stays the playback device)

### Install and run

From the repository root:

```sh
git submodule update --init --depth 1
nsh run
```

Common development and packaging commands:

```sh
nsh check
nsh test App.test.tsx
nsh package --target linux .    # or windows, macos; output in .nsh/out
cargo build --release -p refect-cli
cargo test -p refect-core -p refect-dsp -p refect-audio -p refect-cli -p refect-native
```

On Linux, `./install.sh` in a checkout packages the app into `~/.local/share/refect/app`, places `refect` and `refect-cli` in `~/.local/bin`, and installs icons, the desktop launcher, and the [agent skill](AI.html) into `$XDG_CONFIG_HOME/opencode/skills/refect/SKILL.md` (`BIN_DIR`, `XDG_DATA_HOME`, and `XDG_CONFIG_HOME` apply). On macOS, use the release installer above or package manually with `nsh package --target macos .`.

Closing the window keeps the equalizer active in the tray. Launching Refect again reopens the existing window on Windows and Linux (including desktops without a tray); on macOS the second process exits.

## Platform notes

- **Linux**: uses a PipeWire virtual output named `Refect` and routes equalized audio to the selected output.
- **Windows**: mutes the system default output, captures it, and plays equalized audio to a second output. The current default is the capture side and is excluded from the target list; if a headset, USB DAC, Bluetooth speaker or display is the Windows default, Refect moves capture to another output so the device appears and plays as the output. Normal exit restores mute state and the original default; after a forced exit, the next launch recovers both.
- **macOS**: uses a Core Audio process tap and needs only one output. First run requests system audio recording permission. Release packages are ad-hoc signed, not notarized, and may need to be allowed on first open. App volume is controlled by Refect and resets to 100% after restart.

## Development map

| Path | Purpose |
| --- | --- |
| `App.tsx`, `Main.tsx`, `src/` | NSH 0.11.0 UI, tray, updates, and session access |
| `ext/refect-native/` | Native Rust bridge for TSX: session thread, commands, online catalog |
| `crates/refect-core/` | Presets, settings, state machine, themes, and local control channel |
| `crates/refect-dsp/` | Parametric filter math and preset formats |
| `crates/refect-audio/` | Audio engine and per-platform backends |
| `crates/refect-cli/` | Live control and offline preset CLI |
| `vendor/ely/` | ELY NSH UI submodule (read-only) |
| `docs/` | Manual and screenshots |
