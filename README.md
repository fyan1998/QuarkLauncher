# 轻舟 · 夸克网盘桌面客户端

面向 Ubuntu 的非官方客户端，提供中文文件浏览、目录下载、传输中心和断点续传。使用自己的账号和有权访问的文件。项目不提供云端代理或速度承诺。设计与开发安排见 [PLAN.md](PLAN.md)。

## 界面预览

[文件页](assets/previews/files.png) · [传输中心](assets/previews/transfers.png) · [下载设置](assets/previews/settings.png)。截图使用合成数据。

## 环境与安装

目标平台为 Ubuntu 26.04 x86_64，使用系统 Python 3.10+、GTK 3、WebKitGTK 4.1、PyGObject、Requests 和 [kuake CLI v1.6.0](https://github.com/zhangjingwei/kuake_cli/releases/tag/v1.6.0)。从本项目根目录运行下列命令。桌面运行需要已有图形会话。

```sh
sudo apt install python3 python3-gi python3-requests gir1.2-gtk-3.0 gir1.2-webkit2-4.1 curl
```

已有 `kuake` 时用 `kuake --version` 核对版本即可。首次安装 Linux AMD64 版可以运行以下命令。

```sh
mkdir -p "$HOME/.local/bin"
tmpdir="$(mktemp -d)"
(
  set -e
  cd "$tmpdir"
  curl -fLSs --proto '=https' --proto-redir '=https' https://github.com/zhangjingwei/kuake_cli/releases/download/v1.6.0/kuake-v1.6.0-linux-amd64 -o kuake
  echo 'a1268cf900d3147ee8520859ea3ba6144bf8eae3579d6f1d74cb54fadafd33df  kuake' | sha256sum -c -
  install -m 755 kuake "$HOME/.local/bin/kuake"
)
"$HOME/.local/bin/kuake" --version
```

本项目不打包第三方可执行文件。请留意上游项目的许可证与服务使用条件。

## 运行与构建

```sh
/usr/bin/python3 src/main.py
```

本地前端无需 Node.js。构建检查和用户级安装命令如下。安装会更新 `~/.local/opt/qingzhou` 下的程序和对应的应用菜单入口。

```sh
/usr/bin/python3 -m compileall -q src
./install.sh
"$HOME/.local/bin/qingzhou"
```

## 账号和下载

- 首次打开默认尝试复用当前用户的 `~/.config/kuake/credentials.json`。未登录时点“使用夸克网页登录”，在独立窗口完成网站要求的验证。账号接口返回成功后自动回到文件页。网页兼容性取决于夸克登录页和本机 WebKit 版本。
- 文件页单击文件夹进入，勾选后点“下载所选”。搜索范围为当前目录。下载目录保留层级，重名项会跳过，已有文件不做内容相等假设。
- 传输中心可以暂停、继续、重试和打开保存目录。移除未完成任务会清理该任务的临时文件。退出应用后应用内下载停止，重新打开同一账号会恢复未暂停的任务。正在枚举的文件夹退出后需要再次选择，已入队的文件会去重。
- 默认 4 个文件、每文件最多 8 路、8 MiB 分段，应用内部共享 32 路上限。性能取决于网络和服务端。调低并发时已发出的请求会继续完成。分段大小只作用于新任务。遇到服务繁忙会降低并发并延迟重试。
- 下载位置应使用支持硬链接的本地磁盘，例如 ext4。同目录的隐藏文件 `.qdrive-*.part` 按偏移写入，文件管理器中的表观大小不能代表下载进度。完成时检查范围和总大小，使用硬链接发布文件。未提供云端哈希时无法保证内容级校验。
- 支持为既有 kuake 后台任务配置本机只读监视清单。应用不自动接管外部进程，暂停和移除只对应用内部任务有效。

## 隐私与卸载

应用把配置、登录会话和按账号分开的 SQLite 数据放在 `$XDG_STATE_HOME/qingzhou`，默认是 `~/.local/state/qingzhou`。登录态是当前用户可读取的明文文件，未接入系统钥匙串。网页使用独立临时上下文，凭证不返回给本地前端。退出账号会移除应用保存的会话，原有 kuake 登录不变。

卸载前退出应用。删除本应用的 `~/.local/opt/qingzhou`、`~/.local/bin/qingzhou` 和 `~/.local/share/applications/io.github.qingzhou.Drive.desktop` 即可。保留状态目录和临时文件以便恢复任务。不要提交状态目录、真实账号截图或下载日志。

## 测试

单元测试只使用合成数据。桌面测试在独立会话运行，使用虚构数据，依次检查文件、传输和设置页面。

```sh
/usr/bin/python3 -m unittest discover -s tests -v
dbus-run-session -- /usr/bin/python3 tests/ui_smoke.py
```

## 发布检查

1. 用新账号在官网完成一次授权，确认回跳、切换账号和退出登录。
2. 测试小文件、多分段、断网后继续、暂停后退出再启动。核对下载内容和源文件。
3. 检查 `git status --short` 和 `git diff --cached` 中的文件列表，确保凭证、个人网盘信息、日志和本地状态没有进入提交。

