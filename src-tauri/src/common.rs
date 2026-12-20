use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, String>;
pub const MIB: u64 = 1024 * 1024;
pub const APP_ID: &str = "io.github.fyan1998.quarklauncher";
pub const REPO: &str = "fyan1998/QuarkLauncher";
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
pub fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn valid_id(s: &str) -> Result<&str> {
    if !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(s)
    } else {
        Err("invalid-id".into())
    }
}
pub fn name(s: &str) -> Result<&str> {
    if s.trim().is_empty()
        || s == "."
        || s == ".."
        || s.contains(['/', '\\'])
        || s.chars().any(char::is_control)
        || s.len() > 255
    {
        Err("invalid-name".into())
    } else {
        Ok(s)
    }
}
pub fn safe_join(base: &Path, rel: &Path) -> Result<PathBuf> {
    let mut output = base.to_path_buf();
    for c in rel.components() {
        if let std::path::Component::Normal(s) = c {
            let part = name(s.to_str().ok_or("invalid-name")?)?;
            output.push(part);
            if output.is_symlink() {
                return Err("symlink".into());
            }
        } else {
            return Err("invalid-name".into());
        }
    }
    if output == base {
        return Err("invalid-name".into());
    }
    Ok(output)
}
pub fn private_dir(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if path.is_symlink() {
        return Err("symlink".into());
    }
    fs::create_dir_all(path)
        .and_then(|_| fs::set_permissions(path, fs::Permissions::from_mode(0o700)))
        .map_err(|_| "state".into())
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.new", id()));
    let write = || -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    };
    write().map_err(|_| {
        let _ = fs::remove_file(tmp);
        "state".into()
    })
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Auto,
    Fast,
    Balanced,
    Limited,
    Manual,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub folder: PathBuf,
    pub files: usize,
    pub lanes: usize,
    pub block: usize,
    pub mode: Mode,
    pub ceiling: usize,
    pub speed_limit: u64,
    pub notify: bool,
    pub tray: bool,
    pub autostart: bool,
    pub updates: bool,
    pub theme: String,
    pub lang: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: dirs::download_dir()
                .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Downloads")),
            files: 4,
            lanes: 8,
            block: 8,
            mode: Mode::Auto,
            ceiling: 32,
            speed_limit: 5120,
            notify: true,
            tray: true,
            autostart: false,
            updates: false,
            theme: "system".into(),
            lang: "zh".into(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !self.folder.is_absolute()
            || !(1..=16).contains(&self.files)
            || !(1..=32).contains(&self.lanes)
            || !(1..=32).contains(&self.ceiling)
            || !(64..=1024000).contains(&self.speed_limit)
            || ![1, 2, 4, 8, 16, 32].contains(&self.block)
            || !matches!(self.theme.as_str(), "light" | "dark" | "system")
            || !matches!(self.lang.as_str(), "zh" | "en")
        {
            return Err("invalid-settings".into());
        }
        Ok(())
    }
    pub fn concurrency(&self) -> (usize, usize, usize) {
        let (files, lanes, budget) = match self.mode {
            Mode::Fast => (8, 16, 32),
            Mode::Balanced => (4, 4, 12),
            Mode::Limited => (self.files, self.lanes, 16),
            Mode::Auto => (self.files, self.lanes, 32),
            Mode::Manual => (self.files, self.lanes, 32),
        };
        (files, lanes, budget.min(self.ceiling))
    }
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub fid: String,
    pub name: String,
    pub parent: String,
    pub folder: bool,
    pub size: u64,
    pub updated: u64,
    pub created: u64,
    pub mime: String,
    pub category: String,
    pub children: u64,
    pub duration: u64,
    pub record: String,
    pub path: String,
    pub starred: bool,
    pub checksum: String,
}
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub used: u64,
    pub total: u64,
    pub member: String,
    pub saved: bool,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
    pub legacy: PathBuf,
    pub cache: PathBuf,
}
impl Paths {
    pub fn new() -> Result<Self> {
        let home = dirs::home_dir().ok_or("home")?;
        let parent = dirs::state_dir().unwrap_or_else(|| home.join(".local/state"));
        let root = parent.join("quarklauncher");
        let cache = dirs::cache_dir()
            .unwrap_or_else(|| home.join(".cache"))
            .join("quarklauncher");
        private_dir(&root)?;
        private_dir(&cache)?;
        Ok(Self {
            root,
            legacy: parent.join("qingzhou"),
            cache,
        })
    }
    pub fn settings(&self) -> Settings {
        let path = self.root.join("settings.json");
        let mut s: Settings = fs::read(if path.exists() {
            path
        } else {
            self.legacy.join("settings.json")
        })
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
        if s.validate().is_err() {
            s = Settings::default()
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_entry_and_release_source_match_the_packaged_app() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let package: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).unwrap();
        let desktop = include_str!("../../packaging/io.github.fyan1998.quarklauncher.desktop");
        assert_eq!(config["identifier"], APP_ID);
        assert_eq!(config["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(config["version"], package["version"]);
        assert_eq!(package["name"], env!("CARGO_PKG_NAME"));
        let name = config["productName"].as_str().unwrap();
        assert_eq!(REPO.split_once('/').unwrap().1, name);
        assert!(desktop.lines().any(|line| line == format!("Name={name}")));
        assert!(desktop.lines().any(|line| line == format!("Icon={APP_ID}")));
        assert!(desktop
            .lines()
            .any(|line| line == concat!("Exec=", env!("CARGO_PKG_NAME"))));
        assert!(include_str!("../../scripts/package-linux.sh")
            .contains(&format!("https://github.com/{REPO}")));
    }
    #[test]
    fn rejects_escape_and_symlinks() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        symlink("/tmp", root.path().join("redirect")).unwrap();
        for rel in ["/abc", "..", "a/../c", "redirect/file", "bad\\name", ""] {
            assert!(safe_join(root.path(), Path::new(rel)).is_err())
        }
        assert!(safe_join(root.path(), Path::new("示例/a.zip")).is_ok());
    }
    #[test]
    fn limits_download_settings() {
        let mut prefs = Settings::default();
        assert!(prefs.validate().is_ok());
        prefs.lanes = 33;
        assert!(prefs.validate().is_err());
        prefs.lanes = 8;
        prefs.block = 0;
        assert!(prefs.validate().is_err());
    }
    #[test]
    fn local_records_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let db = tempfile::tempdir().unwrap();
        let p = db.path().join("file");
        atomic_write(&p, b"first").unwrap();
        atomic_write(&p, b"second").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"second");
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
