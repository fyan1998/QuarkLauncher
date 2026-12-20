use super::*;
use std::{collections::VecDeque, time::UNIX_EPOCH};

pub(super) fn modified(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |v| v.as_nanos() as u64)
}
struct Scan<'a>(&'a AtomicUsize);
impl Drop for Scan<'_> {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Relaxed);
    }
}
fn start(value: &AtomicUsize) -> Result<Scan<'_>> {
    value
        .compare_exchange(0, 1, Ordering::SeqCst, Ordering::Relaxed)
        .map_err(|_| "scan-busy")?;
    Ok(Scan(value))
}
impl Engine {
    pub async fn downloads(&self, ids: &[String]) -> Result<Added> {
        let _scan = start(&self.scanning)?;
        if ids.is_empty() {
            return Err("selection".into());
        }
        let opt = self.shared.settings.read().clone();
        fs::create_dir_all(&opt.folder).map_err(|_| "folder")?;
        let base = opt.folder.canonicalize().map_err(|_| "folder")?;
        let mut summary = Added::default();
        let mut entries = VecDeque::new();
        let mut visited = HashSet::new();
        let managed: HashSet<_> = self
            .queue
            .lock()
            .jobs
            .iter()
            .filter(|j| !j.upload && !j.phase.finished())
            .map(Job::path)
            .collect();
        let mut tasks = vec![];
        for fid in ids {
            let item = self.cloud.item(fid)?;
            let title = name(&item.name)?.to_owned();
            let rel = PathBuf::from(&title);
            let group = if item.folder { id() } else { String::new() };
            entries.push_back((item, rel, group, title));
        }
        while let Some((item, rel, group, title)) = entries.pop_front() {
            if self.stop.is_cancelled() {
                return Err("cancelled".into());
            }
            if !visited.insert(item.fid.clone()) {
                summary.duplicates += 1;
                continue;
            }
            self.scanning.store(visited.len(), Ordering::Relaxed);
            if !item.record.is_empty() {
                return Err("refresh".into());
            }
            let path = safe_join(&base, &rel)?;
            if !managed.contains(&path) && self.monitor.lock().reserved(&path) {
                return Err("external-reserved".into());
            }
            if item.folder {
                let list = self.cloud.list(&item.fid).await?;
                if list.is_empty() {
                    fs::create_dir_all(&path).map_err(|_| "folder")?;
                }
                summary.folders += 1;
                for child in list {
                    let Ok(s) = name(&child.name) else {
                        summary.skipped += 1;
                        continue;
                    };
                    let sub = rel.join(s);
                    entries.push_back((child, sub, group.clone(), title.clone()))
                }
            } else {
                let mut j = Job::new(item, base.clone(), rel, opt.block as u64 * MIB);
                j.group = group;
                j.title = title;
                tasks.push(j)
            }
        }
        self.add(tasks, &mut summary)?;
        Ok(summary)
    }
    pub async fn uploads(&self, local: Vec<PathBuf>, parent: &str) -> Result<Added> {
        let _scan = start(&self.scanning)?;
        if !crate::cloud::cli_available() {
            return Err("need-cli".into());
        }
        if local.is_empty() {
            return Err("selection".into());
        }
        valid_id(parent)?;
        let ancestors = self.cloud.ancestors(parent).await?;
        let cloud_path = ancestors.last().map(|i| i.path.clone()).unwrap_or_default();
        let block = self.shared.settings.read().block as u64 * MIB;
        let mut todo = VecDeque::new();
        for path in local {
            if !path.is_absolute() || path.is_symlink() {
                return Err("symlink".into());
            }
            let path = path.canonicalize().map_err(|_| "missing")?;
            let title = name(
                path.file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("invalid-name")?,
            )?
            .to_owned();
            let base = path.parent().ok_or("invalid-name")?.to_owned();
            let group = if path.is_dir() { id() } else { String::new() };
            todo.push_back((base, PathBuf::from(&title), group, title, parent.to_owned()))
        }
        let mut summary = Added::default();
        let mut tasks = vec![];
        let mut children: HashMap<String, Vec<Item>> = HashMap::new();
        while let Some((base, rel, group, title, pdir)) = todo.pop_front() {
            if self.stop.is_cancelled() {
                return Err("cancelled".into());
            }
            let path = safe_join(&base, &rel)?;
            let meta = path.symlink_metadata().map_err(|_| "missing")?;
            let file_name = name(
                path.file_name()
                    .and_then(|v| v.to_str())
                    .ok_or("invalid-name")?,
            )?
            .to_owned();
            self.scanning.fetch_add(1, Ordering::Relaxed);
            if meta.is_dir() {
                if !children.contains_key(&pdir) {
                    children.insert(pdir.clone(), self.cloud.list(&pdir).await?);
                }
                let existing = children[&pdir].iter().find(|i| i.name == file_name);
                let new_id = if let Some(row) = existing {
                    if !row.folder {
                        return Err("conflict".into());
                    }
                    row.fid.clone()
                } else {
                    let result = self.cloud.mkdir(&pdir, &file_name).await?;
                    let fid = crate::cloud::txt(&result, "fid");
                    if fid.is_empty() {
                        let rows = self.cloud.list(&pdir).await?;
                        rows.into_iter()
                            .find(|i| i.folder && i.name == file_name)
                            .ok_or("uncertain")?
                            .fid
                    } else {
                        fid
                    }
                };
                summary.folders += 1;
                for child in fs::read_dir(&path).map_err(|_| "folder")? {
                    let child = child.map_err(|_| "folder")?;
                    if child.path().is_symlink() || child.file_name().to_str().is_none() {
                        summary.skipped += 1;
                        continue;
                    }
                    todo.push_back((
                        base.clone(),
                        rel.join(child.file_name()),
                        group.clone(),
                        title.clone(),
                        new_id.clone(),
                    ))
                }
            } else if meta.is_file() {
                let remote = format!("{}/{}", cloud_path, rel.to_str().ok_or("invalid-name")?);
                let item = Item {
                    name: file_name,
                    path: remote,
                    size: meta.len(),
                    parent: pdir,
                    ..Default::default()
                };
                let mut j = Job::new(item, base, rel, block);
                j.stamp = modified(&meta);
                j.upload = true;
                j.group = group;
                j.title = title;
                tasks.push(j);
            } else {
                summary.skipped += 1;
            }
        }
        self.add(tasks, &mut summary)?;
        Ok(summary)
    }
    pub async fn takeover(&self, key: &str) -> Result<Added> {
        let _scan = start(&self.scanning)?;
        let paths = self
            .queue
            .lock()
            .jobs
            .iter()
            .filter(|j| !j.upload)
            .map(Job::path)
            .collect();
        let plan = self.monitor.lock().plan(key, &paths)?;
        let tasks = self.resolve(key, &plan).await?;
        self.monitor.lock().plan(key, &paths)?;
        let mut summary = Added::default();
        self.add(tasks, &mut summary)?;
        Ok(summary)
    }
    pub(super) async fn resolve(&self, key: &str, plan: &external::Plan) -> Result<Vec<Job>> {
        let mut tasks = Vec::new();
        let mut folders = HashMap::new();
        let block = self.shared.settings.read().block as u64 * MIB;
        let mut root = None;
        for source in &plan.files {
            if self.stop.is_cancelled() {
                return Err("cancelled".into());
            }
            self.scanning.fetch_add(1, Ordering::Relaxed);
            let metadata = if let Some(seed) = &source.prefix {
                self.cloud.item_info(&seed.fid).await?
            } else {
                if root.is_none() {
                    let mut candidates = vec![];
                    for folder in self.cloud.list("0").await?.into_iter().filter(|i| {
                        i.folder && matches!(i.name.as_str(), "来自：分享" | "来自:分享")
                    }) {
                        candidates.extend(
                            self.cloud
                                .list(&folder.fid)
                                .await?
                                .into_iter()
                                .filter(|i| i.name == plan.title && i.folder),
                        );
                    }
                    if candidates.is_empty() {
                        candidates = self
                            .cloud
                            .search(&plan.title)
                            .await?
                            .into_iter()
                            .filter(|i| i.name == plan.title && i.folder)
                            .collect()
                    }
                    if candidates.len() != 1 {
                        return Err("external-ambiguous".into());
                    }
                    root = Some(candidates[0].fid.clone())
                }
                let mut current = root.clone().ok_or("refresh")?;
                let mut out = None;
                for part in source.rel.components() {
                    if !folders.contains_key(&current) {
                        folders.insert(current.clone(), self.cloud.list(&current).await?);
                    }
                    let item = folders[&current]
                        .iter()
                        .find(|f| Some(f.name.as_str()) == part.as_os_str().to_str())
                        .ok_or("missing")?
                        .clone();
                    current = item.fid.clone();
                    out = Some(item)
                }
                out.ok_or("missing")?
            };
            if metadata.folder
                || metadata.size != source.size
                || source.rel.file_name().and_then(|n| n.to_str()) != Some(&metadata.name)
            {
                return Err("changed".into());
            }
            let mut j = Job::new(metadata, plan.base.clone(), source.rel.clone(), block);
            j.group = key.into();
            j.title = plan.title.clone();
            j.seed = source.prefix.as_ref().map(|p| p.path.clone());
            tasks.push(j);
        }
        Ok(tasks)
    }
}
