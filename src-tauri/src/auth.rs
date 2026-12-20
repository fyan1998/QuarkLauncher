//! The renderer can select an account by opaque ID. It cannot read credentials.
use crate::{
    cloud::{account_key, Quark},
    common::*,
};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{webview::NewWindowResponse, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Accounts {
    pub selected: Option<String>,
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub signed_out: bool,
}
impl Accounts {
    fn file(root: &Path) -> PathBuf {
        root.join("accounts.json")
    }
    pub fn read(root: &Path) -> Result<Self> {
        match fs::read(Self::file(root)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "state".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err("state".into()),
        }
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        atomic_write(
            &Self::file(root),
            &serde_json::to_vec(self).map_err(|_| "state")?,
        )
    }
    pub fn select(&mut self, profile: Profile) {
        self.selected = Some(profile.id.clone());
        self.signed_out = false;
        self.profiles.retain(|p| p.id != profile.id);
        self.profiles.insert(0, profile);
    }
    pub fn forget(&mut self, id: &str) {
        self.profiles.retain(|p| p.id != id);
        if self.selected.as_deref() == Some(id) {
            self.selected = None;
            self.signed_out = true;
        }
    }
}
fn cli_file() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .ok_or("home")?
        .join("kuake/credentials.json"))
}
pub fn cli_session_available() -> bool {
    cli_file().is_ok_and(|p| p.is_file())
}
fn external(path: &Path) -> Result<String> {
    if path.is_symlink() || path.metadata().map_err(|_| "login")?.len() > 131072 {
        return Err("login".into());
    }
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(path).map_err(|_| "login")?).map_err(|_| "login")?;
    data["cookie"]
        .as_str()
        .or_else(|| data["Cookie"].as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "login".into())
}
fn keychain(id: &str) -> Result<Entry> {
    if id.len() != 64 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err("invalid-id".into());
    }
    Entry::new(APP_ID, id).map_err(|_| "keyring".into())
}
pub async fn remove(id: String) -> Result<()> {
    tokio::task::spawn_blocking(move || match keychain(&id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("keyring".into()),
    })
    .await
    .map_err(|_| "keyring")?
}
pub struct Verified {
    pub client: Arc<Quark>,
    pub profile: Profile,
}
pub async fn verify(raw: String, source: &str) -> Result<Verified> {
    let q = Arc::new(Quark::new(raw)?);
    let mut profile = q.profile().await?;
    profile.source = source.into();
    profile.saved = matches!(source, "keyring" | "cli");
    Ok(Verified { client: q, profile })
}
pub async fn load(
    which: &str,
    accounts: &Accounts,
    sessions: &HashMap<String, Arc<Quark>>,
) -> Result<Verified> {
    let id = match which {
        "cli" => return verify(external(&cli_file()?)?, "cli").await,
        "startup" if accounts.signed_out => return Err("login".into()),
        // Fresh installs only read a session after the user chooses its source.
        "startup" => accounts.selected.as_deref().ok_or("login")?,
        x => x,
    };
    let profile = accounts
        .profiles
        .iter()
        .find(|p| p.id == id)
        .ok_or("login")?;
    if let Some(q) = sessions.get(id) {
        let mut p = q.profile().await?;
        p.source = profile.source.clone();
        p.saved = profile.saved;
        return Ok(Verified {
            client: q.clone(),
            profile: p,
        });
    }
    let raw = match profile.source.as_str() {
        "keyring" => {
            let key = id.to_owned();
            tokio::task::spawn_blocking(move || {
                keychain(&key)?
                    .get_password()
                    .map_err(|_| "keyring".to_string())
            })
            .await
            .map_err(|_| "keyring")??
        }
        "cli" => external(&cli_file()?)?,
        _ => return Err("login".into()),
    };
    if account_key(&raw) != id {
        return Err("expired".into());
    }
    verify(raw, &profile.source).await
}
fn login_site(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| {
            h == "quark.cn"
                || h.ends_with(".quark.cn")
                || matches!(
                    h,
                    "passport.uc.cn"
                        | "uop.quark.cn"
                        | "passport.alibaba.com"
                        | "login.taobao.com"
                        | "passport.taobao.com"
                        | "open.weixin.qq.com"
                        | "qr.alipay.com"
                )
        })
}
pub async fn web_login(app: &AppHandle, lang: &str) -> Result<Verified> {
    let page = Url::parse(crate::notice::OFFICIAL).map_err(|_| "network")?;
    let (mut session, raw) =
        login_flow(app, lang, page, login_site, |raw| verify(raw, "web")).await?;
    // Only remember a validated account after the user has finished in the
    // isolated window. Closing the window during verification cancels it.
    let profile = &mut session.profile;
    let key = profile.id.clone();
    profile.saved = tokio::task::spawn_blocking(move || {
        keychain(&key).is_ok_and(|v| v.set_password(&raw).is_ok())
    })
    .await
    .unwrap_or(false);
    profile.source = if profile.saved { "keyring" } else { "memory" }.into();
    Ok(session)
}

pub(crate) async fn login_flow<T, F, Fut>(
    app: &AppHandle,
    lang: &str,
    page: Url,
    allow: impl Fn(&Url) -> bool + Send + 'static,
    check: F,
) -> Result<(T, String)>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    if let Some(w) = app.get_webview_window("login") {
        let _ = w.set_focus();
        return Err("login-open".into());
    }
    let login = WebviewWindowBuilder::new(app, "login", WebviewUrl::External(page.clone()))
        .title(if lang == "en" {
            "Quark · Sign in"
        } else {
            "夸克网盘 · 网页登录"
        })
        .inner_size(1000., 730.)
        .min_inner_size(640., 500.)
        .center()
        .incognito(true)
        .disable_drag_drop_handler()
        .on_navigation(allow)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
        .map_err(|_| "window")?;
    let mut last_failure = String::from("timeout");
    for _ in 0..400 {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        if app.get_webview_window("login").is_none() {
            return Err("cancelled".into());
        }
        let w = login.clone();
        let url = page.clone();
        let Ok(Ok(jar)) = tokio::task::spawn_blocking(move || w.cookies_for_url(url)).await else {
            continue;
        };
        let cookies = jar
            .iter()
            .filter(|v| !v.value().is_empty())
            .map(|c| (c.name(), c.value()))
            .collect::<HashMap<_, _>>();
        if !cookies.contains_key("__pus") || !cookies.contains_key("__puus") {
            continue;
        }
        let raw = cookies
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        match check(raw.clone()).await {
            Ok(session) => {
                if app.get_webview_window("login").is_none() {
                    return Err("cancelled".into());
                }
                login.destroy().map_err(|_| "cancelled")?;
                crate::native::present(app);
                return Ok((session, raw));
            }
            Err(e) => {
                last_failure = e;
                tokio::time::sleep(std::time::Duration::from_secs(4)).await
            }
        }
    }
    let _ = login.destroy();
    Err(last_failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_only_at_official_sites() {
        for u in ["https://pan.quark.cn/", "https://passport.uc.cn/login"] {
            assert!(login_site(&Url::parse(u).unwrap()))
        }
        for u in [
            "http://pan.quark.cn/",
            "https://pan.quark.cn.evil.example/",
            "https://attacker@pan.quark.cn/",
            "file:///etc/hosts",
            "tauri://localhost",
        ] {
            assert!(!login_site(&Url::parse(u).unwrap()))
        }
    }
    #[tokio::test]
    async fn first_launch_waits_for_an_explicit_choice() {
        let result = load("startup", &Accounts::default(), &HashMap::new()).await;
        assert!(matches!(result, Err(e) if e == "login"));
    }
    #[test]
    fn logout_prevents_silent_reimport() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = Accounts::default();
        store.select(Profile {
            id: "alpha".into(),
            ..Default::default()
        });
        store.select(Profile {
            id: "beta".into(),
            ..Default::default()
        });
        store.forget("alpha");
        assert!(!store.signed_out);
        store.forget("beta");
        store.save(tmp.path()).unwrap();
        let read = Accounts::read(tmp.path()).unwrap();
        assert!(read.selected.is_none() && read.signed_out);
    }
}
