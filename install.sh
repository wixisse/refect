#!/bin/sh
# Refect installer for Linux and macOS.
#
# From the web (Linux x86_64/aarch64, macOS Intel/Apple Silicon):
#   curl -fsSL https://wixisse.github.io/refect/install.sh | sh
#
# From a Refect git checkout on Linux (builds from source, installs refect-cli):
#   ./install.sh
#   REFECT_ICON=dark ./install.sh    # espresso dark app icon
#
# Options: --version VERSION, -h | --help. Environment overrides are listed
# in --help. The script is POSIX sh and never reads from stdin.

set -eu
umask 022

REPO="wixisse/refect"
SITE_URL="https://wixisse.github.io/refect"
DEFAULT_MANIFEST_URL="https://github.com/${REPO}/releases/latest/download/latest.json"
APP_ID="io.github.wixisse.refect"

TMP_DIR=""
STAGE_DIR=""
cleanup() {
  [ -z "${TMP_DIR:-}" ] || rm -rf "$TMP_DIR"
  [ -z "${STAGE_DIR:-}" ] || rm -rf "$STAGE_DIR"
}
trap cleanup EXIT HUP INT TERM

say() { printf '%s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
err() { printf 'error: %s\n' "$*" >&2; }
die() { err "$*"; exit 1; }

has() { command -v "$1" >/dev/null 2>&1; }

usage() {
  cat <<EOF
Refect installer for Linux and macOS

Usage:
  curl -fsSL $SITE_URL/install.sh | sh
  curl -fsSL $SITE_URL/install.sh | sh -s -- --version 0.4.10
  ./install.sh          from a Refect git checkout on Linux (builds from source)

Options:
  --version VERSION     Install a specific release (for example 0.4.10 or v0.4.10)
  -h, --help            Show this help

Environment:
  REFECT_VERSION        Same as --version
  REFECT_MANIFEST_URL   Use another latest.json manifest (mirrors, testing)
  BIN_DIR               Linux: directory for the refect command (default: ~/.local/bin)
  XDG_DATA_HOME         Linux: user data directory (default: ~/.local/share)
  REFECT_ICON           Source builds: light (default) or dark app icon
  REFECT_APP_DIR        macOS: folder that will contain Refect.app
                        (default: /Applications when writable, otherwise ~/Applications)

A release install downloads the official GitHub release archive, checks its
SHA-256 checksum from the release manifest, and installs without admin rights.
EOF
}

OPT_VERSION=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version)
      [ $# -ge 2 ] || die "--version needs a value"
      OPT_VERSION="$2"
      shift 2
      ;;
    --version=*)
      OPT_VERSION="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1 (try --help)"
      ;;
  esac
done
VERSION="${OPT_VERSION:-${REFECT_VERSION:-}}"

# Where is this script? A piped run has $0 = sh, so no repo is assumed.
SCRIPT_DIR=""
case "${0##*/}" in
  sh|bash|dash|ash|zsh|-sh) ;;
  *)
    if [ -f "$0" ]; then
      SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd) || SCRIPT_DIR=""
    fi
    ;;
esac
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/nsh.json" ] && [ -f "$SCRIPT_DIR/Cargo.toml" ] && [ -f "$SCRIPT_DIR/App.tsx" ] && [ -d "$SCRIPT_DIR/crates/refect-cli" ]; then
  IS_LOCAL_CHECKOUT=1
else
  IS_LOCAL_CHECKOUT=0
fi

OS="$(uname -s 2>/dev/null || true)"
HOST_ARCH="$(uname -m 2>/dev/null || true)"

fetch() {
  fetch_url="$1"
  fetch_dest="$2"
  if has curl; then
    curl -fsSL --retry 3 --retry-delay 2 --connect-timeout 20 -o "$fetch_dest" "$fetch_url"
  elif has wget; then
    wget -q --tries=3 --timeout=20 -O "$fetch_dest" "$fetch_url"
  else
    die "curl or wget is required to download Refect."
  fi
}

sha256_of() {
  if has sha256sum; then
    sha256sum "$1" | awk '{print $1}'
  elif has shasum; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif has openssl; then
    openssl dgst -sha256 "$1" | awk '{print $NF}'
  else
    return 1
  fi
}

write_linux_desktop_file() {
  desktop_dir="$1"
  bin_dir="$2"
  mkdir -p "$desktop_dir"
  rm -f "$desktop_dir/refect.desktop"
  cat > "$desktop_dir/$APP_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Refect
GenericName=Audio Equalizer
Comment=10-band parametric equalizer for PipeWire
Exec="$bin_dir/refect"
Icon=$APP_ID
Terminal=false
Categories=AudioVideo;Audio;
Keywords=equalizer;audio;pipewire;headphones;
StartupWMClass=$APP_ID
EOF
}

refresh_linux_caches() {
  data_dir="$1"
  if has update-desktop-database; then
    update-desktop-database "$data_dir/applications" >/dev/null 2>&1 || true
  fi
  if has gtk-update-icon-cache && [ -d "$data_dir/icons/hicolor" ]; then
    gtk-update-icon-cache -q -t -f "$data_dir/icons/hicolor" >/dev/null 2>&1 || true
  fi
}

check_linux_runtime() {
  binary="$1"
  missing=""
  if has ldd; then
    missing=$(ldd "$binary" 2>/dev/null | awk '/not found/ {print $1}' | sort -u | tr '\n' ' ' | sed 's/ *$//') || missing=""
  fi
  need_tools=""
  has pactl >/dev/null 2>&1 || need_tools="pactl"
  has pipewire >/dev/null 2>&1 || need_tools="${need_tools:+$need_tools, }pipewire"
  if [ -n "$missing" ] || [ -n "$need_tools" ]; then
    warn "some Linux runtime requirements look missing"
    [ -z "$missing" ] || say "  Missing libraries: $missing" >&2
    [ -z "$need_tools" ] || say "  Commands not found: $need_tools" >&2
    say "  Refect needs GTK 4, PipeWire, PipeWire-Pulse and pactl." >&2
    say "  Debian/Ubuntu: sudo apt install libgtk-4-1 pipewire pipewire-pulse pulseaudio-utils" >&2
    say "  Arch:          sudo pacman -S gtk4 pipewire pipewire-pulse libpulse" >&2
    say "  Fedora:        sudo dnf install gtk4 pipewire pipewire-pulseaudio pulseaudio-utils" >&2
  fi
}

# Build and install from a git checkout on Linux. This is the original local
# development install path; it also installs refect-cli and the agent skill.
install_from_source() {
  [ "$OS" = "Linux" ] || die "Building from a checkout with ./install.sh is supported on Linux. On macOS use the release installer: curl -fsSL $SITE_URL/install.sh | sh"
  root="$SCRIPT_DIR"
  bin_dir="${BIN_DIR:-$HOME/.local/bin}"
  data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
  config_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
  app_dir="$data_dir/refect/app"
  icon_style="${REFECT_ICON:-light}"
  case "$icon_style" in
    light) icon_prefix="refect" ;;
    dark) icon_prefix="refect-dark" ;;
    *) die "REFECT_ICON must be light or dark." ;;
  esac

  has nsh || die "nsh was not found on PATH. Install NSH 0.11.0 first: curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.11.0 sh"
  has cargo || die "cargo was not found on PATH. Install Rust stable first."
  has git || die "git was not found on PATH."

  say "Building Refect from source in $root ..."
  (cd "$root" && git submodule update --init --depth 1)
  (cd "$root" && nsh package --target linux .)
  (cd "$root" && cargo install --locked --force --path "$root/crates/refect-cli" --root "$root/.nsh/cli")

  [ -d "$root/.nsh/out/Refect" ] || die "nsh package did not produce .nsh/out/Refect."
  mkdir -p "$data_dir/refect" "$bin_dir"
  rm -rf "$app_dir.new" "$app_dir.old"
  cp -R "$root/.nsh/out/Refect" "$app_dir.new"
  [ ! -d "$app_dir" ] || mv "$app_dir" "$app_dir.old"
  mv "$app_dir.new" "$app_dir"
  rm -rf "$app_dir.old"

  ln -sfn "$app_dir/Refect" "$bin_dir/refect"
  install -Dm755 "$root/.nsh/cli/bin/refect-cli" "$bin_dir/refect-cli"

  # App icon (hicolor theme), metainfo and desktop launcher using the app id.
  [ ! -f "$root/assets/$icon_prefix-256.png" ] || install -Dm644 "$root/assets/$icon_prefix-256.png" "$app_dir/$APP_ID.png"
  install -Dm644 "$root/assets/$icon_prefix.svg" "$data_dir/icons/hicolor/scalable/apps/$APP_ID.svg"
  for size in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "$root/assets/$icon_prefix-$size.png" "$data_dir/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
  done
  write_linux_desktop_file "$data_dir/applications" "$bin_dir"
  refresh_linux_caches "$data_dir"

  # The agent skill for operating Refect with refect-cli.
  install -Dm644 "$root/skills/refect/SKILL.md" "$config_dir/opencode/skills/refect/SKILL.md"

  say ""
  say "Refect (source build) is installed."
  say "  App:      $app_dir"
  say "  Commands: $bin_dir/refect, $bin_dir/refect-cli"
  say "  Launcher: Refect in your applications menu ($icon_style icon)"
  case ":${PATH:-}:" in
    *":$bin_dir:"*) ;;
    *) say "  Note: $bin_dir is not on PATH. Add it with: export PATH=\"$bin_dir:\$PATH\"" ;;
  esac
  say "Launch Refect from your applications menu or run: $bin_dir/refect"
}

install_linux_release() {
  bin_dir="${BIN_DIR:-$HOME/.local/bin}"
  data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
  app_parent="$data_dir/refect"
  app_dir="$app_parent/app"

  mkdir -p "$app_parent" "$bin_dir" || die "Could not create $app_parent and $bin_dir."
  extract_dir="$TMP_DIR/extract"
  mkdir -p "$extract_dir"
  tar -xzf "$archive" -C "$extract_dir" || die "Could not extract the release archive."
  [ -x "$extract_dir/Refect/Refect" ] || die "The archive did not contain Refect/Refect."

  # Recover an interrupted swap before staging the new version.
  if [ -d "$app_dir.old" ] && [ ! -d "$app_dir" ]; then
    mv "$app_dir.old" "$app_dir" || true
  fi
  rm -rf "$app_dir.new" "$app_dir.old"
  cp -R "$extract_dir/Refect" "$app_dir.new" || die "Could not stage Refect in $app_parent."
  chmod 755 "$app_dir.new/Refect" 2>/dev/null || true

  if [ -d "$app_dir" ]; then
    mv "$app_dir" "$app_dir.old" || { rm -rf "$app_dir.new"; die "Could not move the existing Refect install aside."; }
  fi
  if ! mv "$app_dir.new" "$app_dir"; then
    [ ! -d "$app_dir.old" ] || mv "$app_dir.old" "$app_dir"
    die "Could not move the new Refect install into place."
  fi
  rm -rf "$app_dir.old"

  ln -sfn "$app_dir/Refect" "$bin_dir/refect" || die "Could not create $bin_dir/refect."

  if [ -f "$app_dir/$APP_ID.png" ]; then
    install -Dm644 "$app_dir/$APP_ID.png" "$data_dir/icons/hicolor/256x256/apps/$APP_ID.png" || die "Could not install the application icon."
  fi
  if [ -f "$app_dir/$APP_ID.metainfo.xml" ]; then
    install -Dm644 "$app_dir/$APP_ID.metainfo.xml" "$data_dir/metainfo/$APP_ID.metainfo.xml" >/dev/null 2>&1 || true
  fi
  write_linux_desktop_file "$data_dir/applications" "$bin_dir"
  refresh_linux_caches "$data_dir"

  check_linux_runtime "$app_dir/Refect"

  say ""
  say "Refect ${VERSION} is installed."
  say "  App:      $app_dir"
  say "  Command:  $bin_dir/refect"
  say "  Launcher: Refect in your applications menu"
  case ":${PATH:-}:" in
    *":$bin_dir:"*) ;;
    *) say "  Note: $bin_dir is not on PATH. Add it with: export PATH=\"$bin_dir:\$PATH\"" ;;
  esac
  say "Launch Refect from your applications menu or run: $bin_dir/refect"
  say "Refect uses PipeWire and creates its virtual output when it starts."
}

install_macos_release() {
  mac_ver=$(sw_vers -productVersion 2>/dev/null || true)
  [ -n "$mac_ver" ] || die "Could not read the macOS version (sw_vers failed)."
  if ! awk -v v="$mac_ver" 'BEGIN { n=split(v,a,"."); major=a[1]+0; minor=(n>1?a[2]+0:0); exit !(major>14 || (major==14 && minor>=2)) }'; then
    die "macOS 14.2 or newer is required (found $mac_ver)."
  fi

  if [ -n "${REFECT_APP_DIR:-}" ]; then
    dest_parent="$REFECT_APP_DIR"
  elif [ -w /Applications ]; then
    dest_parent="/Applications"
  else
    dest_parent="$HOME/Applications"
  fi
  target="$dest_parent/Refect.app"
  mkdir -p "$dest_parent" || die "Could not create $dest_parent."

  STAGE_DIR="$dest_parent/.refect-install.$$"
  rm -rf "$STAGE_DIR"
  mkdir -p "$STAGE_DIR" || die "Could not write to $dest_parent."
  tar -xzf "$archive" -C "$STAGE_DIR" || die "Could not extract the release archive."
  [ -d "$STAGE_DIR/Refect.app" ] || die "The archive did not contain Refect.app."
  [ -x "$STAGE_DIR/Refect.app/Contents/MacOS/Refect" ] || die "Refect.app is missing its executable."

  backup="$dest_parent/.Refect.app.old.$$"
  rm -rf "$backup"
  if [ -e "$target" ]; then
    mv "$target" "$backup" || die "Could not move the existing Refect.app aside."
  fi
  if ! mv "$STAGE_DIR/Refect.app" "$target"; then
    [ ! -e "$backup" ] || mv "$backup" "$target"
    die "Could not move Refect.app into $dest_parent."
  fi
  rm -rf "$backup"
  rmdir "$STAGE_DIR" 2>/dev/null || true
  STAGE_DIR=""
  xattr -dr com.apple.quarantine "$target" >/dev/null 2>&1 || true

  say ""
  say "Refect ${VERSION} is installed."
  say "  App:  $target"
  say "  Open: open \"$target\""
  say "Notes:"
  say "  - Refect is ad-hoc signed and not notarized. If macOS blocks the first launch,"
  say "    open System Settings > Privacy & Security and choose Open Anyway."
  say "  - Refect asks for System Audio Recording permission on first launch."
}

install_from_release() {
  case "$OS" in
    Linux)
      case "$HOST_ARCH" in
        x86_64|amd64) PLATFORM="linux-x86_64" ;;
        aarch64|arm64|armv8*) PLATFORM="linux-aarch64" ;;
        *) die "Unsupported Linux architecture: ${HOST_ARCH:-unknown}. Releases are available for x86_64 and aarch64." ;;
      esac
      ;;
    Darwin)
      _mac_arch="$HOST_ARCH"
      if [ "$_mac_arch" = "arm64" ]; then
        _mac_arch="aarch64"
      elif [ "$_mac_arch" = "x86_64" ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || printf 0)" = "1" ]; then
        # A Rosetta shell on Apple Silicon: install the native arm64 app.
        _mac_arch="aarch64"
      fi
      case "$_mac_arch" in
        arm64|aarch64) PLATFORM="macos-aarch64" ;;
        x86_64) PLATFORM="macos-x86_64" ;;
        *) die "Unsupported macOS architecture: ${HOST_ARCH:-unknown}. Releases are available for Apple Silicon and Intel." ;;
      esac
      ;;
    *)
      die "Unsupported operating system: ${OS:-unknown}. This installer supports Linux and macOS; on Windows run install.ps1 in PowerShell."
      ;;
  esac

  manifest_url="${REFECT_MANIFEST_URL:-}"
  if [ -z "$manifest_url" ]; then
    if [ -n "$VERSION" ]; then
      case "$VERSION" in
        [vV]*) tag="v${VERSION#?}" ;;
        *) tag="v$VERSION" ;;
      esac
      case "$tag" in
        v?*) ;;
        *) die "Invalid version: $VERSION" ;;
      esac
      case "${tag#v}" in
        *[!0-9A-Za-z._-]*) die "Invalid version: $VERSION" ;;
      esac
      manifest_url="https://github.com/${REPO}/releases/download/${tag}/latest.json"
    else
      manifest_url="$DEFAULT_MANIFEST_URL"
    fi
  fi

  TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/refect.XXXXXX") || die "Could not create a temporary directory."

  manifest_file="$TMP_DIR/latest.json"
  fetch "$manifest_url" "$manifest_file" || die "Could not download the release manifest from $manifest_url"
  compact=$(tr -d ' \t\r\n' < "$manifest_file")
  version=$(printf '%s\n' "$compact" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' | head -n 1)
  if [ -z "$version" ]; then
    die "The release manifest is missing its version."
  fi
  case "$version" in
    *[!0-9A-Za-z._-]*) die "The release manifest has an invalid version: $version" ;;
  esac

  entry=""
  alt_platform=""
  case "$PLATFORM" in
    *-aarch64) alt_platform="${PLATFORM%-aarch64}-arm64" ;;
  esac
  for manifest_platform in "$PLATFORM" $alt_platform; do
    entry=$(printf '%s\n' "$compact" | awk -v k="\"${manifest_platform}\":" '{
      i = index($0, k)
      if (!i) exit 1
      rest = substr($0, i + length(k))
      j = index(rest, "}")
      if (!j) exit 1
      print substr(rest, 1, j - 1)
    }') || entry=""
    if [ -n "$entry" ]; then
      PLATFORM="$manifest_platform"
      break
    fi
  done
  url=$(printf '%s\n' "$entry" | sed -n 's/.*"url":"\([^"]*\)".*/\1/p')
  sha=$(printf '%s\n' "$entry" | sed -n 's/.*"sha256":"\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "$url" ] || die "Release $version has no build for $PLATFORM."
  [ -n "$sha" ] || die "Release $version has no checksum for $PLATFORM."
  case "$sha" in
    *[!0-9a-fA-F]*) die "Release $version has an invalid checksum." ;;
  esac
  [ "${#sha}" -eq 64 ] || die "Release $version has an invalid checksum."
  case "$url" in
    https://*) ;;
    *)
      if [ -z "${REFECT_MANIFEST_URL:-}" ]; then
        die "Refusing to download from a non-HTTPS address: $url"
      fi
      ;;
  esac
  case "$url" in
    *.tar.gz) archive="$TMP_DIR/Refect.tar.gz" ;;
    *) die "Unexpected release archive format for $PLATFORM: $url" ;;
  esac

  say "Installing Refect $version ($PLATFORM)"
  say "  Downloading ${url##*/} ..."
  fetch "$url" "$archive" || die "Could not download ${url##*/} from $url"
  say "  Verifying SHA-256 ..."
  actual=$(sha256_of "$archive") || die "No SHA-256 tool found (need sha256sum, shasum, or openssl)."
  actual=$(printf '%s' "$actual" | tr 'A-F' 'a-f')
  expected=$(printf '%s' "$sha" | tr 'A-F' 'a-f')
  if [ "$actual" != "$expected" ]; then
    die "Checksum mismatch for ${url##*/}. The download was not installed."
  fi

  VERSION="$version"
  case "$OS" in
    Linux) install_linux_release ;;
    Darwin) install_macos_release ;;
  esac
}

if [ "$IS_LOCAL_CHECKOUT" = "1" ] && [ -z "$VERSION" ]; then
  install_from_source
else
  if [ "$IS_LOCAL_CHECKOUT" = "1" ]; then
    die "--version is only for release installs; run the installer with curl instead: curl -fsSL $SITE_URL/install.sh | sh -s -- --version $VERSION"
  fi
  install_from_release
fi
