#!/bin/sh
# Regenerate the desktop icon sizes from the same SVG used in the main window.
set -eu
cd "$(dirname "$0")/.."
for size in 32 128 256; do
    file="${size}x${size}.png"
    if [ "$size" = 256 ]; then file=icon.png; fi
    rsvg-convert --width "$size" --height "$size" web/icon.svg -o "src-tauri/icons/$file"
done
