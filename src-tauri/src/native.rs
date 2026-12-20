use crate::{
    common::*,
    desktop::{self, Desktop},
};
use gtk::prelude::*;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};
pub fn present(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let en = lang == "en";
    let item = |key: &str, title: &str| MenuItem::with_id(app, key, title, true, None::<&str>);
    let show = item(
        "show",
        if en {
            "Open QuarkLauncher"
        } else {
            "打开 QuarkLauncher"
        },
    )?;
    let jobs = item("jobs", if en { "Transfers" } else { "传输中心" })?;
    let quit = item(
        "quit",
        if en {
            "Quit and save progress"
        } else {
            "保存进度并退出"
        },
    )?;
    let menu = Menu::with_items(app, &[&show, &jobs, &quit])?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))?;
        return Ok(());
    }
    let mut b = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("QuarkLauncher");
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone())
    }
    b.on_menu_event(|app, event| match event.id().as_ref() {
        "show" => present(app),
        "jobs" => {
            present(app);
            let _ = app.emit_to("main", "navigate", "transfers");
        }
        "quit" => desktop::exit(app),
        _ => (),
    })
    .build(app)?;
    Ok(())
}
pub fn update_tray(app: &AppHandle) {
    let state = app.state::<Desktop>();
    let settings = state.settings.read().clone();
    if settings.tray {
        if tray(app, &settings.lang).is_ok() {
            if let Some(t) = app.tray_by_id("main-tray") {
                let _ = t.set_visible(true);
            }
        }
    } else if let Some(t) = app.tray_by_id("main-tray") {
        let _ = t.set_visible(false);
    }
}
pub fn notify(en: bool, upload: bool, count: usize) {
    let label = match (en, upload) {
        (true, true) => format!("Uploaded {count} item(s)"),
        (true, false) => format!("Downloaded {count} item(s)"),
        (false, true) => format!("已完成 {count} 个文件的上传"),
        (false, false) => format!("已完成 {count} 个文件的下载"),
    };
    let mut cmd = std::process::Command::new("/usr/bin/notify-send");
    cmd.args([
        "--app-name=QuarkLauncher",
        "--icon=folder-download",
        "QuarkLauncher",
        &label,
    ]);
    launch(cmd)
}
fn launch(mut cmd: std::process::Command) {
    if let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
pub async fn pick(app: &AppHandle, kind: &str, en: bool) -> Result<Vec<PathBuf>> {
    let file = kind == "files";
    let multiple = kind != "destination";
    if !matches!(kind, "files" | "directory" | "destination") {
        return Err("selection".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let parent = handle
            .get_webview_window("main")
            .and_then(|w| w.gtk_window().ok());
        let title = match (file, en) {
            (true, true) => "Select files",
            (true, false) => "选择文件",
            (false, true) => "Select folder",
            (false, false) => "选择文件夹",
        };
        let dialog = gtk::FileChooserDialog::with_buttons(
            Some(title),
            parent.as_ref(),
            if file {
                gtk::FileChooserAction::Open
            } else {
                gtk::FileChooserAction::SelectFolder
            },
            &[
                (
                    if en { "Cancel" } else { "取消" },
                    gtk::ResponseType::Cancel,
                ),
                (
                    if en { "Select" } else { "选择" },
                    gtk::ResponseType::Accept,
                ),
            ],
        );
        dialog.set_select_multiple(multiple);
        dialog.set_local_only(true);
        dialog.set_modal(true);
        let paths = if dialog.run() == gtk::ResponseType::Accept {
            dialog.filenames()
        } else {
            vec![]
        };
        dialog.close();
        let _ = tx.send(paths);
    })
    .map_err(|_| "window")?;
    rx.await.map_err(|_| "window".into())
}
pub fn clipboard(app: &AppHandle, text: String) -> Result<()> {
    if text.len() > 2048 || !text.starts_with("https://pan.quark.cn/s/") {
        return Err("invalid-share".into());
    }
    app.run_on_main_thread(move || {
        let c = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        c.set_text(&text);
        c.store();
    })
    .map_err(|_| "window".into())
}
pub fn open(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("folder".into());
    }
    let mut cmd = std::process::Command::new("/usr/bin/xdg-open");
    cmd.arg(path);
    launch(cmd);
    Ok(())
}
pub fn open_reference(terms: bool) {
    let mut cmd = std::process::Command::new("/usr/bin/xdg-open");
    cmd.arg(if terms {
        crate::notice::TERMS
    } else {
        crate::notice::OFFICIAL
    });
    launch(cmd)
}
pub fn github(releases: bool) {
    let mut cmd = std::process::Command::new("/usr/bin/xdg-open");
    cmd.arg(format!(
        "https://github.com/{REPO}{}",
        if releases { "/releases" } else { "" }
    ));
    launch(cmd)
}
pub async fn updates() -> Result<Value> {
    let gh = [
        dirs::home_dir().unwrap_or_default().join(".local/bin/gh"),
        PathBuf::from("/usr/bin/gh"),
        PathBuf::from("/usr/local/bin/gh"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or("need-gh")?;
    let out = tokio::time::timeout(
        Duration::from_secs(20),
        tokio::process::Command::new(gh)
            .args([
                "api",
                "--hostname",
                "github.com",
                &format!("repos/{REPO}/releases?per_page=20"),
                "--jq",
                ".[] | select(.draft == false and .prerelease == false) | .tag_name",
            ])
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "timeout")?
    .map_err(|_| "need-gh")?;
    if !out.status.success() {
        return Err("github-auth".into());
    }
    Ok(latest(&String::from_utf8_lossy(&out.stdout)))
}
fn latest(text: &str) -> Value {
    use semver::Version;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("package version");
    let newest = text
        .lines()
        .filter_map(|l| Version::parse(l.trim().trim_start_matches('v')).ok())
        .filter(|v| v.pre.is_empty())
        .max();
    json!({"available":newest.as_ref().is_some_and(|n|n>&current),"version":newest.map(|t|t.to_string()),"current":current.to_string()})
}
fn exec_path(path: &Path) -> Result<String> {
    let path = path.to_str().ok_or("autostart")?;
    if path.chars().any(char::is_control) {
        return Err("autostart".into());
    }
    Ok(path
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace(char::from(96), "\\\\\u{60}")
        .replace('%', "%%"))
}
pub fn autostart(enable: bool) -> Result<()> {
    let dir = dirs::config_dir().ok_or("home")?.join("autostart");
    let file = dir.join("io.github.fyan1998.quarklauncher.desktop");
    if !enable {
        if file.is_file() {
            fs::remove_file(file).map_err(|_| "autostart")?
        }
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(|_| "autostart")?;
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .unwrap_or(std::env::current_exe().map_err(|_| "autostart")?);
    let data=format!("[Desktop Entry]\nType=Application\nName=QuarkLauncher\nExec=\"{}\" --background\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",exec_path(&exe)?);
    atomic_write(&file, data.as_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_highest_stable_semver_not_lexicographic_order() {
        let r = latest("v9.2.0\nv9.13.1\nv10.0.0-beta.1\nuntagged");
        assert_eq!(r["version"], "9.13.1");
        assert_eq!(r["available"], true);
        assert_eq!(latest("")["available"], false);
    }
    #[test]
    fn refuses_multiline_autostart_paths() {
        assert!(exec_path(Path::new("/tmp/a\nName=other")).is_err());
        assert!(exec_path(Path::new("/tmp/a%f")).unwrap().contains("%%"))
    }
}
