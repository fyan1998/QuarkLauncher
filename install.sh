#!/bin/sh
set -eu
cd "$(dirname "$0")"
prefix="${HOME}/.local"
dest="$prefix/opt/qingzhou"
bindir="$prefix/bin"
apps="$prefix/share/applications"
umask 022
/usr/bin/python3 -c 'import gi, requests
gi.require_version("Gtk","3.0")
gi.require_version("WebKit2","4.1")'
if ! command -v kuake >/dev/null && ! test -x "$bindir/kuake"; then
    echo '请先安装 kuake，详见 README.md。' >&2
    exit 1
fi
mkdir -p "$dest/src" "$dest/assets" "$bindir" "$apps"
install -m 644 src/*.py "$dest/src/"
install -m 644 assets/*.css assets/*.js assets/*.svg assets/*.html "$dest/assets/"
cat > "$bindir/qingzhou" <<'SCRIPT'
#!/bin/sh
exec /usr/bin/python3 "$HOME/.local/opt/qingzhou/src/main.py"
SCRIPT
chmod 755 "$bindir/qingzhou"
cat > "$apps/io.github.qingzhou.Drive.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=轻舟 · 夸克网盘
Comment=第三方夸克网盘下载客户端
Exec="$bindir/qingzhou"
Icon=$dest/assets/icon.svg
Terminal=false
Categories=Network;FileTransfer;
Keywords=Quark;Qingzhou;网盘;下载;
DESKTOP
echo "已安装到 $dest"

