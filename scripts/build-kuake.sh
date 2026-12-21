#!/bin/sh
# Called by Cargo. Build the CLI from a clean snapshot of the indexed gitlink.
set -eu
umask 022
cd "$(dirname "$0")/.."
case "$1" in
    x86_64-*-linux-*) arch=amd64 ;;
    aarch64-*-linux-*) arch=arm64 ;;
    *) echo "Unsupported kuake target $1" >&2; exit 1 ;;
esac
sub=third_party/kuake_cli
if [ ! -f "$sub/go.mod" ] || [ ! -e "$sub/.git" ]; then
    echo 'Missing kuake_cli. Run git submodule update --init --recursive from the project root.' >&2
    exit 1
fi
revision=$(git ls-files --stage "$sub" | awk '$1 == "160000" {print $2}')
if [ "$revision" != "$(git -C "$sub" rev-parse HEAD)" ]; then
    echo 'Unexpected kuake_cli revision. Run git submodule update --init --recursive.' >&2
    exit 1
fi
command -v go >/dev/null || { echo 'Install Go 1.25.5 or later to build kuake_cli.' >&2; exit 1; }
out="$PWD/src-tauri/target/kuake"
mkdir -p "$out"
stage=$(mktemp -d "$out/.build.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir "$stage/kuake_cli"
# Only the CLI, its SDK and compile inputs. Never archive a working tree or a local .env.
git -C "$sub" archive "$revision" cmd sdk go.mod go.sum LICENSE > "$stage/src.tar"
tar -xf "$stage/src.tar" -C "$stage/kuake_cli"
cp packaging/compile-kuake.sh "$stage/kuake_cli/"
cd "$stage/kuake_cli"
version=$(sed -n 's/^var Version = "\([^"]*\)"$/\1/p' cmd/main.go)
test -n "$version"
export GOTOOLCHAIN=local GOWORK=off CGO_ENABLED=0 GOOS=linux GOARCH="$arch" GOFLAGS=
go mod vendor
cp "$(go env GOROOT)/LICENSE" GO-LICENSE
cp "$(go env GOROOT)/PATENTS" GO-PATENTS
cat > BUILD.txt <<EOF
kuake $version from https://github.com/zhangjingwei/kuake_cli
Git commit $revision
Built with $(go env GOVERSION) from https://go.dev/dl/
The unmodified CLI and SDK sources include their vendored dependencies and licenses.
Rebuild offline from this directory with the same Go toolchain.

sh compile-kuake.sh $arch
EOF
sh compile-kuake.sh "$arch"
mv kuake "$stage/cli"
cd "$stage"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -czf source.tar.gz kuake_cli

# Avoid invalidating other Cargo profiles when the inputs are unchanged.
publish() {
    if ! cmp -s "$1" "$out/$2"; then mv -f "$1" "$out/$2"; fi
}
publish source.tar.gz kuake-source.tar.gz
publish kuake_cli/LICENSE kuake-LICENSE
publish cli "quarklauncher-kuake-$1"
printf 'cargo:rustc-env=KUAKE_VERSION=%s\n' "$version"
printf 'cargo:rustc-env=KUAKE_SHA256=%s\n' "$(sha256sum < "$out/quarklauncher-kuake-$1" | cut -d' ' -f1)"
