//! A durable, account-scoped scheduler. Paths and remote URLs stay on the Rust side.
pub mod batch;
pub mod external;
pub(crate) use range::validate;
mod governor;
#[cfg(test)]
mod measurement;
mod range;
mod scan;
mod store;
#[cfg(test)]
mod tests;

use crate::{cloud::Quark, common::*};
use futures_util::FutureExt;
use governor::{distribute, Governor, Pacer};
use parking_lot::{Mutex, RwLock};
use range::{run_download, Source};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use store::Store;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Queued,
    Running,
    Paused,
    Failed,
    Done,
    Skipped,
}
impl Phase {
    fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Skipped)
    }
    fn ready(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Job {
    id: String,
    item: Item,
    group: String,
    title: String,
    base: PathBuf,
    rel: PathBuf,
    block: u64,
    upload: bool,
    priority: bool,
    phase: Phase,
    error: String,
    created: u64,
    #[serde(default)]
    seed: Option<PathBuf>,
    #[serde(default)]
    stamp: u64,
    #[serde(skip)]
    got: u64,
}
impl Job {
    fn new(item: Item, base: PathBuf, rel: PathBuf, block: u64) -> Self {
        let title = item.name.clone();
        Self {
            id: id(),
            group: String::new(),
            title,
            base,
            rel,
            block,
            upload: false,
            priority: false,
            phase: Phase::Queued,
            error: String::new(),
            created: now(),
            got: 0,
            seed: None,
            stamp: 0,
            item,
        }
    }
    fn path(&self) -> PathBuf {
        self.base.join(&self.rel)
    }
    fn temporary(&self) -> PathBuf {
        self.path()
            .with_file_name(format!(".quarklauncher-{}.part", self.id))
    }
    fn check(&self) -> Result<()> {
        if !self.base.is_absolute()
            || self.rel.is_absolute()
            || self.rel.as_os_str().is_empty()
            || self.id.len() != 32
            || !self.id.bytes().all(|b| b.is_ascii_hexdigit())
            || self.item.size > i64::MAX as u64
            || self.item.folder
        {
            return Err("invalid-name".into());
        }
        for c in self.rel.components() {
            if let std::path::Component::Normal(s) = c {
                name(s.to_str().ok_or("invalid-name")?)?;
            } else {
                return Err("invalid-name".into());
            }
        }
        name(&self.item.name)?;
        if !self.upload {
            valid_id(&self.item.fid)?;
        }
        if self.block == 0
            || self.block > 32 * MIB
            || self.item.size.div_ceil(self.block) > 5_000_000
        {
            return Err("invalid-settings".into());
        }
        Ok(())
    }
    fn segments(&self) -> u64 {
        self.item.size.div_ceil(self.block)
    }
    fn remaining(&self) -> u64 {
        self.item.size.saturating_sub(self.got)
    }
    fn folder(&self) -> PathBuf {
        if self.group.is_empty() {
            self.path().parent().unwrap_or(&self.base).to_owned()
        } else if !self.upload
            && self.group.len() == 64
            && self.group == hash(self.base.as_os_str().as_encoded_bytes())
        {
            // Legacy manifests store the group directory as the base.
            self.base.clone()
        } else {
            self.rel
                .iter()
                .next()
                .map_or_else(|| self.base.clone(), |folder| self.base.join(folder))
        }
    }
    fn row(&self, r: Option<&Active>) -> Value {
        let (got, speed, lanes) = r
            .map(|a| {
                (
                    a.live.got.load(Ordering::Relaxed),
                    a.speed,
                    a.live.connections.load(Ordering::Relaxed),
                )
            })
            .unwrap_or((self.got, 0, 0));
        json!({"id":self.id,"name":self.item.name,"path":self.path(),"folderPath":self.folder(),"remote":self.item.path,"group":self.group,"title":self.title,"upload":self.upload,"created":self.created,"priority":self.priority,"status":self.phase,"error":self.error,"size":self.item.size,"got":got,"speed":speed,"lanes":lanes,"busy":r.is_some()})
    }
}

struct Live {
    stop: CancellationToken,
    wanted: AtomicUsize,
    connections: AtomicUsize,
    got: AtomicU64,
    transferred: AtomicU64,
}
impl Live {
    fn new(slots: usize, got: u64) -> Self {
        Self {
            stop: CancellationToken::new(),
            wanted: AtomicUsize::new(slots),
            connections: AtomicUsize::new(0),
            got: AtomicU64::new(got),
            transferred: AtomicU64::new(0),
        }
    }
}
struct Active {
    live: Arc<Live>,
    speed: u64,
    measured: Instant,
    last: u64,
}
struct Queue {
    jobs: Vec<Job>,
    active: HashMap<String, Active>,
    revision: u64,
}
struct Resources {
    pool: tokio::sync::Semaphore,
    source: Arc<dyn Source>,
    db: Arc<Store>,
    settings: Arc<RwLock<Settings>>,
    governor: Mutex<Governor>,
    pacer: Pacer,
}
impl Resources {
    async fn permit(&self, slots: usize) -> Result<tokio::sync::SemaphorePermit<'_>> {
        loop {
            {
                let g = self.governor.lock();
                // An upload may have been scheduled before a lower limit took effect.
                let slots = slots.min(g.limit);
                if 32 - self.pool.available_permits() + slots <= g.limit {
                    if let Ok(p) = self.pool.try_acquire_many(slots as u32) {
                        return Ok(p);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }
}
pub struct Engine {
    cloud: Arc<Quark>,
    lock: Mutex<Option<fs::File>>,
    shared: Arc<Resources>,
    queue: Mutex<Queue>,
    stop: CancellationToken,
    wake: Notify,
    notify: Box<dyn Fn(bool, usize) + Send + Sync>,
    pub monitor: Mutex<external::Monitor>,
    pub scanning: AtomicUsize,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub added: usize,
    pub duplicates: usize,
    pub folders: usize,
    pub skipped: usize,
}
impl Engine {
    pub fn open(
        q: Arc<Quark>,
        paths: &Paths,
        settings: Arc<RwLock<Settings>>,
        notify: impl Fn(bool, usize) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        Self::connect(q, paths, settings, notify, true)
    }
    fn connect(
        q: Arc<Quark>,
        paths: &Paths,
        settings: Arc<RwLock<Settings>>,
        notify: impl Fn(bool, usize) + Send + Sync + 'static,
        run: bool,
    ) -> Result<Arc<Self>> {
        let lease = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.root.join(format!("{}.lock", q.account)))
            .map_err(|_| "state")?;
        fs2::FileExt::try_lock_exclusive(&lease).map_err(|_| "queue-in-use")?;
        let db = Arc::new(Store::open(
            &paths.root.join(format!("{}.sqlite", q.account)),
        )?);
        let jobs = db.load()?;
        let monitor = external::Monitor::open(paths, &q.account);
        let governor = Mutex::new(Governor::new(Instant::now(), &settings.read()));
        let shared = Arc::new(Resources {
            pool: tokio::sync::Semaphore::new(32),
            source: q.clone(),
            db,
            settings,
            governor,
            pacer: Pacer::new(),
        });
        let engine = Arc::new(Self {
            cloud: q,
            lock: Mutex::new(Some(lease)),
            shared,
            queue: Mutex::new(Queue {
                jobs,
                active: HashMap::new(),
                revision: 0,
            }),
            stop: CancellationToken::new(),
            wake: Notify::new(),
            notify: Box::new(notify),
            monitor: Mutex::new(monitor),
            scanning: AtomicUsize::new(0),
        });
        if run {
            engine.start()
        }
        Ok(engine)
    }
    fn start(self: &Arc<Self>) {
        let worker = self.clone();
        tokio::spawn(async move {
            worker.dispatch().await;
        });
    }
    pub fn mark(&self, items: &[Item], enabled: bool) -> Result<()> {
        self.shared.db.mark(items, enabled)
    }
    pub fn favorites(&self) -> Result<BTreeMap<String, Item>> {
        self.shared.db.favorites()
    }
    pub fn folder_for(&self, key: &str, group: bool) -> Result<PathBuf> {
        self.queue
            .lock()
            .jobs
            .iter()
            .find(|j| j.id == key)
            .and_then(|j| {
                if group {
                    Some(j.folder())
                } else {
                    j.path().parent().map(Path::to_owned)
                }
            })
            .ok_or_else(|| "selection".into())
    }
    pub fn snapshot(&self, revision: Option<u64>) -> Value {
        let q = self.queue.lock();
        let g = self.shared.governor.lock();
        let mut out = json!({"limit":g.limit,"speed":g.speed,"history":g.history,"throttled":g.throttled,"revision":q.revision,"scanning":self.scanning.load(Ordering::Relaxed)});
        drop(g);
        if revision != Some(q.revision) {
            out["jobs"] = Value::Array(q.jobs.iter().map(|j| j.row(q.active.get(&j.id))).collect())
        } else {
            out["changes"] = Value::Array(
                q.jobs
                    .iter()
                    .filter_map(|j| q.active.get(&j.id).map(|r| j.row(Some(r))))
                    .collect(),
            )
        }
        let paths = q
            .jobs
            .iter()
            .filter(|j| !j.upload)
            .map(Job::path)
            .collect::<HashSet<_>>();
        drop(q);
        out["external"] = self.monitor.lock().snapshot(&paths);
        out
    }
    pub async fn close(&self) {
        self.stop.cancel();
        self.wake.notify_one();
        loop {
            let wait = self.wake.notified();
            if self.queue.lock().active.is_empty() {
                break;
            }
            let _ = tokio::time::timeout(Duration::from_millis(150), wait).await;
        }
        self.lock.lock().take();
    }
    fn add(&self, jobs: Vec<Job>, summary: &mut Added) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        if self.stop.is_cancelled() {
            return Err("cancelled".into());
        }
        let mut q = self.queue.lock();
        let mut targets = HashSet::new();
        let mut ids = HashSet::new();
        let mut hashes = HashSet::new();
        let mut reservations: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut reserve = |j: &Job| -> Result<()> {
            if j.upload {
                return Ok(());
            }
            let dev = fs::metadata(&j.base).map_err(|_| "folder")?.dev();
            if let std::collections::hash_map::Entry::Vacant(v) = reservations.entry(dev) {
                v.insert((0, fs2::available_space(&j.base).map_err(|_| "folder")?));
            }
            let (need, left) = reservations.get_mut(&dev).ok_or("folder")?;
            *need = need.saturating_add(j.remaining());
            if *need > left.saturating_sub(8 * MIB) {
                return Err("no-space".into());
            }
            Ok(())
        };
        let mut unique = |j: &Job| {
            if j.upload {
                return targets.insert((true, PathBuf::from(&j.item.path)));
            }
            let fid = (j.item.fid.clone(), j.item.size);
            let checksum = (j.item.checksum.to_lowercase(), j.item.size);
            let key = (false, j.path());
            if targets.contains(&key)
                || ids.contains(&fid)
                || (j.group.is_empty() && !checksum.0.is_empty() && hashes.contains(&checksum))
            {
                return false;
            }
            targets.insert(key);
            ids.insert(fid);
            if !checksum.0.is_empty() {
                hashes.insert(checksum);
            }
            true
        };
        for j in &q.jobs {
            if !j.phase.finished()
                || (!j.upload && j.path().metadata().is_ok_and(|m| m.len() == j.item.size))
            {
                unique(j);
            }
            if j.phase.ready() && !j.upload && j.base.exists() {
                reserve(j)?;
            }
        }
        let mut pending = Vec::new();
        for j in jobs {
            j.check()?;
            let target = safe_join(&j.base, &j.rel)?;
            if (!j.upload && target.try_exists().map_err(|_| "folder")?) || !unique(&j) {
                summary.duplicates += 1;
                continue;
            }
            reserve(&j)?;
            pending.push(j);
        }
        self.shared.db.save(&pending.iter().collect::<Vec<_>>())?;
        summary.added += pending.len();
        q.jobs.extend(pending);
        q.revision += 1;
        drop(q);
        self.wake.notify_one();
        Ok(())
    }
    pub fn control(&self, action: &str, ids: &[String]) -> Result<()> {
        let keys: HashSet<_> = ids.iter().collect();
        if keys.is_empty() {
            return Err("selection".into());
        }
        let mut q = self.queue.lock();
        if action == "remove" && q.active.keys().any(|id| keys.contains(id)) {
            return Err("pause-first".into());
        }
        let mut edits = Vec::new();
        let mut removed = Vec::new();
        for (index, old) in q
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| keys.contains(&j.id))
        {
            let mut j = old.clone();
            match action {
                "pause" if j.phase.ready() => {
                    j.phase = Phase::Paused;
                }
                "resume" | "retry" if matches!(j.phase, Phase::Failed | Phase::Paused) => {
                    j.phase = Phase::Queued;
                    j.error.clear()
                }
                "priority" if !j.phase.finished() => {
                    j.priority = !j.priority;
                }
                "clear" if j.phase.finished() => {
                    removed.push(j.id);
                    continue;
                }
                "remove" if !q.active.contains_key(&j.id) => {
                    if !j.upload && !j.phase.finished() {
                        safe_join(&j.base, &j.rel)?;
                        let temp = j.temporary();
                        if temp.is_file() && !temp.is_symlink() {
                            let meta = fs::metadata(&temp).map_err(|_| "disk")?;
                            if !self.shared.db.owned(&j.id, &range::identity(&meta))? {
                                return Err("invalid-part".into());
                            }
                            fs::remove_file(temp).map_err(|_| "disk")?;
                        }
                    }
                    removed.push(j.id);
                    continue;
                }
                "remove" => return Err("pause-first".into()),
                "pause" | "resume" | "retry" | "priority" | "clear" => continue,
                _ => return Err("selection".into()),
            }
            edits.push((index, j))
        }
        self.shared
            .db
            .save(&edits.iter().map(|(_, j)| j).collect::<Vec<_>>())?;
        for (i, j) in edits {
            if j.phase == Phase::Paused {
                if let Some(a) = q.active.get(&j.id) {
                    a.live.stop.cancel()
                }
            }
            q.jobs[i] = j;
        }
        if !removed.is_empty() {
            self.shared.db.remove(&removed)?;
            let ids: HashSet<_> = removed.into_iter().collect();
            q.jobs.retain(|j| !ids.contains(&j.id));
        }
        q.revision += 1;
        drop(q);
        self.wake.notify_one();
        Ok(())
    }
    async fn dispatch(self: Arc<Self>) {
        loop {
            let now = Instant::now();
            let settings = self.shared.settings.read().clone();
            let (max_files, max_lanes, _) = settings.concurrency();
            let mut start = Vec::new();
            let delay = {
                let mut q = self.queue.lock();
                if self.stop.is_cancelled() {
                    for a in q.active.values() {
                        a.live.stop.cancel();
                    }
                    return;
                }
                let mut occupied = 0;
                let mut delivered = 0;
                for a in q.active.values_mut() {
                    let bytes = a.live.transferred.swap(0, Ordering::Relaxed);
                    delivered += bytes;
                    a.last += bytes;
                    occupied += a.live.connections.load(Ordering::Relaxed);
                    let dt = now.duration_since(a.measured).as_secs_f64();
                    if dt >= 0.8 {
                        let speed = (a.last as f64 / dt) as u64;
                        a.speed = if a.speed == 0 || speed == 0 {
                            speed
                        } else {
                            (a.speed * 2 + speed) / 3
                        };
                        a.last = 0;
                        a.measured = now
                    }
                }
                let limit = {
                    let mut g = self.shared.governor.lock();
                    g.configure(&settings);
                    g.tick(now, delivered, occupied);
                    g.limit
                };
                let mut ready = q
                    .jobs
                    .iter()
                    .enumerate()
                    .filter(|(_, j)| j.phase.ready())
                    .map(|(idx, j)| (idx, !j.priority))
                    .collect::<Vec<_>>();
                ready.sort_by_key(|&(_, p)| p);
                ready.truncate(max_files.min(limit));
                let demand = ready
                    .iter()
                    .map(|&(i, _)| {
                        let j = &q.jobs[i];
                        if j.upload {
                            max_lanes.min(16)
                        } else {
                            max_lanes.min(j.segments().max(1) as usize)
                        }
                    })
                    .collect::<Vec<_>>();
                let shares = distribute(&demand, limit);
                let picks = ready
                    .iter()
                    .map(|&(i, _)| q.jobs[i].id.clone())
                    .collect::<HashSet<_>>();
                for (key, a) in &q.active {
                    if !picks.contains(key) {
                        a.live.stop.cancel()
                    }
                }
                for ((index, _), slots) in ready.into_iter().zip(shares) {
                    let id = q.jobs[index].id.clone();
                    if let Some(a) = q.active.get(&id) {
                        a.live.wanted.store(slots, Ordering::Relaxed);
                        continue;
                    }
                    if q.active.len() >= max_files.min(limit) {
                        continue;
                    }
                    let j = &mut q.jobs[index];
                    j.phase = Phase::Running;
                    let live = Arc::new(Live::new(slots, j.got));
                    start.push((j.clone(), live.clone()));
                    q.active.insert(
                        id,
                        Active {
                            live,
                            speed: 0,
                            measured: now,
                            last: 0,
                        },
                    );
                    q.revision += 1;
                }
                if q.active.is_empty() {
                    Duration::from_secs(1)
                } else {
                    Duration::from_millis(225)
                }
            };
            for (j, live) in start {
                let engine = self.clone();
                tokio::spawn(async move {
                    let done = std::panic::AssertUnwindSafe(engine.run(&j, &live))
                        .catch_unwind()
                        .await
                        .unwrap_or_else(|_| Err("worker".into()));
                    engine.finish(&j.id, done);
                });
            }
            tokio::select! {_ = self.stop.cancelled()=>{},_= self.wake.notified()=>{},_ = tokio::time::sleep(delay)=>{}}
        }
    }
    async fn run(&self, j: &Job, live: &Arc<Live>) -> Result<Phase> {
        if j.upload {
            let path = safe_join(&j.base, &j.rel)?;
            let m = fs::metadata(&path).map_err(|_| "missing")?;
            if !m.is_file() || m.len() != j.item.size || scan::modified(&m) != j.stamp {
                return Err("changed".into());
            }
            let lanes = live.wanted.load(Ordering::Relaxed).clamp(1, 16);
            let permit = tokio::select! {
                _ = live.stop.cancelled() => return Err("cancelled".into()),
                p = self.shared.permit(lanes) => p?,
            };
            let lanes = permit.num_permits();
            live.connections.store(lanes, Ordering::Relaxed);
            let progress = |pct: u64| {
                let got = ((j.item.size as u128 * pct as u128) / 100) as u64;
                let last = live.got.swap(got, Ordering::Relaxed);
                live.transferred
                    .fetch_add(got.saturating_sub(last), Ordering::Relaxed);
            };
            tokio::select! {
              _=live.stop.cancelled()=>Err("cancelled".into()),
              result=self.cloud.upload(&path,&j.item.path,lanes,progress)=>Ok(if result?{Phase::Skipped}else{Phase::Done})
            }
        } else {
            run_download(j, live, &self.shared)
                .await
                .map(|_| Phase::Done)
        }
    }
    fn finish(&self, id: &str, result: Result<Phase>) {
        let mut q = self.queue.lock();
        let active = q.active.remove(id);
        q.revision += 1;
        if let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) {
            if let Some(a) = active {
                j.got = a.live.got.load(Ordering::Relaxed)
            }
            match result {
                Ok(phase) => {
                    j.phase = phase;
                    j.got = j.item.size;
                    j.error.clear();
                }
                Err(e) if e == "cancelled" => {
                    if j.phase == Phase::Running {
                        j.phase = Phase::Queued
                    }
                }
                Err(e) => {
                    j.phase = Phase::Failed;
                    j.error = e;
                }
            }
            if self.shared.db.save(&[j]).is_err() {
                j.phase = Phase::Failed;
                j.error = "state".into()
            }
            let finished = j.phase == Phase::Done;
            let upload = j.upload;
            let group = j.group.clone();
            if finished && self.shared.settings.read().notify {
                let mut count = 1;
                if !group.is_empty() {
                    let rows = q
                        .jobs
                        .iter()
                        .filter(|i| i.group == group)
                        .collect::<Vec<_>>();
                    count = if rows.iter().all(|i| i.phase.finished()) {
                        rows.len()
                    } else {
                        0
                    };
                }
                if count != 0 {
                    (self.notify)(upload, count);
                }
            }
        }
        drop(q);
        self.wake.notify_one();
    }
}
