#!/bin/sh
# Exercise the installed app without a desktop, a real profile or network access.
set -eu
app="$(readlink -f "$1")"
bin="$(dirname "$app")"
doc="${2:-$bin}"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
export HOME="$scratch/home" XDG_CONFIG_HOME="$scratch/config"
unset KUAKE_COOKIE
mkdir -p "$HOME/.local/bin" "$scratch/isolated"
cat > "$HOME/.local/bin/kuake" <<'EOF'
#!/bin/sh
touch "$0.invoked"
exit 1
EOF
chmod +x "$HOME/.local/bin/kuake"
export PATH="$HOME/.local/bin:$PATH"
version="$("$app" --kuake-version)"
test "$version" = "kuake v1.6.0"
cp "$app" "$scratch/isolated/quarklauncher"
for condition in missing modified; do
    if [ "$condition" = modified ]; then
        cp "$bin/quarklauncher-kuake" "$scratch/isolated/"
        printf 'corrupt' >> "$scratch/isolated/quarklauncher-kuake"
    fi
    if "$scratch/isolated/quarklauncher" --kuake-version 2>"$scratch/error"; then
        echo "Accepted $condition sidecar" >&2
        exit 1
    fi
    grep -q 'Bundled kuake CLI unavailable' "$scratch/error"
done
test ! -e "$HOME/.local/bin/kuake.invoked"
test ! -e "$XDG_CONFIG_HOME/kuake"

cmp third_party/kuake_cli/LICENSE "$doc/kuake-LICENSE"
tar -xzf "$doc/kuake-source.tar.gz" -C "$scratch"
source_dir="$scratch/kuake_cli"
grep -qF "$(git -C third_party/kuake_cli rev-parse HEAD)" "$source_dir/BUILD.txt"
cmp "$doc/kuake-LICENSE" "$source_dir/LICENSE"
cmp packaging/compile-kuake.sh "$source_dir/compile-kuake.sh"
test -s "$source_dir/GO-LICENSE"
test -s "$source_dir/GO-PATENTS"
test -s "$source_dir/vendor/github.com/joho/godotenv/LICENCE"
test -s "$source_dir/vendor/golang.org/x/sys/LICENSE"
(
    cd "$source_dir"
    export GOMODCACHE="$scratch/empty-mod-cache"
    sh compile-kuake.sh
    cmp kuake "$bin/quarklauncher-kuake"
)
printf 'Verified bundled %s, isolated lookup and offline rebuild.\n' "$version"
