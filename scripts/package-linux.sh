#!/bin/sh
# Linux amd64 release with a pinned AppImage runtime and host WebKitGTK.
set -eu
umask 022
cd "$(dirname "$0")/.."
if [ "$#" -gt 1 ] || { [ "$#" -eq 1 ] && [ "$1" != --deb-only ]; }; then
    echo 'Usage: scripts/package-linux.sh [--deb-only]' >&2
    exit 2
fi
test "$(uname -m)" = x86_64 || { echo 'Linux x86_64 required.' >&2; exit 1; }
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' src-tauri/Cargo.toml | head -1)
flags="$(node scripts/package-paths.mjs flags)"
CARGO_ENCODED_RUSTFLAGS="$flags" cargo build --manifest-path src-tauri/Cargo.toml --locked --release
bin="${CARGO_TARGET_DIR:-src-tauri/target}/release/quarklauncher"
bundle="$(dirname "$bin")"
node scripts/package-paths.mjs check "$bin"
node scripts/package-paths.mjs check "$bundle/quarklauncher-kuake"
test "$("$bin" --version)" = "QuarkLauncher $version"
cli_version="$("$bin" --kuake-version)"
out="${QUARKLAUNCHER_DIST:-$PWD/dist}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT
root="$stage/package"
doc="$root/usr/share/doc/quarklauncher"
lib=usr/lib/quarklauncher
mkdir -p "$doc" "$root/DEBIAN" "$root/usr/bin" "$root/$lib"
install -m 755 "$bin" "$bundle/quarklauncher-kuake" "$root/$lib/"
ln -s ../lib/quarklauncher/quarklauncher "$root/usr/bin/quarklauncher"
install -m 644 "$bundle/kuake-LICENSE" "$bundle/kuake-source.tar.gz" "$doc/"
entry=packaging/io.github.fyan1998.quarklauncher.desktop
desktop-file-validate "$entry"
install -Dm644 "$entry" "$root/usr/share/applications/io.github.fyan1998.quarklauncher.desktop"
for size in 32 128 256; do
    icon="src-tauri/icons/${size}x${size}.png"
    if [ "$size" = 256 ]; then icon=src-tauri/icons/icon.png; fi
    install -Dm644 "$icon" "$root/usr/share/icons/hicolor/${size}x${size}/apps/io.github.fyan1998.quarklauncher.png"
done
install -m 644 LICENSE "$doc/copyright"
printf '\nBundled kuake CLI (AGPL-3.0)\nSee kuake-LICENSE and kuake-source.tar.gz in this directory.\n' >> "$doc/copyright"
install -m 644 LICENSE PLAN.md "$doc/"
install -m 644 DISCLAIMER.md DISCLAIMER.en.md THIRD_PARTY.md README.md README.en.md "$doc/"
install -d "$doc/docs/screenshots" "$doc/packaging/licenses" "$doc/src-tauri"
install -m 644 docs/screenshots/*.png "$doc/docs/screenshots/"
install -m 644 packaging/licenses/*.txt "$doc/packaging/licenses/"
install -m 644 src-tauri/Cargo.lock "$doc/src-tauri/"
cargo metadata --manifest-path src-tauri/Cargo.toml --locked --offline --filter-platform x86_64-unknown-linux-gnu --format-version 1 > "$stage/metadata"
cargo tree --manifest-path src-tauri/Cargo.toml --locked --offline --edges normal --prefix none --format '{p}' > "$stage/graph"
node scripts/notices.mjs "$stage/metadata" "$stage/graph" "$doc/dependencies.txt"
gzip -9n "$doc/dependencies.txt"
cat > "$root/DEBIAN/control" <<EOF
Package: quarklauncher
Version: $version
Section: net
Priority: optional
Architecture: amd64
Maintainer: QuarkLauncher contributors <90387462+fyan1998@users.noreply.github.com>
Homepage: https://github.com/fyan1998/QuarkLauncher
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.39), libssl3t64 | libssl3, libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libayatana-appindicator3-1, libsecret-1-0, libnotify-bin, xdg-utils
Recommends: gnome-keyring, gstreamer1.0-plugins-good, gstreamer1.0-libav
Description: QuarkLauncher - third-party Quark Drive client for Ubuntu
 Free Tauri 2 alternative when no compatible official Ubuntu client is available.
 Review /usr/share/doc/quarklauncher/DISCLAIMER.md before using the service.
EOF
deb="quarklauncher_${version}_amd64.deb"
dpkg-deb --root-owner-group --build "$root" "$stage/$deb"
dpkg-deb -x "$stage/$deb" "$stage/unpacked"
cmp "$bin" "$stage/unpacked/usr/bin/quarklauncher"
cmp "$bundle/quarklauncher-kuake" "$stage/unpacked/$lib/quarklauncher-kuake"
test "$("$stage/unpacked/usr/bin/quarklauncher" --kuake-version)" = "$cli_version"
scripts/test-kuake.sh "$stage/unpacked/usr/bin/quarklauncher" "$stage/unpacked/usr/share/doc/quarklauncher"
cmp DISCLAIMER.md "$stage/unpacked/usr/share/doc/quarklauncher/DISCLAIMER.md"
cmp DISCLAIMER.en.md "$stage/unpacked/usr/share/doc/quarklauncher/DISCLAIMER.en.md"
gzip -t "$stage/unpacked/usr/share/doc/quarklauncher/dependencies.txt.gz"

finish_packages() (
    cd "$stage"
    sha256sum "$@" > SHA256SUMS
    sha256sum -c SHA256SUMS
    mv -f "$@" SHA256SUMS "$out/"
    printf 'Linux artifacts in %s\n' "$out"
)

if [ "${1:-}" = --deb-only ]; then
    finish_packages "$deb"
    exit 0
fi

app="QuarkLauncher-${version}-x86_64.AppImage"
mkdir "$stage/AppDir"
mv "$root/usr" "$stage/AppDir/usr"
cp "$entry" "$stage/AppDir/"
cp src-tauri/icons/icon.png "$stage/AppDir/io.github.fyan1998.quarklauncher.png"
ln -s io.github.fyan1998.quarklauncher.png "$stage/AppDir/.DirIcon"
ln -s usr/bin/quarklauncher "$stage/AppDir/AppRun"
runtime="${APPIMAGE_RUNTIME:-$stage/runtime-x86_64}"
if [ ! -f "$runtime" ]; then
    curl --retry 3 --proto '=https' --proto-redir '=https' -fLsS \
      https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 \
      -o "$stage/runtime-x86_64"
    runtime="$stage/runtime-x86_64"
fi
echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $runtime" | sha256sum -c -
mksquashfs "$stage/AppDir" "$stage/image" -root-mode 0755 -noappend -all-root -processors 3 -no-progress -quiet -comp zstd -Xcompression-level 15
cat "$runtime" "$stage/image" > "$stage/$app"
chmod 755 "$stage/$app"
for file in quarklauncher quarklauncher-kuake; do
    unsquashfs -offset "$(stat -c %s "$runtime")" -cat "$stage/$app" "$lib/$file" > "$stage/app-bin"
    cmp "$bundle/$file" "$stage/app-bin"
done
for file in kuake-LICENSE kuake-source.tar.gz; do
    unsquashfs -offset "$(stat -c %s "$runtime")" -cat "$stage/$app" "usr/share/doc/quarklauncher/$file" > "$stage/app-doc"
    cmp "$bundle/$file" "$stage/app-doc"
done
test "$("$stage/$app" --appimage-extract-and-run --version)" = "QuarkLauncher $version"
test "$("$stage/$app" --appimage-extract-and-run --kuake-version)" = "$cli_version"
"$stage/$app" --appimage-extract-and-run --notice > "$stage/notice"
cmp "$stage/notice" DISCLAIMER.md
finish_packages "$deb" "$app"
