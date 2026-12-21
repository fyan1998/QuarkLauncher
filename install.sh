#!/bin/sh
# User-level install. The bundled CLI stays private to this installation.
set -eu
umask 022
cd "$(dirname "$0")"
prefix="${QUARKLAUNCHER_PREFIX:-$HOME/.local}"
bin=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --with-kuake) : ;; # Accepted for older installation instructions.
        --binary) shift; bin="$1" ;;
        --help) echo "Usage: ./install.sh [--binary /path/to/quarklauncher]"; exit 0 ;;
        *) echo "Unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
case "$prefix" in
    /*) ;;
    *) echo 'Use an absolute install prefix.' >&2; exit 2 ;;
esac
case "$prefix" in
    *'"'*|*'%'*|*'$'*|*'`'*|*'\'*|*'
'*) echo 'Unsupported characters in install location' >&2; exit 2 ;;
esac
if [ -z "$bin" ]; then
    cargo build --locked --release --manifest-path src-tauri/Cargo.toml
    bin="${CARGO_TARGET_DIR:-src-tauri/target}/release/quarklauncher"
fi
test -x "$bin"
bundle="$(dirname "$(readlink -f "$bin")")"
if ldd "$bin" 2>&1 | grep -q 'not found'; then
    echo 'Install the missing libraries listed below before launching quarklauncher.' >&2
    ldd "$bin" | grep 'not found' >&2
    exit 1
fi
dest="$prefix/opt/quarklauncher"
bindir="$prefix/bin"
apps="$prefix/share/applications"
icons="$prefix/share/icons/hicolor"
mkdir -p "$dest" "$bindir" "$apps"
tmp="$(mktemp -d "$dest/.install.XXXXXX")"
trap 'rm -rf -- "$tmp"' EXIT
install -m 755 "$bin" "$tmp/quarklauncher"
install -m 755 "$bundle/quarklauncher-kuake" "$tmp/"
install -m 644 "$bundle/kuake-LICENSE" "$bundle/kuake-source.tar.gz" "$tmp/"
"$tmp/quarklauncher" --kuake-version
gzip -t "$tmp/kuake-source.tar.gz"
install -m 644 LICENSE THIRD_PARTY.md DISCLAIMER.md DISCLAIMER.en.md "$dest/"
for size in 32 128 256; do
    image="src-tauri/icons/${size}x${size}.png"
    if [ "$size" = 256 ]; then image=src-tauri/icons/icon.png; fi
    install -Dm644 "$image" "$icons/${size}x${size}/apps/io.github.fyan1998.quarklauncher.png"
done
mv -f "$tmp/kuake-LICENSE" "$tmp/kuake-source.tar.gz" "$tmp/quarklauncher-kuake" "$tmp/quarklauncher" "$dest/"
ln -sfn "$dest/quarklauncher" "$bindir/quarklauncher"
while IFS= read -r line; do
    case "$line" in
        Exec=*) printf 'Exec="%s"\n' "$bindir/quarklauncher" ;;
        Icon=*) printf 'Icon=%s\n' "$icons/256x256/apps/io.github.fyan1998.quarklauncher.png" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < packaging/io.github.fyan1998.quarklauncher.desktop > "$tmp/entry"
install -m 644 "$tmp/entry" "$apps/io.github.fyan1998.quarklauncher.desktop"
if command -v update-desktop-database >/dev/null; then update-desktop-database "$apps" || true; fi
printf 'Unofficial, free Ubuntu alternative. Review %s/DISCLAIMER.md before use.\n' "$dest"
printf 'QuarkLauncher installed at %s\n' "$bindir/quarklauncher"
