#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"

DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
APP_DIR="$DATA_DIR/refect/app"

command -v nsh >/dev/null 2>&1 || { echo "nsh not found on PATH. Install NSH CLI first." >&2; exit 1; }

echo "Building Refect (release)..."
cd "$ROOT"
git submodule update --init --depth 1
nsh package --target linux .
cargo install --locked --force --path "$ROOT/crates/refect-cli" --root "$ROOT/.nsh/cli"

mkdir -p "$(dirname "$APP_DIR")" "$BIN_DIR"
rm -rf "$APP_DIR.new" "$APP_DIR.old"
cp -R "$ROOT/.nsh/out/Refect" "$APP_DIR.new"
[ ! -d "$APP_DIR" ] || mv "$APP_DIR" "$APP_DIR.old"
mv "$APP_DIR.new" "$APP_DIR"
rm -rf "$APP_DIR.old"
ln -sfn "$APP_DIR/Refect" "$BIN_DIR/refect"
install -Dm755 "$ROOT/.nsh/cli/bin/refect-cli" "$BIN_DIR/refect-cli"
echo "Installed refect and refect-cli to $BIN_DIR"

# App icon (hicolor theme) and desktop launcher pointing at the installed binary.
install -Dm644 "$ROOT/assets/refect.svg" "$DATA_DIR/icons/hicolor/scalable/apps/refect.svg"
for size in 16 22 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT/assets/refect-$size.png" "$DATA_DIR/icons/hicolor/${size}x${size}/apps/refect.png"
done
mkdir -p "$DATA_DIR/applications"
rm -f "$DATA_DIR/applications/refect.desktop"
cat > "$DATA_DIR/applications/io.github.wixisse.refect.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Refect
Comment=Parametric equalizer
Exec="$BIN_DIR/refect"
Icon=refect
Terminal=false
Categories=AudioVideo;Audio;
StartupWMClass=io.github.wixisse.refect
EOF
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
echo "Installed app icon, desktop launcher and preset skill"

# The agent skill for operating Refect with refect-cli.
install -Dm644 "$ROOT/skills/refect/SKILL.md" "$CONFIG_DIR/opencode/skills/refect/SKILL.md"

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: $BIN_DIR is not on PATH; add it to run refect and refect-cli directly." ;;
esac
