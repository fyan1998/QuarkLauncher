# QuarkLauncher: A Third-Party Quark Drive Client for Ubuntu

[下载 Ubuntu 安装包](https://github.com/fyan1998/QuarkLauncher/releases/latest) · [English](README.en.md) · [使用声明与风险提示](DISCLAIMER.md) · [架构与验收](PLAN.md) · [第三方组件](THIRD_PARTY.md)

面向 Ubuntu 的非官方夸克网盘桌面工具。使用 Tauri 2、Rust 和 WebKitGTK，支持网页登录、文件管理、传输队列及断点续传。

> **独立开发，维护者无偿提供。** 仅在没有适用于您所用 Ubuntu 版本的官方桌面客户端时，作为临时替代方案。如有适用的官方客户端，请优先使用，也可使用[官方网页版](https://pan.quark.cn/)。本项目与夸克及其关联公司没有隶属、合作、代理或背书关系，不提供文件资源、会员权益或付费加速服务。
>
> **请在连接账号前核对授权。** [夸克网盘服务协议](https://terms.alicdn.com/legal-agreement/terms/b_end_product_protocol/20230516173016165/20230516173016165.html)对第三方自动化程序接入、自动登录及凭据代理设有限制。涉及自动化程序接入时，须事先取得明确书面许可并完成必要的安全与合规评估。免费使用、个人账号或本项目声明都不能替代所需许可。未满足条件时请使用官方渠道。详见[完整声明](DISCLAIMER.md)。

![传输中心，使用合成数据](docs/screenshots/transfers.png)

[登录页](docs/screenshots/welcome.png) · [文件列表](docs/screenshots/files.png) · [缩略图](docs/screenshots/grid.png) · [传输设置](docs/screenshots/settings.png) · [深色模式](docs/screenshots/dark.png) · [应用内声明](docs/screenshots/notice.png) · [中文窄窗口](docs/screenshots/narrow-zh.png) · [英文窄窗口](docs/screenshots/narrow-transfers.png)

## 使用

1. 首次打开时可直接阅读声明。确认满足适用要求后，选择「打开网页登录」，在独立的夸克官方页面完成验证，成功后应用自动回到文件列表。也可主动选择本机已登录的 `kuake` 会话。请勿把 Cookie 粘贴到聊天、反馈或命令行中。
2. 进入文件夹，选择文件或目录，点击「下载」或按 `Ctrl+D`。在传输中心查看速度、剩余时间与实际连接数，按文件夹展开，可暂停、继续、重试、调整优先级或打开所在目录。
3. 在「设置 → 传输设置」调整目录、并发、分段和限速。关闭窗口默认留在系统托盘。再次启动会唤回原窗口。要完全退出，使用账号菜单或托盘的退出选项。

| 功能 | 范围 |
| --- | --- |
| 文件 | 列表与网格、路径导航、全盘搜索、当前目录筛选、多选、最近添加、本机星标、详情与预览 |
| 整理 | 新建文件夹、重命名、复制、移动、移入回收站、还原。删除前需确认，不提供清空回收站 |
| 分享 | 创建、复制、取消分享，按链接及提取码转存。只分享有权分发的内容 |
| 下载 | 目录递归、队列去重、HTTP Range、动态并发、限速、SQLite 断点、本地同名保护 |
| 上传 | 选择文件或目录、拖放、进度、暂停与重试。需要独立的 `kuake` 程序，跳过同名文件 |
| 桌面 | 多账号、简体中文和英文、明暗主题、托盘、通知、快捷键、可选自启动与版本提示 |

## 安装

适用于 Ubuntu 24.04 及更新的兼容 x86_64 桌面。下载 [QuarkLauncher 1.0.1 的 .deb 安装包](https://github.com/fyan1998/QuarkLauncher/releases/download/v1.0.1/quarklauncher_1.0.1_amd64.deb)，在文件所在目录计算校验值。

```bash
sha256sum quarklauncher_1.0.1_amd64.deb
```

与 [发布页](https://github.com/fyan1998/QuarkLauncher/releases/tag/v1.0.1) 中的 SHA-256 一致后，先从托盘退出旧版，再安装并以普通用户身份运行。APT 会处理系统依赖。

```bash
sudo apt install ./quarklauncher_1.0.1_amd64.deb
quarklauncher --notice
quarklauncher
```

如果之前用 `./install.sh` 安装过，系统可能仍优先启动 `~/.local/bin/quarklauncher`。使用 `/usr/bin/quarklauncher --version` 核实 Deb 版本，运行 `/usr/bin/quarklauncher` 启动该版本。两种安装方式共享同一用户的账号设置和传输记录。

## 从源码运行

源码使用 [Rustup](https://rustup.rs/) 管理 Rust，测试与打包另需 Node.js 22 和 npm。网页资源直接嵌入可执行文件，无需前端开发服务器。先进入 `QuarkLauncher/` 仓库根目录，再按顺序执行。

```bash
sudo apt update
sudo apt install -y build-essential curl ca-certificates pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
  libdbus-1-dev libsecret-1-dev libnotify-bin xdg-utils gnome-keyring \
  gstreamer1.0-plugins-good gstreamer1.0-libav fonts-noto-cjk \
  xvfb xauth dbus-x11 dpkg-dev desktop-file-utils squashfs-tools
rustup toolchain install 1.93.1 --profile minimal --component rustfmt,clippy
rustup override set 1.93.1
cargo fetch --locked --manifest-path src-tauri/Cargo.toml --target x86_64-unknown-linux-gnu
cargo run --locked --manifest-path src-tauri/Cargo.toml
```

使用以下命令编译优化版本并安装到当前用户的 `~/.local`，不需要 sudo。`QUARKLAUNCHER_PREFIX` 可指定绝对安装目录。

```bash
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
./install.sh
~/.local/bin/quarklauncher --version
~/.local/bin/quarklauncher
```

如需上传或兼容取链，可安装独立的 [kuake CLI](https://github.com/zhangjingwei/kuake_cli)。`./install.sh --with-kuake` 会在未检测到已有程序时下载 Linux x86_64 版 v1.6.0 并校验 SHA-256。它不包含在 QuarkLauncher 安装包中。上传及兼容取链时，本机会话会传给该子进程，请先确认您信任它。`./install.sh --binary /绝对路径/quarklauncher` 可直接安装已编译的可信程序。

## 测试与打包

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
node --test tests/*.test.js
npx --yes prettier@3.6.2 --check web tests scripts/*.mjs
scripts/test-desktop.sh target/previews
scripts/package-linux.sh --deb-only
(cd dist && sha256sum -c SHA256SUMS)
```

更新图标时，安装 `librsvg2-bin` 后运行 `scripts/icons.sh`，从 `web/icon.svg` 生成桌面图标。

Rust 使用 `rustfmt` 和 `clippy`。网页及测试使用 `.prettierrc.json` 固定格式，可用 `npx --yes prettier@3.6.2 --write web tests scripts/*.mjs` 整理。桌面测试在临时 HOME、D-Bus 和 Xvfb 中运行，只加载 `tests/fixtures/` 合成数据。真实账号测试默认跳过。

`--deb-only` 只构建 Deb 包，跳过 AppImage 运行时下载。省略这个参数会额外构建 AppImage 并校验其运行时。打包时脚本会重映射编译路径，检查程序中是否残留本机主目录、源码目录或已配置的工具链与构建目录。使用自定义 SDK 时，请检查 `pkg-config --variable=libdir x11` 是否指向目标系统的库目录。脚本逐字节比对解包后的程序，检查通过后才把安装包和 `SHA256SUMS` 写入 `dist/`。

GitHub Actions 在推送至 `main` 和拉取请求中验证两种构建，手动运行时只验证 Deb 包。仅在私有仓库的 `main` 分支手动运行时临时上传 Deb 包，最多保留一天。公开仓库的工作流不会上传安装包或创建 Release。

## 传输与恢复

- 默认智能模式最多同时处理 4 个文件，每个文件最多 8 路，单段 8 MiB。总连接上限 32。智能模式从少量连接开始，按实际吞吐调整，服务繁忙时退让。增加连接不保证提速，平台权益与规则继续适用。
- 在目标目录写入临时文件，先同步到磁盘再记录断点。重启恢复未暂停的任务，缺失范围重新请求。完成时核对长度，服务端提供适用的 MD5 时还会核对内容摘要。请使用支持硬链接的本地文件系统。
- 「清除已完成」仅清记录。「移除任务」会删除该任务未完成的本机临时文件，需先暂停并确认。不要单独移动队列或临时文件。上传中断后的续传能力取决于独立 CLI 与服务端。
- 命令行 `quarklauncher --help` 列出队列和迁移入口。使用前先阅读[迁移条件和限制](PLAN.md#导入既有下载)。

## 隐私、更新和卸载

网页会话优先保存在系统密钥环，密钥环不可用时只保留到应用退出。选择本机 CLI 会话会使用已有的 `~/.config/kuake/credentials.json`。移除本机账号不会清除外部 CLI 的凭据，也不会注销服务端的其他登录。

队列、星标、账号显示信息及设置保存在 `~/.local/state/quarklauncher/`，缩略图缓存在 `~/.cache/quarklauncher/`。支持 XDG 目录变量。上述内容和下载目标可能包含个人信息，切勿提交到 Git。视频预览使用仅监听本机的临时地址。

启动时检查更新默认关闭。手动或启用后通过已登录且具有仓库读取权限的 `gh` 查询 `fyan1998/QuarkLauncher` 的正式版本，不自动安装。GitHub 登录与网盘登录相互独立。

卸载前先关闭自启动，在应用中移除需要清除的账号，再从托盘退出。Deb 包可以用 `sudo apt remove quarklauncher` 卸载。AppImage 删除其文件即可。用户级安装可以将 `~/.local/bin/quarklauncher`、`~/.local/opt/quarklauncher`、`~/.local/share/applications/io.github.fyan1998.quarklauncher.desktop` 以及 `~/.local/share/icons/hicolor/` 下三种尺寸的 `apps/io.github.fyan1998.quarklauncher.png` 移入废纸篓。队列、缓存、独立 CLI 和个人文件会保留。

## 许可与反馈

项目自身代码采用 [MIT 许可证](LICENSE)。无偿提供和适用场景说明不构成额外授权限制。第三方组件适用[各自的许可](THIRD_PARTY.md)。反馈时请提供版本、系统、操作和脱敏错误信息，不要提交 Cookie、签名链接或真实目录清单。
