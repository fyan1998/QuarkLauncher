# QuarkLauncher: A Third-Party Quark Drive Client for Ubuntu

[简体中文](README.md) · **English**

QuarkLauncher is an unofficial Ubuntu desktop client for Quark Drive. Built with Tauri 2, Rust and WebKitGTK, it supports web sign-in, file management and resumable transfers. Both v1.1.0 packages include [kuake CLI v1.6.0](https://github.com/zhangjingwei/kuake_cli/tree/f6eb2619787a18a0d1d15da6604ff546a03399ec). No separate CLI or Go installation is required.

**Ubuntu 24.04+ · x86_64** · [Download Deb](https://github.com/fyan1998/QuarkLauncher/releases/download/v1.1.0/quarklauncher_1.1.0_amd64.deb) · [Download AppImage](https://github.com/fyan1998/QuarkLauncher/releases/download/v1.1.0/QuarkLauncher-1.1.0-x86_64.AppImage) · [Installation](#installation) · [Release notes and SHA-256](https://github.com/fyan1998/QuarkLauncher/releases/tag/v1.1.0)

[Usage notice](DISCLAIMER.en.md) · [Design and testing (Chinese)](PLAN.md) · [Third-party components](THIRD_PARTY.md)

> **Unofficial and provided free of charge.** The maintainers intend this tool only as a temporary alternative where there is no compatible official Ubuntu desktop client. Prefer the official client when available, or use [Quark Drive on the web](https://pan.quark.cn/). The project has no affiliation with or endorsement from Quark. It supplies no content, paid acceleration or membership benefits.
>
> Review the [Quark Drive service agreement](https://terms.alicdn.com/legal-agreement/terms/b_end_product_protocol/20230516173016165/20230516173016165.html) before connecting. It restricts third-party automation, automatic sign-in and the handling of authentication credentials. Third-party automated access requires prior express written permission and the necessary security and compliance reviews. Personal use, zero cost and this notice cannot replace any required permission. Use official channels if the applicable conditions are unmet. [Read the full notice](DISCLAIMER.en.md).

![English file browser in dark mode with sample data](docs/screenshots/dark.png)

[Sign-in screen](docs/screenshots/welcome.png) · [Files](docs/screenshots/files.png) · [Grid](docs/screenshots/grid.png) · [Transfers](docs/screenshots/transfers.png) · [Settings](docs/screenshots/settings.png) · [Usage notice](docs/screenshots/notice.png) · [Compact window in Chinese](docs/screenshots/narrow-zh.png) · [Compact window in English](docs/screenshots/narrow-transfers.png)

## Getting started

1. Review the usage notice. If authorized, sign in on the official page in the separate window. The window closes after verification and returns to your files. You can also select an existing local kuake session. Never paste credentials into chat, issues or command-line arguments.
2. Use `Ctrl+K` to search the drive, `Ctrl+F` to filter the current list and `Ctrl+D` to download a selection. Expand a folder in the transfer center to see progress, speed, estimated time and active connections. You can pause, resume, retry, change priority or open the destination.
3. Choose a destination, concurrency, segment size and speed limit in **Settings → Transfers**. Closing the window keeps transfers running in the tray by default. Reopen the app to restore the window or quit from the tray or account menu.

| Feature | What you can do |
| --- | --- |
| Browse | Switch between list and grid views, search, filter, select multiple items, see recent files, star items locally and open previews |
| Organize | Create folders, rename, copy, move, send items to the trash after confirmation and restore them. Emptying the trash is unavailable |
| Share | Create, copy or revoke links and save shared content using a link and access code. Share only content you may distribute |
| Download | Queue entire folders, skip duplicate tasks, resume via SQLite checkpoints and HTTP Range, adjust concurrency and cap speed. Existing local files are preserved |
| Upload | Select files or folders, drag and drop, track progress, pause and retry. The bundled CLI skips name conflicts |
| Desktop | Switch accounts, language and theme, use tray controls, notifications and shortcuts, and opt into autostart or update checks |

## Installation

Choose one format. The recommended Deb uses APT to manage dependencies and removal. Choose AppImage to run a single file directly. Before upgrading, quit the previous version from the tray. Run the commands below in the download directory.

### Deb

Download [quarklauncher_1.1.0_amd64.deb](https://github.com/fyan1998/QuarkLauncher/releases/download/v1.1.0/quarklauncher_1.1.0_amd64.deb) and calculate its checksum.

```bash
sha256sum quarklauncher_1.1.0_amd64.deb
```

Compare the result with the Deb SHA-256 on the [v1.1.0 release page](https://github.com/fyan1998/QuarkLauncher/releases/tag/v1.1.0). If they match, install with APT and run the app as a regular user.

```bash
sudo apt install ./quarklauncher_1.1.0_amd64.deb
/usr/bin/quarklauncher --kuake-version
/usr/bin/quarklauncher --notice en
/usr/bin/quarklauncher
```

If you previously used `./install.sh`, your shell may still prefer `~/.local/bin/quarklauncher`. Run `/usr/bin/quarklauncher --version` to check the Debian package. All installation methods use the same account settings and transfer history for your user.

### AppImage

Download [QuarkLauncher-1.1.0-x86_64.AppImage](https://github.com/fyan1998/QuarkLauncher/releases/download/v1.1.0/QuarkLauncher-1.1.0-x86_64.AppImage) and calculate its checksum.

```bash
sha256sum QuarkLauncher-1.1.0-x86_64.AppImage
```

Compare the result with the AppImage SHA-256 on the [release page](https://github.com/fyan1998/QuarkLauncher/releases/tag/v1.1.0). If they match, make the file executable and run it.

```bash
chmod +x QuarkLauncher-1.1.0-x86_64.AppImage
./QuarkLauncher-1.1.0-x86_64.AppImage
```

If FUSE cannot mount the file, run `./QuarkLauncher-1.1.0-x86_64.AppImage --appimage-extract-and-run`. The AppImage still relies on system libraries including WebKitGTK 4.1, GTK 3 and Ayatana AppIndicator. The Deb can install missing dependencies through APT.

## Bundled kuake CLI

Check [Settings → Accounts & updates](docs/screenshots/kuake.png) or run `quarklauncher --kuake-version` offline. It should print `kuake v1.6.0`. Web sign-in is sufficient. You may still select an existing local kuake session.

Uploads and fallback link requests pass the current session to the verified child process. The app checks the SHA-256 of its adjacent `quarklauncher-kuake` executable and leaves standalone `kuake` installations untouched. Reinstall the complete app if the helper is missing or fails verification. Rust handles segmented downloads and checkpoints.

The bundled CLI is licensed under AGPL-3.0. Both packages include its license and the corresponding source for an offline rebuild. See [Third-party components](THIRD_PARTY.md#bundled-kuake-cli) for the file locations.

## Build from source

Install Git, [Rustup](https://rustup.rs/) and [Go](https://go.dev/dl/) 1.25.5 or later. CI uses Go 1.27.5. Testing and packaging also need Node.js 22 and npm. The UI ships as static assets embedded in the Rust executable. Start a new checkout with these commands.

```bash
git clone --recurse-submodules https://github.com/fyan1998/QuarkLauncher.git
cd QuarkLauncher
```

After pulling updates in an existing checkout, run `git submodule update --init --recursive`. GitHub's automatic source archives omit submodule contents. The first build needs network access for the pinned Go and Rust dependencies. Run the following commands in the repository root.

```bash
sudo apt update
sudo apt install -y git build-essential curl ca-certificates pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
  libdbus-1-dev libsecret-1-dev libnotify-bin xdg-utils gnome-keyring \
  gstreamer1.0-plugins-good gstreamer1.0-libav fonts-noto-cjk \
  xvfb xauth dbus-x11 dpkg-dev desktop-file-utils squashfs-tools
rustup toolchain install 1.93.1 --profile minimal --component rustfmt,clippy
rustup override set 1.93.1
go version
cargo fetch --locked --manifest-path src-tauri/Cargo.toml --target x86_64-unknown-linux-gnu
cargo run --locked --manifest-path src-tauri/Cargo.toml
```

To install an optimized build in `~/.local` for the current user, run these commands without sudo.

```bash
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
./install.sh
~/.local/bin/quarklauncher --version
~/.local/bin/quarklauncher --kuake-version
~/.local/bin/quarklauncher
```

The installer defaults to `~/.local`. Set `QUARKLAUNCHER_PREFIX` to an absolute path for a custom install or use `./install.sh --binary /absolute/path/to/quarklauncher` with a trusted local build.

For `--binary`, keep `quarklauncher-kuake`, `kuake-LICENSE` and `kuake-source.tar.gz` in the same build directory as the desktop executable. The installer accepts the old `--with-kuake` flag for compatibility and no longer downloads a prebuilt CLI.

## Verify and package

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
node --test tests/*.test.js
npx --yes prettier@3.6.2 --check web tests scripts/*.mjs
scripts/test-desktop.sh target/previews
scripts/test-kuake.sh "${CARGO_TARGET_DIR:-src-tauri/target}/debug/quarklauncher"
scripts/package-linux.sh --deb-only
(cd dist && sha256sum -c SHA256SUMS)
```

To regenerate desktop icons from `web/icon.svg`, install `librsvg2-bin` and run `scripts/icons.sh`.

Use `rustfmt` and `clippy` for Rust. Prettier reads `.prettierrc.json`. To apply it, run `npx --yes prettier@3.6.2 --write web tests scripts/*.mjs`. Desktop tests use Xvfb, a temporary D-Bus session, an isolated home and synthetic fixtures. Live tests are opt-in.

`--deb-only` builds the Debian package and skips the AppImage runtime download. Omit the flag to also build an AppImage and verify its runtime. The script remaps compiler paths and stops if the executable still contains the local home, source or configured toolchain and build directories. For custom SDKs, check that `pkg-config --variable=libdir x11` points to the target system library directory. The script compares the extracted executables byte for byte before placing the installers and `SHA256SUMS` in `dist/`.

GitHub Actions checks both packages on pushes to `main` and pull requests. Manual runs check only the Debian package. Only manual runs on `main` in a private repository upload the Debian package for up to one day. On a public repository the workflow never uploads installers or creates releases.

## Transfers and recovery

- Adaptive mode starts with up to four connections and measures throughput. The default maxima are 4 files, 8 connections per file and 32 total with 8 MiB blocks. Busy responses reduce concurrency. Account limits apply. Higher concurrency does not guarantee higher speed.
- Download checkpoints record flushed byte ranges in SQLite. The app resumes unpaused jobs on restart and preserves existing files. Finishing checks file length and MD5 when a supported server digest exists. Use a local filesystem that supports hard links.
- Clearing finished records keeps files. Removing an unfinished task deletes its own partial file after pausing and confirmation. Keep the queue database and temporary files together. Upload recovery depends on the CLI and service.
- Run `quarklauncher --help` for queue controls. Legacy import needs an account-specific manifest and stopped writers. `--inspect-cli` checks the manifest using your account without adding jobs. `--import-cli` copies verified prefixes, retains old caches and starts downloads. `--run-queue` uses the selected profile. Do not run competing writers.

## Privacy, updates and removal

- Web sessions use the system keyring when available and otherwise stay in memory. The CLI has separate credentials in `~/.config/kuake/credentials.json`. Removing an account from the desktop does not revoke other sessions or erase external credentials. Profile metadata, queues and local stars are under `~/.local/state/quarklauncher/`. Thumbnail cache is under `~/.cache/quarklauncher/`. XDG directory overrides are honored. Video previews use temporary loopback URLs.
- Startup update checks are disabled by default. Optional checks use an authenticated `gh` with read access to `fyan1998/QuarkLauncher` and only report stable releases. There is no automatic installation.
- Disable autostart, remove stored accounts as needed, then quit before uninstalling. Run `sudo apt remove quarklauncher` for the Debian package, or remove the AppImage. For the user install, move `~/.local/bin/quarklauncher`, `~/.local/opt/quarklauncher`, `~/.local/share/applications/io.github.fyan1998.quarklauncher.desktop` and the three `apps/io.github.fyan1998.quarklauncher.png` icons under `~/.local/share/icons/hicolor/` to the trash. This preserves data, queues and the separate CLI.

## License and reporting

Original code is under [MIT](LICENSE). The free offering and intended use do not add license restrictions. [Other components](THIRD_PARTY.md) retain their licenses. Reports should include the version, OS and sanitized reproduction steps. Omit credentials, signed URLs and personal files.
