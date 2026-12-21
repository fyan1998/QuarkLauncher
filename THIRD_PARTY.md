# Third-party software and service names

The [MIT license](LICENSE) in this repository applies to original QuarkLauncher code. Dependencies, tools and external services retain their own terms. See the [usage notice](DISCLAIMER.en.md) and [中文声明](DISCLAIMER.md) before connecting to any service.

## Rust and web runtime

[Tauri](https://github.com/tauri-apps/tauri) and the [single-instance plugin](https://github.com/tauri-apps/plugins-workspace) provide the window, IPC, tray and single-instance integration. The Rust dependency graph also includes Tokio, reqwest, rusqlite with bundled SQLite, keyring, image, OpenSSL bindings and their dependencies. Exact versions, registry sources and checksums are in [Cargo.lock](src-tauri/Cargo.lock).

`scripts/package-linux.sh` collects the normal Linux dependency graph using Cargo and writes `usr/share/doc/quarklauncher/dependencies.txt.gz` into both packages. This includes crate names, versions, license identifiers, source links and published license texts. For each entry, the linked crates.io version provides the source code as distributed upstream. No third-party Rust sources have been modified here. In particular, MPL-covered sources can be obtained from the corresponding [cssparser](https://crates.io/crates/cssparser/0.37.0), [cssparser-macros](https://crates.io/crates/cssparser-macros/0.7.1), [dtoa-short](https://crates.io/crates/dtoa-short/0.3.5), [option-ext](https://crates.io/crates/option-ext/0.2.0) and [selectors](https://crates.io/crates/selectors/0.38.0) version pages.

`packaging/licenses/` supplies copies of the license texts for alloc-stdlib, dlopen2 / dlopen2_derive, libappindicator-sys and selectors where top-level license files were not present in the crate archive. See the associated upstream repositories listed in the generated notices.

GTK, WebKitGTK, GLib, Ayatana AppIndicator, D-Bus, Secret Service, system OpenSSL, GStreamer and system fonts are provided by the host distribution. The interface uses locally embedded HTML, CSS, JavaScript and SVG. No Quark or PKP client binary, logo or screenshot is bundled as an app asset. The screenshots in the repository show synthetic test data.

## Bundled kuake CLI

QuarkLauncher 1.1.0 ships the separate [kuake CLI v1.6.0](https://github.com/zhangjingwei/kuake_cli/releases/tag/v1.6.0) executable under its upstream [GNU AGPL v3 license](https://github.com/zhangjingwei/kuake_cli/blob/f6eb2619787a18a0d1d15da6604ff546a03399ec/LICENSE). The Git submodule at `third_party/kuake_cli` pins [commit f6eb261](https://github.com/zhangjingwei/kuake_cli/tree/f6eb2619787a18a0d1d15da6604ff546a03399ec). The [upstream README](https://github.com/zhangjingwei/kuake_cli/blob/f6eb2619787a18a0d1d15da6604ff546a03399ec/README.en.md) also describes the maintainer’s commercial licensing terms. Review the upstream terms before redistribution or commercial use.

The desktop runs the unmodified CLI as a separate process for uploads and fallback link requests. The current session is passed through the child environment. The Go SDK is part of the CLI. The desktop does not link it or install the upstream MCP server.

The Debian package and AppImage contain `kuake-LICENSE` and `kuake-source.tar.gz` in `usr/share/doc/quarklauncher/`. User installations place these files in `~/.local/opt/quarklauncher/` by default. The archive includes the CLI and SDK sources, Go module files, vendored dependencies and their licenses, Go's license and an offline build command in `kuake_cli/BUILD.txt`. To reproduce the helper, extract the archive, enter `kuake_cli/` and run that command using the recorded Go version. The packaging check compares the rebuilt executable byte for byte.

## Optional command-line tools

- [GitHub CLI](https://github.com/cli/cli) is a separate MIT-licensed tool for optional release checks. It is not required for local file management.
- Node.js and [Prettier](https://github.com/prettier/prettier) are development tools. The installed app does not start a Node.js runtime.

## AppImage

The AppImage appends its SquashFS payload to the upstream [type 2 runtime](https://github.com/AppImage/type2-runtime/releases/tag/continuous). Its checksum is pinned in `scripts/package-linux.sh`. The runtime's [license and component notices](packaging/licenses/AppImage-runtime.txt) are included in the packaged documentation. The build refuses a runtime with a different digest. Review upstream changes before replacing the pinned digest.

## External services

Quark and Quark Drive are names of third-party services. Their names describe compatibility only. Software licenses do not grant access to these services or to other people's content. [Quark Drive service agreement](https://terms.alicdn.com/legal-agreement/terms/b_end_product_protocol/20230516173016165/20230516173016165.html).
