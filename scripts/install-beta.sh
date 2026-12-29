#!/usr/bin/env bash
# Build and install the Refect Beta side by side with stable Refect on Linux.
# Stable Refect (refect, refect-cli, ~/.local/share/refect) is left untouched.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
APP_ID="io.github.wixisse.refect.beta"
ICON_STYLE="${REFECT_BETA_ICON:-light}"
case "$ICON_STYLE" in
  light) ICON_PREFIX="refect" ;;
  dark) ICON_PREFIX="refect-dark" ;;
  *) echo "REFECT_BETA_ICON must be light or dark." >&2; exit 1 ;;
esac
APP_PARENT="$DATA_DIR/refect-beta"
APP_DIR="$APP_PARENT/app"
CLI_PATH="$APP_PARENT/refect-cli"

command -v nsh >/dev/null 2>&1 || { echo "nsh not found on PATH. Install NSH 0.11.0 first." >&2; exit 1; }
command -v cargo >/dev/null 2>&1 || { echo "cargo not found on PATH. Install Rust stable first." >&2; exit 1; }
command -v git >/dev/null 2>&1 || { echo "git not found on PATH." >&2; exit 1; }

VERSION="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$ROOT/nsh.json" | head -n 1)"
[ -n "$VERSION" ] || { echo "Could not read the version from nsh.json." >&2; exit 1; }

echo "Building Refect Beta $VERSION from source in $ROOT ..."
(cd "$ROOT" && git submodule update --init --depth 1)
(cd "$ROOT" && nsh package --target linux .)
(cd "$ROOT" && cargo install --locked --force --path "$ROOT/crates/refect-cli" --root "$ROOT/.nsh/cli")
PKG_DIR="$ROOT/.nsh/out/Refect Beta"
[ -x "$PKG_DIR/RefectBeta" ] || { echo "nsh package did not produce .nsh/out/Refect Beta/RefectBeta." >&2; exit 1; }

# Seed beta settings/presets from stable on first install so it opens with your library.
if [ ! -d "$CONFIG_DIR/refect-beta" ] && [ -d "$CONFIG_DIR/refect" ]; then
  cp -R "$CONFIG_DIR/refect" "$CONFIG_DIR/refect-beta"
  echo "Copied stable settings and presets into $CONFIG_DIR/refect-beta"
fi

mkdir -p "$APP_PARENT" "$BIN_DIR"
rm -rf "$APP_DIR.new" "$APP_DIR.old"
cp -R "$PKG_DIR" "$APP_DIR.new"
[ ! -d "$APP_DIR" ] || mv "$APP_DIR" "$APP_DIR.old"
mv "$APP_DIR.new" "$APP_DIR"
rm -rf "$APP_DIR.old"
install -Dm755 "$ROOT/.nsh/cli/bin/refect-cli" "$CLI_PATH"
# Swap the bundle icon when the dark variant is requested; light is packaged by default.
install -Dm644 "$ROOT/assets/$ICON_PREFIX-256.png" "$APP_DIR/io.github.wixisse.refect.beta.png"

# Wrappers mark this build as the beta channel so it keeps its own settings,
# cache, lock and control socket and can run alongside stable Refect.
cat > "$BIN_DIR/refect-beta" <<EOF
#!/bin/sh
export REFECT_CHANNEL=beta
exec "$APP_DIR/RefectBeta" "\$@"
EOF
chmod 755 "$BIN_DIR/refect-beta"
cat > "$BIN_DIR/refect-beta-cli" <<EOF
#!/bin/sh
export REFECT_CHANNEL=beta
exec "$CLI_PATH" "\$@"
EOF
chmod 755 "$BIN_DIR/refect-beta-cli"

# Icons and launcher with a beta app id so it sits beside Refect in the app menu.
install -Dm644 "$ROOT/assets/$ICON_PREFIX.svg" "$DATA_DIR/icons/hicolor/scalable/apps/$APP_ID.svg"
for size in 16 22 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT/assets/$ICON_PREFIX-$size.png" "$DATA_DIR/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
done
mkdir -p "$DATA_DIR/applications"
rm -f "$DATA_DIR/applications/refect-beta.desktop"
cat > "$DATA_DIR/applications/$APP_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Refect Beta
GenericName=Audio Equalizer (Beta)
Comment=10-band parametric equalizer - next beta build
Exec="$BIN_DIR/refect-beta"
Icon=$APP_ID
Terminal=false
Categories=AudioVideo;Audio;
Keywords=equalizer;audio;pipewire;headphones;beta;
StartupWMClass=$APP_ID
EOF
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi

echo ""
echo "Refect Beta $VERSION is installed alongside stable Refect."
echo "  App:      $APP_DIR"
echo "  Commands: $BIN_DIR/refect-beta, $BIN_DIR/refect-beta-cli"
echo "  Launcher: Refect Beta in your applications menu ($ICON_STYLE icon)"
echo "  Data:     $CONFIG_DIR/refect-beta (channel isolated)"
echo "Stable Refect (refect, refect-cli) was not changed."
