//! Non-interactive transfer mode. Kept independent from the window runtime.
//! The file lock and explicit handoff prevent two engines opening the same queue.
use super::*;
use crate::auth;

pub fn invoke() -> bool {
    let Some(action) = std::env::args().nth(1) else {
        return false;
    };
    if !matches!(
        action.as_str(),
        "--inspect-cli" | "--import-cli" | "--run-queue"
    ) {
        return false;
    }
    let result = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(6)
        .enable_all()
        .build()
        .map_err(|_| "runtime".to_string())
        .and_then(|rt| rt.block_on(run(&action)));
    if let Err(e) = result {
        eprintln!("i-kuake: {e}");
        std::process::exit(1)
    }
    true
}
fn signal(paths: &Paths, key: &str) -> PathBuf {
    paths.root.join(format!("{key}.handoff"))
}
pub async fn start_desktop(
    q: Arc<Quark>,
    paths: &Paths,
    settings: Arc<RwLock<Settings>>,
    notify: impl Fn(bool, usize) + Send + Sync + Clone + 'static,
) -> Result<Arc<Engine>> {
    let path = signal(paths, &q.account);
    for retry in 0..250 {
        match Engine::open(q.clone(), paths, settings.clone(), notify.clone()) {
            Err(e) if e == "queue-in-use" => {
                if retry % 30 == 0 {
                    atomic_write(&path, b"desktop")?
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            other => return other,
        }
    }
    Err("queue-in-use".into())
}
async fn run(action: &str) -> Result<()> {
    let paths = Paths::new()?;
    let accounts = auth::Accounts::read(&paths.root)?;
    let which = if action == "--run-queue" {
        "startup"
    } else {
        "cli"
    };
    let v = auth::load(which, &accounts, &paths, &Default::default()).await?;
    let flag = signal(&paths, &v.client.account);
    let settings = Arc::new(RwLock::new(paths.settings()));
    let engine = Engine::connect(v.client, &paths, settings, |_, _| {}, false)?;
    if flag.exists() {
        fs::remove_file(&flag).map_err(|_| "state")?;
    }
    if action != "--run-queue" {
        let read_only = action == "--inspect-cli";
        let owned = engine
            .queue
            .lock()
            .jobs
            .iter()
            .filter(|j| !j.upload)
            .map(Job::path)
            .collect();
        let keys = engine.monitor.lock().keys();
        let mut tasks = Vec::new();
        let mut selected = Vec::new();
        for key in keys {
            let plan = engine.monitor.lock().inspect(&key, &owned, read_only);
            match plan {
                Ok(plan) => {
                    let rows = engine.resolve(&key, &plan).await?;
                    eprintln!(
                        "Resolved group of {} files with {} CLI prefixes",
                        rows.len(),
                        rows.iter().filter(|j| j.seed.is_some()).count()
                    );
                    selected.push(key);
                    tasks.extend(rows);
                }
                Err(e) if e == "selection" => continue,
                Err(e) => return Err(e),
            }
        }
        if tasks.is_empty() {
            return Err("selection".into());
        }
        let mut targets = HashSet::new();
        let mut fids = HashSet::new();
        let mut bytes = 0u64;
        for j in &tasks {
            j.check()?;
            if !targets.insert(j.path()) || !fids.insert(&j.item.fid) {
                return Err("duplicate".into());
            }
            bytes = bytes.checked_add(j.item.size).ok_or("no-space")?;
            if let Some(seed) = &j.seed {
                let m = seed.symlink_metadata().map_err(|_| "invalid-part")?;
                if !m.is_file() || m.len() > j.item.size {
                    return Err("invalid-part".into());
                }
            }
        }
        eprintln!("Preflight verified {} files, {} bytes", tasks.len(), bytes);
        if read_only {
            for path in tasks.iter().map(|j| &j.base).collect::<HashSet<_>>() {
                if fs2::available_space(path).map_err(|_| "folder")? < bytes + 8 * MIB {
                    return Err("no-space".into());
                }
            }
            return Ok(());
        }
        for key in &selected {
            engine.monitor.lock().plan(key, &owned)?;
        }
        // Start with data already in the local cache, interleaving groups.
        tasks.sort_by_key(|j| (j.seed.is_none(), j.item.size));
        let mut summary = Added::default();
        engine.add(tasks, &mut summary)?;
        if summary.duplicates > 0 {
            return Err("conflict".into());
        }
        eprintln!("Imported {} files", summary.added);
    }
    engine.start();
    let mut last = Instant::now() - Duration::from_secs(20);
    loop {
        if flag.is_file() {
            engine.close().await;
            eprintln!("Queue saved for desktop");
            return Ok(());
        }
        let (active, done, failed) = {
            let q = engine.queue.lock();
            let mut errors: BTreeMap<String, usize> = BTreeMap::new();
            for j in &q.jobs {
                if j.phase == Phase::Failed {
                    *errors.entry(j.error.clone()).or_default() += 1;
                }
            }
            let pending = q.jobs.iter().filter(|j| j.phase.ready()).count();
            if last.elapsed() >= Duration::from_secs(15) || pending == 0 {
                let got = q
                    .jobs
                    .iter()
                    .map(|j| {
                        q.active
                            .get(&j.id)
                            .map_or(j.got, |a| a.live.got.load(Ordering::Relaxed))
                    })
                    .sum::<u64>();
                let g = engine.shared.governor.lock();
                eprintln!(
                    "{} pending, {} bytes saved, {:.2} MB/s, {} lanes, errors {:?}",
                    pending,
                    got,
                    g.speed as f64 / 1e6,
                    g.limit,
                    errors
                );
                last = Instant::now();
            }
            (q.active.len(), pending == 0, !errors.is_empty())
        };
        if active == 0 && done {
            engine.close().await;
            return if failed { Err("failed".into()) } else { Ok(()) };
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
