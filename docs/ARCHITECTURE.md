---
layout: default
title: Architecture
---

# Refect architecture

Refect is a cross-platform 10-band parametric equalizer for Windows, macOS 14.2+, and Linux (PipeWire, including Omarchy). The UI is written in TSX with NSH 0.11.0 and the ELY NSH UI component library (`vendor/ely`). Audio processing, state, persistence, and local IPC are written in Rust.

## Repository map

| Path | Role |
| --- | --- |
| `App.tsx`, `Main.tsx` | Session startup and main window entry |
| `src/` | UI modules: `curve.tsx`, `equalizer.tsx`, `controls.tsx`, `checkup.tsx`, `suggestions.ts`, `palette.tsx`, `presets.tsx`, `library.tsx`, `settings.tsx`, `menu.tsx`, `icons.tsx`, `pixel.tsx`, `session.ts`, `tray.ts`, `updates.ts`, `copy.ts` |
| `locales/` | JSON UI translations (31 languages plus regional aliases) |
| `ext/refect-native/` | Rust native module exported to TSX: session thread, commands, online catalog, suggestions |
| `crates/refect-core/` | Preset library, settings, state machine, themes, local suggestions, and local control channel |
| `crates/refect-dsp/` | Filter math, response curve calculation, and preset formats |
| `crates/refect-audio/` | Audio engine with one backend directory per platform |
| `crates/refect-cli/` | Command-line client |
| `assets/`, `themes/refect.json` | App/tray icons and pre-session fallback theme |
| `test/` | Fixed-data fixtures for UI tests and screenshots |

## Process, startup, and threads

- On startup, Refect acquires a lock on `refect.lock` (released automatically by the OS when the process exits). While the lock is held, a second launch exits on all three platforms; on Windows and Linux it also brings the existing window to the front. Closing the window keeps the equalizer running in the tray; on desktops without a tray, launching again reopens the window.
- A dedicated session thread in `ext/refect-native` owns the state machine and audio engine and answers both UI commands and local control channel requests.
- The UI awaits command replies off the main thread and reads spectrum data directly from the engine.
- A background worker polls outputs and active apps on a timer and wakes early on system changes.
- Network catalog downloads run on background threads.

## Audio backends

- **Linux**: PipeWire virtual output `Refect` captures system audio, equalizes it, and sends it to the selected output, forcing a 256-frame (5.3 ms) graph quantum and keeping the user-space bridge queue bounded so separate PipeWire clocks cannot accumulate latency and push audio behind video. System volume and mute follow the default `Refect` sink and the playback hardware sink in both directions, including volumes above 100%; a change made on either side is mirrored to the other and the actual read-back levels are remembered so clamped hardware cannot loop.
- **Windows**: mutes the system default output, captures it, and sends equalized audio to another output. At least two outputs are required, and the default output is the capture side so it is not listed as a target. If the Windows default is a headset, USB DAC, Bluetooth speaker or display — or cannot mute in hardware — Refect makes another output the system default for capture, keeps the original default as the Refect output, carries its volume/mute across, and restores the original default on exit. That switch is recorded in `%LOCALAPPDATA%\refect\windows-default.txt`, and the held mute in `%LOCALAPPDATA%\refect\silenced.txt`, so the next launch recovers both after a crash or forced termination. Outputs use Windows friendly names plus form-factor and transport hints (USB/Bluetooth), and one bad endpoint or app session is skipped instead of hiding the other outputs. Normal exit restores mute state and the original default. The engine runs at the capture endpoint mix rate (44.1, 48, 88.2 or 96 kHz) so shared-mode capture avoids a Windows sample-rate conversion; playback uses the same rate and Windows converts once only if the playback endpoint differs. System volume keys are followed on the playback output and playback volume/mute drift is reconciled; an unmute of the held capture output only releases a logical mute and never creates one. A device without endpoint volume still plays; system volume mirroring is skipped for it.
- **macOS**: Core Audio process tap captures audio on macOS 14.2+ using a single output. The private aggregate device is started with tap auto-start off, waited on until alive, and given only the tap streams as active inputs; launch requires system audio recording permission and packages are not notarized. App volume resets to 100% after restart. System default output volume and mute are mirrored to Refect's selected playback output when they differ, and playback-output volume/mute drift is reconciled.

## Headset noise control (Linux)

The session runs a lightweight background worker that follows the selected hardware output. No vendor app is needed: the worker talks directly to the connected headset over BlueZ's kernel sockets and only exposes the control when the device confirms both identity and capabilities.

- **AirPods and Beats**: Apple Accessory Protocol over L2CAP PSM 0x1001. The worker completes the handshake, requests notifications and features, waits for the startup dump and gates modes on the reported model number. AirPods Pro, Pro 2, Pro 3, AirPods 4 (ANC), AirPods 5, AirPods Max 1 and AirPods Max 2 expose Off, Noise cancelling and Transparency; Pro 2/3, AirPods 4 (ANC), AirPods 5 and AirPods Max 2 also expose Adaptive. ANC-capable Beats models identified from the Bluetooth product ID expose Off, Noise cancelling and Transparency (Beats Studio3 only Off and Noise cancelling). Non-ANC AirPods/Beats and unknown models show nothing. The link stays open to receive stem-press changes; stale reports around a mode switch are ignored briefly.
- **Sony**: MDR v1/v2 ambient-sound control over RFCOMM SPP, with the RFCOMM channel resolved through an SDP query for the Sony service UUID. Exposes Off, Noise cancelling and Transparency and preserves the ambient level.
- **Bose**: BMAP over RFCOMM. Profiles are selected from the Bluetooth product ID: QC35/QC35 II ANR (Off/ANC), NC 700 CNC with an ANC flag (Off/ANC/Transparency), QC45/QuietComfort Headphones/QC Earbuds preset modes (ANC/Transparency), and QC Ultra 2/QC Ultra Earbuds 2 AudioSettings (Off/ANC/Transparency).
- **Anker Soundcore**: RFCOMM packet protocol (state request and sound-mode set), with the channel found through SDP or probed when no record is cached. Exposes Off, Noise cancelling and Transparency.
- **Samsung Galaxy Buds**: RFCOMM framed protocol with CRC-16/XMODEM, channel resolved through SDP. The extended status frame supplies the current mode and `0x79` sets Off, Noise cancelling or Transparency; original Galaxy Buds and Buds+ (no ANC) are hidden.

The worker owns all sockets and never blocks the session or UI; mode commands run on the worker and confirm or read back the mode where the headset answers (AirPods reports arrive asynchronously and stale echoes around a switch are ignored). The status payload gains a `noise_control` object only while a supported headset is selected (`device`, `family`, `mode`, `modes`), so the interface renders the panel only for users whose selected output has the capability. Other platforms keep the same API but report no device.

## Status mirror

The session thread writes `status.json` atomically only when state changes, under `$XDG_CACHE_HOME/refect/` (`~/.cache/refect/`) on Linux and macOS or `%LOCALAPPDATA%\refect\` on Windows.

Beyond core fields (`engine`, `preset`, `bypass`, `auto_preamp`, `auto_output`, `output`, `outputs`, `apps`, `library`, `autoload`, `appearance`), the status payload includes:

- `error`: current highest-priority error or `null`
- `linked`: whether the current output is linked to the open preset
- `creating`: whether preset creation is open
- `look`: saved appearance and equalizer display settings
- `noise_control`: `{ device, family, mode, modes }` while the selected output is a supported headset, else `null`
- `preset_list`: `{ filter, sort, compact, shown, counts }` (`shown` holds each displayed item's `index` field from `library[]` in display order)
- `library[]`: includes `file`, `catalog_id`, and `preamp`
- `preset.opened`: counter incremented when another preset is opened (saving the current preset as a copy does not increment it)

## IPC and CLI

- **Linux**: `$XDG_RUNTIME_DIR/refect.sock`, fallback `/tmp/refect-<uid>.sock`
- **macOS**: `refect/refect.sock` under `getconf DARWIN_USER_CACHE_DIR`, restricted to the current user
- **Windows**: named pipe `\\.\pipe\refect-<user SID>` restricted to the current user
- **Protocol**: one JSON request per line, one JSON reply per line. In addition to `refect-cli` subcommands, the channel accepts direct `settings`, `preset-list`, and `autoload` JSON requests. See [CLI.html](CLI.html).

## Presets

- Saved presets live in `$XDG_CONFIG_HOME/refect/presets/` (`~/.config/refect/presets/`) on Linux and macOS or `%APPDATA%\refect\presets\` on Windows.
- The sidebar searches by name or group and includes an options menu with `Show`, `Sort`, and `Rows` (`Compact` and `Detailed`).
- **New preset** offers a name field and starting points (`Start flat`, `Copy current`, `Import file`) and opens the full curve, faders, spatial audio row, and filter controls straight away. There is no separate Bands table tab or setup toggle.
- Online OPRA results load in batches of 100 via **Show 100 more**. Installed online presets store an optional `catalog_id` field to identify their catalog record.
- Deleting a saved preset requires confirmation. Exports default to EasyEffects JSON.

## Appearance and themes

- Settings is a single page with Appearance, Equalizer, Presets, and About sections.
- A searchable ribbon gallery lists `Default` and 46 named themes (`Vercel` on first run). When a named theme is active, the accent row shows its color and `From <theme>`.
- Interface fonts are `Sans` and `Mono`; headings use Doto and controls use the dotted icon set. `Omarchy` color scheme appears only on Linux and follows the active Omarchy theme live.
- Window surfaces use flat theme colors without glow or gradients. See [THEMES.html](THEMES.html).
- Windows and macOS keep the native window frame (shadow, resize edges and window-manager integration) with a hidden title bar whose controls Refect draws itself: app-styled caption keys on Windows and three lights on macOS, present in both the full and mini windows. Title rows use NSH's `windowDrag` for moving and double-click maximize/zoom, and every control carries `windowControl` + `windowDrag: false` so the platform hit-tests it as the real system button (including Windows 11 Snap Layouts and assistive activation). Linux keeps its desktop/GTK decorations.

## Responsive layout and motion

- Wide windows show the collapsible preset sidebar with color-coded groups, counts, an active-preset marker, and hover curve preview; secondary controls appear on hover or focus.
- **Mini mode** keeps the same equalizer screen in a freely resizable floating window starting at 420×240 (minimum 320×200) instead of a separate compact layout. The normal responsive layout adapts to every size — sidebar drawer below 1100 px, wrapped faders and controls, compact padding/gaps below 520 px wide or 380 px tall, and scrolling for the remaining content. The header mini button toggles between compact and full, restoring the previous full size and place; on Windows and macOS the compact window remembers its last size/placement during the session, keeps caption keys/traffic lights in their native positions, and offers a keep-on-top toggle. On Linux/Hyprland the previous full size and place are restored when leaving mini mode.
- A **command palette** (`Ctrl/Cmd+K`) and keyboard shortcut sheet (`?`) expose navigation, preset, output, theme, and EQ actions; band/preamp edits have undo/redo.
- Below 1100 px width, the sidebar becomes a floating drawer and preset actions (revert, save as copy, export) move into an overflow menu. When the docked sidebar leaves less room for the header, the preset title stacks above the output, bypass and A/B controls so long preset names never collide with them. The full window minimum is 480×560; the mini/full app remains usable down to 320×200 with scrolling.
- Switching presets morphs the curve continuously; hovering a preset splits a preview curve from the active curve and folds it back on leave; a halo around each band point grows and shrinks with its band level; bypass flattens the curve. Dotted spectrum columns, sidebar group collapse, active-preset breathing marker, palette fade, toast rise, and menu transitions use the NSH animation system and respect reduced motion.

## Install

On Linux, `./install.sh` packages the app to `~/.local/share/refect/app`, links `refect` and copies `refect-cli` into `~/.local/bin`, and installs icons, launcher, and agent skill. `REFECT_ICON=dark ./install.sh` selects the espresso dark icon variant; both light and dark Cream & Persimmon assets live in `assets/`.

## Tests and screenshots

- Type check: `nsh check`
- UI tests: `nsh test App.test.tsx`
- Rust tests: `cargo test -p refect-core -p refect-dsp -p refect-audio -p refect-cli -p refect-native`
- Screenshots: `nsh test shots.test.tsx --target windows` (uses fixed data in `test/` for main, settings, narrow, and theme shots; the preset library shot fetches the live online catalog and fails offline)
