//! RPC used only by the packaged main document. Every account-dependent
//! command is pinned to the account that initiated the interaction.
use crate::{
    auth::{self, Accounts, Verified},
    cloud::{txt, Quark},
    common::*,
    media::Player,
    native,
    transfer::{batch, Engine},
};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use url::Url;

struct Grant {
    token: String,
    paths: Vec<PathBuf>,
    when: u64,
}
struct Connected {
    q: Arc<Quark>,
    jobs: Arc<Engine>,
    player: Player,
    trash: Mutex<HashSet<String>>,
    shares: Mutex<HashSet<String>>,
}
pub struct Desktop {
    paths: Paths,
    pub settings: Arc<RwLock<Settings>>,
    accounts: Mutex<Accounts>,
    clients: Mutex<HashMap<String, Arc<Quark>>>,
    connection: RwLock<Option<Arc<Connected>>>,
    switching: tokio::sync::RwLock<()>,
    upload: Mutex<Option<Grant>>,
    selected_folder: Mutex<Option<PathBuf>>,
    exiting: AtomicBool,
    use_cli_once: AtomicBool,
}
fn bool_arg(a: &Value, k: &str) -> bool {
    a[k].as_bool().unwrap_or(false)
}
fn ids(a: &Value) -> Result<Vec<String>> {
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    for v in a["ids"].as_array().ok_or("selection")? {
        let s = valid_id(v.as_str().ok_or("invalid-id")?)?;
        if s == "0" {
            return Err("selection".into());
        }
        if seen.insert(s) {
            selected.push(s.to_owned())
        }
    }
    if selected.is_empty() {
        return Err("selection".into());
    }
    Ok(selected)
}
fn allowed(label: &str, url: &Url) -> bool {
    label == "main"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        )
}
fn check_target(q: &Quark, fid: &str) -> Result<()> {
    if fid != "0" && !q.item(valid_id(fid)?)?.folder {
        return Err("refresh".into());
    }
    Ok(())
}
fn checked_selection(q: &Quark, ids: &[String]) -> Result<Vec<Item>> {
    ids.iter().map(|key| q.item(key)).collect()
}
fn match_keys(ids: &[String], known: &Mutex<HashSet<String>>) -> Result<()> {
    let k = known.lock();
    if ids.iter().all(|s| k.contains(s)) {
        Ok(())
    } else {
        Err("refresh".into())
    }
}
fn space(p: &std::path::Path) -> u64 {
    p.ancestors()
        .find_map(|path| fs2::available_space(path).ok())
        .unwrap_or_default()
}
impl Desktop {
    pub fn new() -> Result<Self> {
        let paths = Paths::new()?;
        let settings = Arc::new(RwLock::new(paths.settings()));
        let accounts = Mutex::new(Accounts::read(&paths.root)?);
        Ok(Self {
            paths,
            settings,
            accounts,
            clients: Default::default(),
            connection: Default::default(),
            switching: Default::default(),
            upload: Default::default(),
            selected_folder: Default::default(),
            exiting: AtomicBool::new(false),
            use_cli_once: AtomicBool::new(
                std::env::args().nth(1).as_deref() == Some("--use-kuake"),
            ),
        })
    }
    fn info(&self) -> Value {
        let prefs = self.settings.read().clone();
        let users = self.accounts.lock().clone();
        let active = self.connection.read().as_ref().map(|c| c.q.account.clone());
        json!({"version":env!("CARGO_PKG_VERSION"),"repository":REPO,
            "cli":crate::kuake::available(),"cliVersion":crate::kuake::VERSION,
            "cliSession":auth::cli_session_available(),"profiles":users.profiles,
            "active":active,"settings":prefs,"space":space(&prefs.folder)})
    }
    async fn disconnect(&self) {
        let last = self.connection.write().take();
        self.upload.lock().take();
        if let Some(c) = last {
            c.player.close();
            c.jobs.close().await
        }
    }
    async fn use_account(&self, session: Verified) -> Result<Value> {
        let q = session.client;
        let player = Player::new(q.clone(), &self.paths)?;
        let mut users = self.accounts.lock().clone();
        users.select(session.profile);
        self.disconnect().await;
        let settings = self.settings.clone();
        let jobs = batch::start_desktop(
            q.clone(),
            &self.paths,
            self.settings.clone(),
            move |upload, count| native::notify(settings.read().lang == "en", upload, count),
        )
        .await?;
        if let Err(e) = users.save(&self.paths.root) {
            jobs.close().await;
            return Err(e);
        }
        *self.accounts.lock() = users;
        self.clients.lock().insert(q.account.clone(), q.clone());
        *self.connection.write() = Some(Arc::new(Connected {
            q,
            jobs,
            player,
            trash: Default::default(),
            shares: Default::default(),
        }));
        Ok(self.info())
    }
    fn grant(&self, paths: Vec<PathBuf>) -> Result<Value> {
        if paths.is_empty() {
            return Err("cancelled".into());
        }
        if self.connection.read().is_none() {
            return Err("login".into());
        }
        let token = id();
        let count = paths.len();
        let names = paths
            .iter()
            .take(3)
            .filter_map(|p| p.file_name().and_then(|v| v.to_str()).map(str::to_owned))
            .collect::<Vec<_>>();
        *self.upload.lock() = Some(Grant {
            token: token.clone(),
            paths,
            when: now(),
        });
        Ok(json!({"token":token,"names":names,"count":count}))
    }
    pub fn drop_files(&self, app: &AppHandle, paths: Vec<PathBuf>) {
        if let Ok(payload) = self.grant(paths) {
            let _ = app.emit_to("main", "upload-request", payload);
        }
    }
    async fn settings_action(&self, app: &AppHandle, args: &Value) -> Result<Value> {
        let next: Settings =
            serde_json::from_value(args["settings"].clone()).map_err(|_| "invalid-settings")?;
        next.validate()?;
        let old = self.settings.read().clone();
        if old.folder != next.folder && self.selected_folder.lock().as_ref() != Some(&next.folder) {
            return Err("folder".into());
        }
        if old.autostart != next.autostart {
            native::autostart(next.autostart)?
        }
        if let Err(e) = atomic_write(
            &self.paths.root.join("settings.json"),
            &serde_json::to_vec(&next).map_err(|_| "state")?,
        ) {
            if old.autostart != next.autostart {
                let _ = native::autostart(old.autostart);
            }
            return Err(e);
        }
        self.selected_folder.lock().take();
        *self.settings.write() = next;
        native::update_tray(app);
        Ok(self.info())
    }
    async fn handle(&self, app: &AppHandle, cmd: &str, a: &Value) -> Result<Value> {
        if self.exiting.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let lang = self.settings.read().lang.clone();
        match cmd {
            "boot" => return Ok(self.info()),
            "connect" | "web-login" => {
                let which = txt(a, "id");
                let new = if cmd == "web-login" {
                    auth::web_login(app, &lang).await?
                } else {
                    if which == "startup" && self.connection.read().is_some() {
                        return Ok(self.info());
                    }
                    let users = self.accounts.lock().clone();
                    let clients = self.clients.lock().clone();
                    let source =
                        if which == "startup" && self.use_cli_once.swap(false, Ordering::Relaxed) {
                            "cli"
                        } else {
                            &which
                        };
                    auth::load(source, &users, &clients).await?
                };
                let _guard = self.switching.write().await;
                if self.exiting.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                return self.use_account(new).await;
            }
            "forget" => {
                let _guard = self.switching.write().await;
                let key = txt(a, "id");
                let mut users = self.accounts.lock().clone();
                let p = users
                    .profiles
                    .iter()
                    .find(|p| p.id == key)
                    .ok_or("selection")?;
                if p.source == "keyring" {
                    auth::remove(key.clone()).await?
                }
                if users.selected.as_ref() == Some(&key) {
                    self.disconnect().await
                }
                self.clients.lock().remove(&key);
                users.forget(&key);
                users.save(&self.paths.root)?;
                *self.accounts.lock() = users;
                return Ok(self.info());
            }
            "settings" => return self.settings_action(app, a).await,
            "destination" => {
                let dir = native::pick(app, "destination", lang == "en")
                    .await?
                    .into_iter()
                    .next()
                    .ok_or("cancelled")?
                    .canonicalize()
                    .map_err(|_| "folder")?;
                if !dir.is_dir() {
                    return Err("folder".into());
                }
                *self.selected_folder.lock() = Some(dir.clone());
                return Ok(json!({"folder":dir,"space":space(&dir)}));
            }
            "open-default" => {
                let folder = self.settings.read().folder.clone();
                fs::create_dir_all(&folder).map_err(|_| "folder")?;
                native::open(&folder)?;
                return Ok(Value::Null);
            }
            "clipboard" => {
                native::clipboard(app, txt(a, "text"))?;
                return Ok(Value::Null);
            }
            "updates" => return native::updates().await,
            "official" | "terms" => {
                native::open_reference(cmd == "terms");
                return Ok(Value::Null);
            }
            "github" => {
                native::github(bool_arg(a, "releases"));
                return Ok(Value::Null);
            }
            "quit" => {
                exit(app);
                return Ok(Value::Null);
            }
            _ => (),
        }
        let _guard = self.switching.read().await;
        let c = self.connection.read().clone().ok_or("login")?;
        let q = &c.q;
        if txt(a, "account") != q.account {
            return Err("account-changed".into());
        }
        let key = txt(a, "id");
        let dest = txt(a, "dest");
        match cmd {
            "list" | "recent" | "search" | "favorites" | "trash" => {
                let mut crumbs = vec![];
                let mut items = match cmd {
                    "list" => {
                        crumbs = q.ancestors(&key).await?;
                        q.list(&key).await?
                    }
                    "recent" => q.recent(a["page"].as_u64().unwrap_or(1)).await?,
                    "search" => q.search(&txt(a, "query")).await?,
                    "favorites" => {
                        let mut rows = c.jobs.favorites()?.into_values().collect::<Vec<_>>();
                        for i in &mut rows {
                            if let Ok(current) = q.item(&i.fid) {
                                *i = current
                            }
                        }
                        q.remember(&rows);
                        rows
                    }
                    _ => {
                        let rows = q.trash().await?;
                        *c.trash.lock() = rows.iter().map(|i| i.record.clone()).collect();
                        rows
                    }
                };
                if cmd != "trash" {
                    let stars = c.jobs.favorites()?;
                    for i in &mut items {
                        i.starred = stars.contains_key(&i.fid)
                    }
                }
                Ok(json!({"items":items,"crumbs":crumbs}))
            }
            "profile" => {
                let profile = q.profile().await?;
                Ok(
                    json!({"total":profile.total,"used":profile.used,"member":profile.member,"name":profile.name}),
                )
            }
            "detail" => {
                q.item(&key)?;
                Ok(json!(q.item_info(&key).await?))
            }
            "mkdir" => {
                check_target(q, &dest)?;
                q.mkdir(&dest, &txt(a, "name")).await?;
                Ok(Value::Null)
            }
            "star" => {
                let items = checked_selection(q, &ids(a)?)?;
                c.jobs.mark(&items, bool_arg(a, "enabled"))?;
                Ok(Value::Null)
            }
            "rename" | "move" | "copy" | "delete" | "restore" | "revoke" => {
                let keys = ids(a)?;
                if matches!(cmd, "delete" | "revoke" | "restore") && !bool_arg(a, "confirm") {
                    return Err("confirm".into());
                }
                let items = match cmd {
                    "restore" => {
                        match_keys(&keys, &c.trash)?;
                        vec![]
                    }
                    "revoke" => {
                        match_keys(&keys, &c.shares)?;
                        vec![]
                    }
                    _ => checked_selection(q, &keys)?,
                };
                if cmd == "move" || cmd == "copy" {
                    check_target(q, &dest)?;
                    if q.ancestors(&dest)
                        .await?
                        .iter()
                        .any(|i| keys.contains(&i.fid))
                    {
                        return Err("self-move".into());
                    }
                }
                let result = q.mutate(cmd, &keys, &dest, &txt(a, "name")).await?;
                if cmd == "delete" {
                    c.jobs.mark(&items, false)?
                }
                if matches!(cmd, "rename" | "move") {
                    let stars = c.jobs.favorites()?;
                    for i in items.into_iter().filter(|i| stars.contains_key(&i.fid)) {
                        if let Ok(fresh) = q.item_info(&i.fid).await {
                            c.jobs.mark(&[fresh], true)?
                        }
                    }
                }
                Ok(result)
            }
            "shares" => {
                let rows = q.shares().await?;
                *c.shares.lock() = rows.iter().map(|r| txt(r, "id")).collect();
                Ok(json!(rows))
            }
            "share-url" => {
                match_keys(std::slice::from_ref(&key), &c.shares)?;
                q.share_url(&key).await
            }
            "share" => {
                let keys = ids(a)?;
                checked_selection(q, &keys)?;
                q.share(
                    &keys,
                    &txt(a, "name"),
                    a["days"].as_u64().ok_or("invalid-share")?,
                    &txt(a, "code"),
                )
                .await
            }
            "save-share" => {
                check_target(q, &dest)?;
                q.save_share(&txt(a, "link"), &txt(a, "code"), &dest)
                    .await?;
                Ok(Value::Null)
            }
            "preview" | "thumbnail" => c.player.preview(&key, cmd == "thumbnail").await,
            "close-preview" => {
                c.player.close();
                Ok(Value::Null)
            }
            "download" => Ok(json!(c.jobs.downloads(&ids(a)?).await?)),
            "pick" => self.grant(native::pick(app, &txt(a, "kind"), lang == "en").await?),
            "upload" => {
                check_target(q, &dest)?;
                let grant = self
                    .upload
                    .lock()
                    .take()
                    .filter(|g| g.token == key && now().saturating_sub(g.when) < 300_000)
                    .ok_or("grant")?;
                Ok(json!(c.jobs.uploads(grant.paths, &dest).await?))
            }
            "jobs" => Ok(c.jobs.snapshot(a["revision"].as_u64())),
            "control" => {
                let op = txt(a, "action");
                if op == "remove" && !bool_arg(a, "confirm") {
                    return Err("confirm".into());
                }
                c.jobs.control(&op, &ids(a)?)?;
                Ok(Value::Null)
            }
            "open-job" => {
                native::open(&c.jobs.folder_for(&key, bool_arg(a, "group"))?)?;
                Ok(Value::Null)
            }
            "takeover" => {
                if !bool_arg(a, "confirm") {
                    return Err("confirm".into());
                }
                Ok(json!(c.jobs.takeover(&key).await?))
            }
            _ => Err("unknown".into()),
        }
    }
}
pub fn exit(app: &AppHandle) {
    let app = app.clone();
    if app.state::<Desktop>().exiting.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Desktop>();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(8), state.disconnect()).await;
        app.exit(0);
    });
}
#[tauri::command]
pub async fn rpc(
    window: WebviewWindow,
    state: State<'_, Desktop>,
    cmd: String,
    args: Value,
) -> Result<Value> {
    if !allowed(window.label(), &window.url().map_err(|_| "window")?) {
        return Err("access".into());
    }
    if cmd == "notice" {
        return Ok(json!(crate::notice::text(&txt(&args, "lang"))));
    }
    #[cfg(feature = "test-ui")]
    if std::env::var_os("QUARKLAUNCHER_DEMO").is_some() {
        return crate::demo::handle(&window, &cmd, &args).await;
    }
    state.handle(window.app_handle(), &cmd, &args).await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_page_has_no_access_to_local_commands() {
        assert!(allowed("main", &Url::parse("tauri://localhost/").unwrap()));
        for u in [
            "https://pan.quark.cn/",
            "tauri://localhost.evil/",
            "https://evil@tauri.localhost/",
            "file:///tmp/file",
            "http://127.0.0.1:3000",
        ] {
            assert!(!allowed("main", &Url::parse(u).unwrap()))
        }
        assert!(!allowed("login", &Url::parse("tauri://localhost").unwrap()));
    }
    #[test]
    fn actions_never_accept_the_root_or_empty_selections() {
        assert!(ids(&json!({"ids":[]})).is_err());
        assert!(ids(&json!({"ids":["0"]})).is_err());
        assert_eq!(
            ids(&json!({"ids":["abc","abc","def"]})).unwrap(),
            ["abc", "def"]
        );
    }
}
