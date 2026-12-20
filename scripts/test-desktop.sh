#!/bin/sh
# Confine the entire smoke test to a temporary desktop and synthetic profile.
set -eu
cd "$(dirname "$0")/.."
export QUARKLAUNCHER_DEMO=1
bin="${CARGO_TARGET_DIR:-$PWD/src-tauri/target}/debug/quarklauncher"
if [ "${SKIP_BUILD:-0}" != 1 ]; then
    cargo build --locked --manifest-path src-tauri/Cargo.toml --features test-ui
fi
if [ -n "${1:-}" ]; then
    mkdir -p "$1"
    QUARKLAUNCHER_PREVIEWS="$(cd "$1" && pwd)"
    export QUARKLAUNCHER_PREVIEWS
fi
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
export HOME="$scratch"
export XDG_CONFIG_HOME="$scratch/config" XDG_CACHE_HOME="$scratch/cache"
export XDG_STATE_HOME="$scratch/state" XDG_DATA_HOME="$scratch/share"
export XDG_RUNTIME_DIR="$scratch/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"
export WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=x11
export NO_AT_BRIDGE=1 GSETTINGS_BACKEND=memory
unset WAYLAND_DISPLAY GTK_THEME
timeout 55s xvfb-run -a -s "-screen 0 1440x960x24 -nolisten tcp" dbus-run-session -- "$bin"
