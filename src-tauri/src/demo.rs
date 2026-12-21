//! Compiled only with the explicit test-ui feature. No RPC in this mode touches a real account.
use crate::common::*;
use gtk::prelude::*;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::OnceLock, time::Duration};
use tauri::{Manager, WebviewWindow};

fn settings() -> &'static Mutex<Settings> {
    static PREFS: OnceLock<Mutex<Settings>> = OnceLock::new();
    PREFS.get_or_init(|| {
        Mutex::new(Settings {
            folder: "/home/demo/Downloads".into(),
            theme: "light".into(),
            ..Default::default()
        })
    })
}
fn profile() -> Value {
    json!({"active":"demo","version":env!("CARGO_PKG_VERSION"),"settings":settings().lock().clone(),"space":260_181_222_400u64,"cli":crate::kuake::available(),"cliVersion":crate::kuake::VERSION,"cliSession":true,"repository":REPO,
 "profiles":[{"id":"demo","name":"演示用户","member":"SUPER_VIP","used":1_472_120_320_000u64,"total":6_000_000_000_000u64,"source":"keyring","saved":true}]})
}
pub fn start(app: &tauri::AppHandle) {
    if std::env::var_os("QUARKLAUNCHER_DEMO").is_none() {
        return;
    }
    let w = app.get_webview_window("main").unwrap();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1300)).await;
        if let Err(e) = w.eval(include_str!("../../tests/fixtures/desktop-smoke.js")) {
            eprintln!("smoke init {e}");
            w.app_handle().exit(2)
        }
    });
}
// The same incognito WebKit window and session handoff as a normal sign-in,
// using an ephemeral loopback origin and one-time test values only.
async fn test_login(app: &tauri::AppHandle, cancel: bool) -> Result<Value> {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "mock-server")?;
    let addr = listener.local_addr().map_err(|_| "mock-server")?;
    let page = url::Url::parse(&format!("http://{addr}/")).map_err(|_| "mock-url")?;
    let allowed = page.clone();
    let nonce = id();
    let headers = ["pus", "puus"]
        .iter()
        .map(|key| format!("Set-Cookie: __{key}={nonce}; HttpOnly; Path=/; SameSite=Lax\r\n"))
        .collect::<String>();
    let server = tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let _ = socket.write_all(format!("HTTP/1.1 200 OK\r\n{headers}Cache-Control: no-store\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: 4\r\n\r\nDemo").as_bytes()).await;
        }
    });
    let result = tokio::time::timeout(
        Duration::from_secs(12),
        crate::auth::login_flow(
            app,
            "en",
            page,
            move |url| url == &allowed,
            |raw| {
                let ok = ["pus", "puus"]
                    .iter()
                    .all(|key| raw.split("; ").any(|v| v == format!("__{key}={nonce}")));
                async move {
                    if !ok {
                        return Err("mock-verification".into());
                    }
                    if cancel {
                        app.get_webview_window("login")
                            .ok_or("missing-window")?
                            .destroy()
                            .map_err(|_| "mock-close")?;
                        for _ in 0..40 {
                            if app.get_webview_window("login").is_none() {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                    Ok(())
                }
            },
        ),
    )
    .await;
    server.abort();
    let verified = result.map_err(|_| "mock-timeout")?;
    if cancel {
        return match verified {
            Err(e) if e == "cancelled" => Ok(Value::Null),
            _ => Err("mock-cancel".into()),
        };
    }
    verified?;
    for _ in 0..30 {
        if app.get_webview_window("login").is_none() {
            return Ok(profile());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("login-open".into())
}
async fn screen(w: &WebviewWindow, name: &str) -> Result<()> {
    use gtk::gdk::prelude::WindowExtManual;
    let Some(target) = std::env::var_os("QUARKLAUNCHER_PREVIEWS") else {
        return Ok(());
    };
    let file = PathBuf::from(target).join(format!("{}.png", valid_id(name)?));
    let (tx, rx) = tokio::sync::oneshot::channel();
    let win = w.clone();
    w.run_on_main_thread(move || {
        let pixels = win
            .gtk_window()
            .ok()
            .and_then(|g| g.window())
            .and_then(|p| p.pixbuf(0, 0, p.width(), p.height()));
        let _ = tx.send(pixels.is_some_and(|v| v.savev(&file, "png", &[]).is_ok()));
    })
    .map_err(|_| "capture")?;
    if !rx.await.map_err(|_| "capture")? {
        return Err("capture".into());
    }
    Ok(())
}
pub async fn handle(w: &WebviewWindow, cmd: &str, args: &Value) -> Result<Value> {
    let mut data: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/demo.json")).unwrap();
    let key = args["id"].as_str().unwrap_or_default();
    match cmd {
        "boot" => {
            let mut fresh = profile();
            fresh["active"] = Value::Null;
            fresh["profiles"] = json!([]);
            Ok(fresh)
        }
        "connect" if key == "startup" => Err("login".into()),
        "connect" if key == "cli" => Ok(profile()),
        "test-cancel-login" => test_login(w.app_handle(), true).await,
        "web-login" => test_login(w.app_handle(), false).await,
        "settings" => {
            *settings().lock() =
                serde_json::from_value(args["settings"].clone()).map_err(|_| "data")?;
            Ok(profile())
        }
        "list" | "recent" | "search" | "favorites" | "trash" => {
            let mut files = if cmd == "trash" {
                data["trash"].take()
            } else {
                data["files"].take()
            };
            let rows = files.as_array_mut().unwrap();
            let mut crumbs = Vec::new();
            if cmd == "favorites" {
                rows.retain(|j| j["starred"] == true)
            }
            if cmd == "list" && key != "0" {
                crumbs.push(
                    rows.iter()
                        .find(|j| j["fid"] == key)
                        .cloned()
                        .ok_or("selection")?,
                );
                rows.retain(|j| j["folder"] == false);
            }
            if cmd == "search" {
                rows.clear();
                for i in 1..=1200 {
                    rows.push(json!({"fid":format!("row-{i}"),"name":format!("Photo {i}.png"),"size":1000+i,"updated":i}))
                }
            }
            Ok(json!({"items":files,"crumbs":crumbs}))
        }
        "jobs" => Ok(
            json!({"jobs":data["jobs"],"external":[],"revision":3,"speed":39_440_000,"limit":20,"history":data["history"],"scanning":0}),
        ),
        "shares" => Ok(data["shares"].take()),
        "profile" => Ok(profile()["profiles"][0].clone()),
        "detail" => Ok(data["files"][0].clone()),
        "thumbnail" | "preview" => Err("preview-type".into()),
        "screen" => {
            screen(w, key).await?;
            Ok(Value::Null)
        }
        "resize" => {
            let width = args["width"].as_u64().unwrap_or(1220).clamp(890, 1500) as f64;
            w.set_size(tauri::LogicalSize::new(
                width,
                if width < 1000.0 { 620. } else { 805. },
            ))
            .map_err(|_| "size")?;
            Ok(Value::Null)
        }
        "report" => {
            eprintln!("UI smoke {}", args["message"].as_str().unwrap_or("unknown"));
            w.app_handle().exit(if args["ok"] == true { 0 } else { 2 });
            Ok(Value::Null)
        }
        _ => Err("unsupported demo command".into()),
    }
}
