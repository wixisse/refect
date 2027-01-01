---
layout: default
title: Command line
---

# refect-cli

`refect-cli` talks to the running Refect app over a local control channel (a Unix socket on Linux and macOS, or a named pipe on Windows; see [Transport](#transport)) and also works offline for preset files. Add `--json` anywhere for machine-readable output: `{"ok":true,"data":...}` or `{"ok":false,"error":"..."}`.

Run `refect-cli --help` for the built-in summary.

This CLI reference is also available in the [Refect documentation website](index.html). For preset schemas and examples, see [JSON and preset files](JSON.html) and the [preset guide](PRESETS.html). If you want an AI assistant to use these commands, install the [AI skill](AI.html).

## Transport

- **Linux**: Unix socket at `$XDG_RUNTIME_DIR/refect.sock`, or `/tmp/refect-<uid>.sock` when `XDG_RUNTIME_DIR` is unset.
- **macOS**: Unix socket at `refect/refect.sock` under the per-user cache directory (`getconf DARWIN_USER_CACHE_DIR`), accessible only to the current user.
- **Windows**: named pipe `\\.\pipe\refect-<user SID>`, accessible only to the current user.
- Protocol: one JSON request per line, one JSON reply per line.
- Live commands fail when Refect is not running. Use `refect-cli open` to launch Refect detached, or bring its window to the front if it is already running (including when minimized to the tray).
- State-changing commands return the full status object.
- The running app mirrors status atomically on change to `$XDG_CACHE_HOME/refect/status.json` (`~/.cache/refect/status.json`) on Linux and macOS, or `%LOCALAPPDATA%\refect\status.json` on Windows.

## Live control

```sh
refect-cli status                         # engine, preset, bands, outputs, apps
refect-cli appearance                     # text summary of appearance (use --json for full fields)
refect-cli presets                        # installed AutoEQ + saved presets
refect-cli catalog                        # bundled AutoEQ catalog + install state
refect-cli install "Sennheiser HD 600"    # install AutoEQ preset into the app
refect-cli remove "Sennheiser HD 600"     # hide/remove AutoEQ preset from the app
refect-cli preset "HD 600"                # select by exact or unique substring
refect-cli rescan                         # reload preset files from disk
refect-cli bypass on                      # compare against unprocessed sound
refect-cli spatial on                     # enable spatial audio
refect-cli spatial mode 8d               # crossfeed, wide, room, 3d, binaural, upmix, concert, 8d or quad
refect-cli spatial space big-hall         # studio, small-room, big-hall, cathedral (Room, 3D, Upmix, Concert)
refect-cli spatial amount 65              # intensity 0-200
refect-cli spatial bass 120               # Bass mono cutoff 10-800 Hz, or off
refect-cli spatial angle 45               # Binaural angle 15-90 degrees
refect-cli spatial delay 0.3              # Crossfeed delay 0.05-2.00 ms
refect-cli spatial tone 700               # Crossfeed tone 200-6000 Hz
refect-cli spatial focus 500              # Wide focus 20-2000 Hz
refect-cli spatial center 100             # Wide center 0-200%
refect-cli spatial decay 150              # Room decay 20-400%
refect-cli spatial damping 50             # Room damping 0-100%
refect-cli spatial width 100              # Room width 0-200%
refect-cli spatial diffusion 100          # Room/Concert all-pass diffusion 0-200%
refect-cli spatial speed 0.2              # 3D speed 0.02-1.50 Hz
refect-cli spatial sway 100               # 3D sway 0-200%
refect-cli spatial air 100                # 3D/binaural air 0-200%
refect-cli spatial elevation 100          # 3D elevation layer 0-200%
refect-cli spatial 3d-depth 100           # 3D reflection depth 0-200%
refect-cli spatial binaural-depth 100     # Binaural depth 0-200%
refect-cli spatial upmix-width 100        # Upmix width 0-200%
refect-cli spatial upmix-height 100       # Upmix height 0-200%
refect-cli spatial upmix-depth 100        # Upmix depth 0-200%
refect-cli spatial concert-width 140      # Concert stage width 0-200%
refect-cli spatial concert-height 120     # Concert height ambience 0-200%
refect-cli spatial concert-depth 120      # Concert reflection depth 0-200%
refect-cli spatial 8d-pattern circle     # 8D orbit: circle, figure-8 or spiral
refect-cli spatial 8d-rate 0.125         # 8D/Quad orbit speed 0.02-1.5 Hz
refect-cli spatial 8d-depth 100          # 8D/Quad orbit width 0-200%
refect-cli spatial 8d-room 35            # 8D/Quad room ambience 0-100%
refect-cli ab                             # start an A/B comparison, or toggle between the slots
refect-cli ab a                           # put slot A up (starts the comparison, b likewise)
refect-cli ab stop                        # end the comparison
refect-cli ab --match off                 # play both slots at their own loudness
refect-cli reset                          # discard edits to the selected preset
refect-cli reset "HD 600"                 # discard edits for one preset
refect-cli revert "HD 600"                # alias for reset on that preset
refect-cli preamp -6                      # -24..24 dB
refect-cli auto-preamp on                 # trim preamp to curve peak (20 Hz-20 kHz, min -24 dB)
refect-cli autoload "HD 600"              # autoload for the current output
refect-cli autoload off                   # unlink the current output
refect-cli autoload clear                 # remove every autoload link
refect-cli band 2 --freq 105 --gain 4 --q 0.7 --type lo-shelf
refect-cli outputs                        # hardware outputs (* = current)
refect-cli output "Built-in Speaker"
refect-cli output next                    # cycle hardware outputs
refect-cli output auto on                 # switch to new headphones, return when they leave
refect-cli output auto off
refect-cli noise anc                      # headset noise mode: off, anc, transparency or adaptive (when supported)
refect-cli apps                           # app streams with ids
refect-cli app-volume 42 60               # 0..100 percent
refect-cli app-mute 42 on                 # or without on/off to toggle
refect-cli save "My tuning"               # save working copy as a My preset
refect-cli open                           # launch Refect, or open its window if already running
```

Band types: `bell`, `lo-shelf`, `hi-shelf`, `lo-pass`, `hi-pass`, `bandpass`, `notch`, `allpass`, `off` (JSON kinds: `Peaking`, `LowShelf`, `HighShelf`, `LowPass`, `HighPass`, `BandPass`, `Notch`, `AllPass`, `Off`). Ranges: frequency 20..20000 Hz, gain -24..24 dB, Q 0.1..20, 10 bands total.

## Offline preset commands

These work with the app closed and notify a running app to rescan:

```sh
refect-cli create "Bass lift" --preamp -5 --band 60,4,0.7,lo-shelf --band 250,-1.5
refect-cli import ~/Downloads/AutoEq.txt "My headphones" --select
refect-cli import eq.json "From EasyEffects" --select
refect-cli show "Bass lift"                 # Refect JSON
refect-cli export "Bass lift" out.json      # EasyEffects-compatible JSON
refect-cli export "Bass lift" out.json --raw
refect-cli delete "Bass lift"
```

- `create` accepts repeated `--band freq,gain[,q[,kind]]`; missing bands are filled as 0 dB `Peaking` filters.
- `import` sniffs AutoEQ ParametricEQ text, EasyEffects JSON or Refect JSON and refuses to overwrite AutoEQ presets; only saved "My presets" with the same name are replaced. Imported preset files are capped at 4 MB and must be UTF-8.
- Saved presets are stored as `<slug>.json` under `$XDG_CONFIG_HOME/refect/presets/` (`~/.config/refect/presets/`) on Linux and macOS, or `%APPDATA%\refect\presets\` on Windows.

## Requests without a subcommand

The local control channel accepts these JSON requests directly, even though `refect-cli` has no dedicated subcommand for them:

- `{"cmd":"settings","set":{...}}` — updates appearance and equalizer display fields. Changes are written only if every field in `set` is valid.
- `{"cmd":"spatial","set":{"enabled":true,"mode":"room","space":"big-hall","amount":65,"bass_cutoff":120}}` — updates any subset of spatial settings (`mode`: `crossfeed`, `wide`, `room`, `3d`, `binaural`, `upmix`, `concert`, `8d`, `quad`; mode fields `crossfeed_delay_ms`, `crossfeed_tone_hz`, `wide_focus_hz`, `wide_center`, `room_decay`, `room_damping`, `room_width`, `room_diffusion`, `three_d_rate_hz`, `three_d_sway`, `three_d_air`, `three_d_elevation`, `three_d_depth`, `binaural_angle`, `binaural_depth`, `upmix_width`, `upmix_height`, `upmix_depth`, `concert_width`, `concert_height`, `concert_depth`, `orbit_pattern`, `eight_d_rate_hz`, `eight_d_depth`, `eight_d_room`) atomically; rejected changes leave all settings untouched.
- `{"cmd":"preset-list","filter":...,"sort":...,"compact":...}` — updates sidebar preset list options. At least one field must be provided.
- `{"cmd":"autoload","output":"<name>","off":true}` — removes the autoload link for the named output, or for the current output when `output` is omitted.
- `{"cmd":"noise-mode","mode":"anc"}` — sets the selected output headset's noise mode (`off`, `anc`, `transparency`, `adaptive`); fails unless `status.noise_control` reports that mode as supported.
- `{"cmd":"ping"}` — checks whether Refect is listening and returns `{"ok":true,"data":{"pong":true,"pid":<pid>}}` with the running process ID.
- `{"cmd":"autoload","open":true}` — links the currently open preset to the current output.

## Appearance data

`refect-cli appearance` prints a text summary; `refect-cli --json appearance` (and `status.appearance`) returns:

```json
{
  "dark": true,
  "theme": "system",
  "theme_pack": "vercel",
  "theme_pack_name": "Vercel",
  "accent_choice": "amber",
  "corner": "sharp",
  "corner_factor": 0.4,
  "font": "sans",
  "text_size": "default",
  "text_scale": 1.0,
  "user_scale": 1.0,
  "ui_scale": 1.0,
  "reduced_motion": false,
  "colors": {
    "bg": "#...", "page": "#...", "rail": "#...", "panel": "#...", "panel_hi": "#...",
    "border": "#...", "border_soft": "#...", "text": "#...", "muted": "#...",
    "faint": "#...", "accent": "#...", "accent_text": "#...",
    "accent_soft": "#...", "accent_wash": "#...", "accent_line": "#...", "switch_on": "#...",
    "on_knob": "#...", "hover": "#...", "press": "#...", "track": "#...",
    "knob": "#...", "fill_neutral": "#...",
    "ink": "#...", "ok": "#...", "warn": "#...", "err": "#..."
  }
}
```

Colors are `#aarrggbb` (alpha first) generated by `crates/refect-core/src/appearance.rs`. `theme` is one of `system`, `dark`, `light`, `omarchy`; `theme_pack` is `vercel` on first run, empty for Default, or the id of an extra theme (for example `dracula` or `nightowl`).

## Environment and files

| Platform | Config and presets | Status cache | Control channel |
| --- | --- | --- | --- |
| Linux | `$XDG_CONFIG_HOME/refect` (`~/.config/refect`) | `$XDG_CACHE_HOME/refect/status.json` (`~/.cache/refect/status.json`) | `$XDG_RUNTIME_DIR/refect.sock` (fallback `/tmp/refect-<uid>.sock`) |
| macOS | `$XDG_CONFIG_HOME/refect` (`~/.config/refect`) | `$XDG_CACHE_HOME/refect/status.json` (`~/.cache/refect/status.json`) | `refect/refect.sock` under `getconf DARWIN_USER_CACHE_DIR` (user-only) |
| Windows | `%APPDATA%\refect` | `%LOCALAPPDATA%\refect\status.json` | `\\.\pipe\refect-<user SID>` |

Config directories hold `settings.json` and the `presets/` folder. On Linux and macOS, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and (on Linux) `XDG_RUNTIME_DIR` are respected.
