#!/bin/sh
# User-level install. The Quark CLI is a separate, optional executable.
set -eu
umask 022
cd "$(dirname "$0")"
prefix="${I_KUAKE_PREFIX:-$HOME/.local}"
bin=""
helper=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        --with-kuake) helper=1 ;;
        --binary) shift; bin="$1" ;;
        --help) echo "Usage: ./install.sh [--with-kuake] [--binary /path/to/i-kuake]"; exit 0 ;;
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
    bin="${CARGO_TARGET_DIR:-src-tauri/target}/release/i-kuake"
fi
test -x "$bin"
if ldd "$bin" 2>&1 | grep -q 'not found'; then
    echo 'Install the missing libraries listed below before launching i-kuake.' >&2
    ldd "$bin" | grep 'not found' >&2
    exit 1
fi
dest="$prefix/opt/i-kuake"
bindir="$prefix/bin"
apps="$prefix/share/applications"
icons="$prefix/share/icons/hicolor"
mkdir -p "$dest" "$bindir" "$apps"
tmp="$(mktemp -d "$dest/.install.XXXXXX")"
trap 'rm -rf -- "$tmp"' EXIT
if [ "$helper" = 1 ] && ! [ -x "$bindir/kuake" ] && ! [ -x /usr/local/bin/kuake ] && ! [ -x /usr/bin/kuake ]; then
    if [ "$(uname -m)" != x86_64 ]; then echo 'Install kuake CLI for this architecture manually.' >&2; exit 1; fi
    curl -fLsS --retry 3 --proto '=https' --proto-redir '=https' \
      'https://github.com/zhangjingwei/kuake_cli/releases/download/v1.6.0/kuake-v1.6.0-linux-amd64' -o "$tmp/kuake"
    (cd "$tmp"; echo 'a1268cf900d3147ee8520859ea3ba6144bf8eae3579d6f1d74cb54fadafd33df  kuake' | sha256sum -c -)
    install -m 755 "$tmp/kuake" "$bindir/kuake"
fi
install -m 755 "$bin" "$tmp/i-kuake"
install -m 644 LICENSE THIRD_PARTY.md DISCLAIMER.md DISCLAIMER.en.md "$dest/"
for size in 32 128 256; do
    image="src-tauri/icons/${size}x${size}.png"
    if [ "$size" = 256 ]; then image=src-tauri/icons/icon.png; fi
    install -Dm644 "$image" "$icons/${size}x${size}/apps/io.github.i-kuake.png"
done
mv -f "$tmp/i-kuake" "$dest/i-kuake"
ln -sfn "$dest/i-kuake" "$bindir/i-kuake"
while IFS= read -r line; do
    case "$line" in
        Exec=*) printf 'Exec="%s"\n' "$bindir/i-kuake" ;;
        Icon=*) printf 'Icon=%s\n' "$icons/256x256/apps/io.github.i-kuake.png" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < packaging/io.github.i-kuake.desktop > "$tmp/entry"
install -m 644 "$tmp/entry" "$apps/io.github.i-kuake.desktop"
if command -v update-desktop-database >/dev/null; then update-desktop-database "$apps" || true; fi
printf 'Unofficial, free Ubuntu alternative. Review %s/DISCLAIMER.md before use.\n' "$dest"
printf 'i-kuake installed at %s\n' "$bindir/i-kuake"
if ! [ -x "$bindir/kuake" ] && ! [ -x /usr/local/bin/kuake ] && ! [ -x /usr/bin/kuake ]; then
    echo 'Run ./install.sh --with-kuake to enable uploads and compatibility downloads.'
fi
