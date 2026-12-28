---
layout: default
title: Themes
---

# Themes and appearance

Refect has two independent appearance choices:

1. **Color scheme**: `System`, `Dark`, `Light`, or `Omarchy` (Linux only).
2. **Theme**: `Default` or one of 46 named themes, available in every color scheme except Omarchy. `Vercel` is active on first run.

Changing a theme does not change the color scheme, and changing the color scheme does not change the theme.

## Color scheme

| Scheme | Behavior |
| --- | --- |
| `System` | Follows the desktop light/dark preference. The selected theme (`Vercel` on first run) supplies its palette; `Default` uses the built-in palette and chosen accent. |
| `Dark` | Always uses the dark palette. |
| `Light` | Always uses the light palette. |
| `Omarchy` | Linux only. Follows the active Omarchy theme (`~/.local/state/omarchy/current/theme/colors.toml`) live, sharing its accent, surfaces, and status colors. |

Omarchy mode hides the theme gallery and accent swatches and uses the theme's own accent.

## Extra themes

When the color scheme is not Omarchy, the single-page Settings view shows a searchable theme ribbon gallery listing `Default` and 46 named themes:

- `Default` — uses the built-in light/dark palette with your chosen accent (`Amber`, `Blue`, `Teal`, or `Rose`).
- 46 named themes — each provides light and dark variants and its own accent. While a named theme is active, the accent row shows its color and `From <theme>`.

`Vercel` is selected on first run and restored by **Reset to defaults**.

![Appearance settings with the extra theme picker open](images/appearance.png)

### Theme list

The 46 extra themes are:

Alabaster, AMOLED, Aura, Ayu, Carbonfox, Catppuccin, Catppuccin Frappe,
Catppuccin Macchiato, Cobalt2, Cursor, Cyberdream, Dracula, Dune, E-Ink, Espresso,
Everforest, Flexoki, GitHub, Gruvbox, Kanagawa, Lucent Orng, Material, Matrix, Mercury,
Modus, Monokai, Night Owl, Nord, One Dark, One Dark Pro, Orng, Osaka Jade, Oxocarbon,
Palenight, Poimandres, Rose Pine, Sakura, Shades of Purple, Solarized, Synthwave '84,
Tokyonight, Vercel, Vesper, VS Code, Witch Hazel, Zenburn.

Ids are the lowercase slugs used in `theme_pack` (shown in parentheses):
`alabaster`, `amoled`, `aura`, `ayu`, `carbonfox`, `catppuccin`,
`catppuccin-frappe`, `catppuccin-macchiato`, `cobalt2`, `cursor`, `cyberdream`,
`dracula`, `dune`, `eink`, `espresso`, `everforest`, `flexoki`, `github`,
`gruvbox`, `kanagawa`, `lucent-orng`, `material`, `matrix`, `mercury`,
`modus`, `monokai`, `nightowl`, `nord`, `one-dark`, `onedarkpro`, `orng`,
`osaka-jade`, `oxocarbon`, `palenight`, `poimandres`, `rosepine`, `sakura`,
`shadesofpurple`, `solarized`, `synthwave84`, `tokyonight`, `vercel`, `vesper`,
`vscode`, `witchhazel`, `zenburn`.

The palette data lives in `crates/refect-core/src/themes.rs`. Each theme stores light and dark surface, text, accent, and status colors along with preview strip colors used by the gallery.

### Preview strips

Each entry in the theme gallery displays a five-band color strip showing the theme's page background, panel surface, raised surface, and accent/preview tones so themes can be compared at a glance.

### Applying an extra theme

![Matrix extra theme applied](images/themes-matrix.png)

A named theme replaces the window's color roles: page, panel, raised surfaces, borders, text, controls, accent, and status colors. The desktop window uses flat theme surfaces without glow or gradients.

## Language

Settings → Appearance → Language offers 31 languages by native name, plus **System** (the default). System follows the desktop's preferred languages in order, resolving regional tags to the closest translation (`ja-JP` → `ja`, `pt-BR` → `pt`, `zh-TW` → Traditional Chinese). Arabic, Hebrew and Persian switch the layout to right-to-left.

Translations are JSON dictionaries in `locales/` with the same keys as `locales/en.json`; regional aliases such as `no` and `zh-TW` are kept for system matching and hidden from the picker. Add a new locale by copying `locales/en.json`, translating the `copy` values (keeping every `%{placeholder}` intact), saving it under its BCP 47 tag, and adding its native name to the picker map in `src/settings.tsx`.

## Other appearance controls

- **Accent**: `Amber`, `Blue`, `Teal`, or `Rose` when using `Default`; displays the theme's accent and `From <theme>` when a named theme is active.
- **Font**: `Sans` or `Mono`.
- **Text size**: `Small`, `Default`, or `Large`.
- **Equalizer**: toggles for `Grid`, `Preamp line`, `Curve fill`, `Spectrum`, spectrum style (`Bars`, `Line`, `Mirror`, `Dots`), and `Auto preamp`.
- **Sidebar animation**: toggles animated sidebar and drawer transitions.
- **Reduced motion**: follows the system reduced-motion preference.
- **System blur**: on Linux, when Hyprland/Omarchy blur is enabled, window surfaces turn translucent so the desktop blurs behind the app; when blur is off the window stays opaque. macOS uses the system material when transparency is enabled.
- Older settings files may still contain `corner` and `app_style`; Refect keeps reading them for compatibility, while the appearance controls are no longer shown.

## Appearance data contract

`refect-cli --json appearance` exposes the JSON produced by `crates/refect-core/src/appearance.rs` (colors use `#aarrggbb`, alpha first); `refect-cli appearance` prints a text summary:

- `dark`: resolved light/dark flag
- `theme`: `system` | `dark` | `light` | `omarchy`
- `theme_pack`: empty for Default, otherwise the theme id
- `theme_pack_name`: `Default` or the display name
- `accent_choice`, `corner`/`corner_factor`, `app_style`, `font`, `text_size`/`text_scale`,
  `user_scale`, `ui_scale`, `reduced_motion`
- `colors`: resolved hex colors (`bg`, `page`, `rail`, `panel`, `panel_hi`,
  `border`, `border_soft`, `text`, `muted`, `faint`, `accent`, `accent_text`, `accent_soft`, `accent_wash`, `accent_line`,
  `switch_on`, `on_knob`, `hover`, `press`, `track`, `knob`, `fill_neutral`,
  `ok`, `warn`, `err`, `ink`)
