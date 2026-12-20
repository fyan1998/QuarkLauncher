//! Read-only discovery. A handoff is an explicit import of verified data;
//! QuarkLauncher never stops another process, removes its cache or executes a script.
use super::*;
use serde::Deserialize;
use std::os::unix::fs::MetadataExt;

#[derive(Deserialize)]
struct Legacy {
    folder: PathBuf,
    files: BTreeMap<PathBuf, u64>,
    split: Option<PathBuf>,
}
#[derive(Deserialize)]
struct Identity {
    version: u64,
    fid: String,
    target: PathBuf,
}
#[derive(Clone)]
pub(super) struct Prefix {
    pub path: PathBuf,
    pub fid: String,
}
pub(super) struct ImportFile {
    pub rel: PathBuf,
    pub size: u64,
    pub prefix: Option<Prefix>,
}
pub(super) struct Plan {
    pub title: String,
    pub base: PathBuf,
    pub files: Vec<ImportFile>,
}
struct Group {
    key: String,
    title: String,
    base: PathBuf,
    split: Option<PathBuf>,
    files: Vec<(PathBuf, u64)>,
    prev: Option<(Instant, u64)>,
}
#[derive(Default)]
pub struct Monitor {
    groups: Vec<Group>,
    cache: PathBuf,
    locks: Vec<PathBuf>,
    last: Option<Instant>,
    rows: Value,
    owned: HashSet<PathBuf>,
}
fn parse<T: serde::de::DeserializeOwned>(file: &Path, max: u64) -> Option<T> {
    let m = file.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > max {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}
fn prefixes(cache: &Path) -> HashMap<PathBuf, Prefix> {
    let mut out = HashMap::new();
    let Ok(entries) = fs::read_dir(cache) else {
        return out;
    };
    for dir in entries.flatten() {
        if !dir.file_type().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let path = dir.path().join("data.part");
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
        {
            continue;
        }
        let Some(i) = parse::<Identity>(&dir.path().join("identity.json"), 65536) else {
            continue;
        };
        if i.version != 1 || valid_id(&i.fid).is_err() || !i.target.is_absolute() {
            continue;
        }
        out.insert(i.target, Prefix { path, fid: i.fid });
    }
    out
}
fn busy(locks: &[PathBuf]) -> bool {
    locks.iter().any(|p| {
        if !p.is_file() || p.is_symlink() {
            return false;
        }
        fs::File::open(p).is_ok_and(|f| fs2::FileExt::try_lock_exclusive(&f).is_err())
    })
}
fn fresh(path: &Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|elapsed| elapsed < Duration::from_secs(10))
}
impl Monitor {
    pub fn open(paths: &Paths, account: &str) -> Self {
        let name = format!("{account}.external.json");
        let spec = paths.root.join(&name);
        let mut out = Self {
            cache: paths.cache.with_file_name("kuake").join("downloads"),
            ..Default::default()
        };
        let list = parse::<Vec<Legacy>>(&spec, 64 * MIB)
            .or_else(|| parse(&paths.legacy.join(&name), 64 * MIB))
            .unwrap_or_default();
        for g in list {
            if !g.folder.is_absolute() || g.folder.is_symlink() || !g.folder.is_dir() {
                continue;
            }
            let Some(title) = g
                .folder
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            let files = g
                .files
                .into_iter()
                .filter(|(p, _)| safe_join(&g.folder, p).is_ok())
                .collect::<Vec<_>>();
            if files.is_empty() {
                continue;
            }
            if let Some(split) = &g.split {
                for key in ["native.lock", "split.lock", "check.lock"] {
                    out.locks.push(split.join(key));
                }
            }
            out.groups.push(Group {
                key: hash(g.folder.as_os_str().as_encoded_bytes()),
                title,
                files,
                base: g.folder,
                split: g.split,
                prev: None,
            })
        }
        out
    }
    pub(super) fn reserved(&self, dst: &Path) -> bool {
        // Entries originate from a sorted BTreeMap. An imported or complete
        // group must not reserve unrelated files anywhere under its folder.
        self.groups.iter().any(|g| {
            dst.strip_prefix(&g.base).is_ok_and(|rel| {
                g.files
                    .binary_search_by(|(entry, _)| entry.as_path().cmp(rel))
                    .is_ok()
                    && !dst.is_file()
            })
        })
    }
    pub(super) fn snapshot(&mut self, owned: &HashSet<PathBuf>) -> Value {
        if self.groups.is_empty() {
            return json!([]);
        }
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_secs(6))
            && self.owned == *owned
        {
            return self.rows.clone();
        }
        self.last = Some(Instant::now());
        self.owned.clone_from(owned);
        let cache = prefixes(&self.cache);
        let held = busy(&self.locks);
        let mut rows = vec![];
        for g in &mut self.groups {
            let mut total = 0;
            let mut count = 0;
            let mut size = 0;
            let mut got = 0;
            let mut active = held;
            for (rel, bytes) in &g.files {
                let target = g.base.join(rel);
                if owned.contains(&target) {
                    continue;
                }
                total += 1;
                size += bytes;
                if target
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == *bytes)
                {
                    got += bytes;
                    count += 1;
                    continue;
                }
                let mut partial = 0;
                if let Some(p) = cache.get(&target) {
                    partial = fs::metadata(&p.path).map_or(0, |m| m.len());
                    active |= fresh(&p.path);
                }
                if let Some(split) = &g.split {
                    let key = hash(format!("{}/{}", g.title, rel.display()));
                    let piece = split.join(format!("{key}.part"));
                    if let Ok(m) = piece.symlink_metadata() {
                        if m.is_file() {
                            partial = partial.max(m.blocks() * 512);
                            active |= fresh(&piece)
                        }
                    }
                }
                got += partial.min(*bytes);
            }
            if total == 0 {
                continue;
            }
            let speed = g.prev.map_or(0, |(then, n)| {
                (got.saturating_sub(n) as f64 / then.elapsed().as_secs_f64().max(1.0)) as u64
            });
            g.prev = Some((Instant::now(), got));
            rows.push(json!({"id":g.key,"name":g.title,"path":g.base,"size":size,"got":got,"count":count,"total":total,"busy":active&&count!=total,"speed":speed,"external":true,"status":if count==total{"done"}else{"external"}}));
        }
        self.rows = Value::Array(rows);
        self.rows.clone()
    }
    pub(super) fn keys(&self) -> Vec<String> {
        self.groups.iter().map(|g| g.key.clone()).collect()
    }
    pub(super) fn plan(&self, key: &str, owned: &HashSet<PathBuf>) -> Result<Plan> {
        self.inspect(key, owned, false)
    }
    pub(super) fn inspect(
        &self,
        key: &str,
        owned: &HashSet<PathBuf>,
        read_only: bool,
    ) -> Result<Plan> {
        let g = self
            .groups
            .iter()
            .find(|g| g.key == key)
            .ok_or("selection")?;
        if !read_only && busy(&self.locks) {
            return Err("external-busy".into());
        }
        let cache = prefixes(&self.cache);
        let mut files = vec![];
        for (rel, bytes) in &g.files {
            let dst = safe_join(&g.base, rel)?;
            if owned.contains(&dst) {
                continue;
            }
            if let Ok(m) = dst.symlink_metadata() {
                if !m.is_file() || m.len() != *bytes {
                    return Err("conflict".into());
                }
                continue;
            }
            let prefix = cache.get(&dst).cloned();
            if let Some(p) = &prefix {
                if !read_only && fresh(&p.path) {
                    return Err("external-busy".into());
                }
            }
            if let Some(split) = &g.split {
                let key = hash(format!("{}/{}", g.title, rel.display()));
                if split.join(format!("{key}.part")).exists() {
                    return Err("sparse-part".into());
                }
            }
            files.push(ImportFile {
                rel: rel.clone(),
                size: *bytes,
                prefix,
            });
        }
        if files.is_empty() {
            return Err("selection".into());
        }
        Ok(Plan {
            base: g.base.clone(),
            title: g.title.clone(),
            files,
        })
    }
}

#[cfg(test)]
impl Monitor {
    pub(super) fn samples(&self) -> Vec<(Prefix, u64)> {
        let cache = prefixes(&self.cache);
        self.groups
            .iter()
            .flat_map(|g| {
                g.files
                    .iter()
                    .filter_map(|(rel, n)| cache.get(&g.base.join(rel)).cloned().map(|p| (p, *n)))
            })
            .collect()
    }
}
