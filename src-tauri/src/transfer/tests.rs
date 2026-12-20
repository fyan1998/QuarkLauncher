use super::*;
use async_trait::async_trait;
use reqwest::Response;
use tauri::http::Response as Http;
use url::Url;

struct Origin {
    bytes: Vec<u8>,
    calls: Mutex<Vec<(u64, u64)>>,
    mode: &'static str,
    signs: AtomicUsize,
}
#[async_trait]
impl Source for Origin {
    async fn sign(&self, _: &Item) -> Result<Url> {
        self.signs.fetch_add(1, Ordering::SeqCst);
        Ok(Url::parse("https://test.drive.quark.cn/download").unwrap())
    }
    async fn get(&self, _: &Url, a: u64, b: u64) -> Result<Response> {
        let n = {
            let mut calls = self.calls.lock();
            calls.push((a, b));
            calls.len()
        };
        if self.mode == "stall" && a != 0 {
            tokio::time::sleep(Duration::from_secs(30)).await
        }
        let mut bytes = self.bytes[a as usize..b as usize].to_vec();
        let mut status = 206;
        match self.mode {
            "full" => status = 200,
            "overlong" => bytes.push(0),
            "short" if n == 1 => bytes.truncate(bytes.len() / 2),
            "expired" if n == 1 => status = 403,
            "busy" if n == 1 => status = 429,
            _ => (),
        }
        let range = if self.mode == "bad-range" {
            "bytes 0-1/2".into()
        } else {
            format!("bytes {a}-{}/{}", b - 1, self.bytes.len())
        };
        Ok(Http::builder()
            .status(status)
            .header("content-range", range)
            .header(
                "etag",
                if self.mode == "changed" && n > 1 {
                    "B"
                } else {
                    "A"
                },
            )
            .body(bytes)
            .unwrap()
            .into())
    }
}
struct Rig {
    _root: tempfile::TempDir,
    j: Job,
    r: Arc<Resources>,
    source: Arc<Origin>,
}
impl Rig {
    fn new(mode: &'static str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let source = Arc::new(Origin {
            bytes: (0..32779).map(|i| (i % 211) as u8).collect(),
            mode,
            calls: Default::default(),
            signs: AtomicUsize::new(0),
        });
        let j = Job::new(
            Item {
                fid: "file1".into(),
                name: "demo.bin".into(),
                size: source.bytes.len() as u64,
                ..Default::default()
            },
            tmp.path().to_owned(),
            "demo.bin".into(),
            8192,
        );
        let r = Self::open(&j, &source);
        r.db.save(&[&j]).unwrap();
        Self {
            _root: tmp,
            j,
            r,
            source,
        }
    }
    fn open(j: &Job, source: &Arc<Origin>) -> Arc<Resources> {
        let db = Arc::new(Store::open(&j.base.join("db.sqlite")).unwrap());
        let settings = Settings::default();
        let governor = Mutex::new(Governor::new(Instant::now(), &settings));
        Arc::new(Resources {
            pool: tokio::sync::Semaphore::new(32),
            source: source.clone(),
            db,
            settings: Arc::new(RwLock::new(settings)),
            governor,
            pacer: Pacer::new(),
        })
    }
    async fn run(&self, n: usize) -> Result<()> {
        run_download(&self.j, &Arc::new(Live::new(n, 0)), &self.r).await
    }
    fn matches(&self) {
        assert_eq!(fs::read(self.j.path()).unwrap(), self.source.bytes);
        assert!(!self.j.temporary().exists())
    }
}
#[tokio::test]
async fn assembles_non_aligned_blocks_and_only_signs_once() {
    let rig = Rig::new("ok");
    rig.run(4).await.unwrap();
    rig.matches();
    assert_eq!(rig.source.signs.load(Ordering::SeqCst), 1);
    let mut calls = rig.source.calls.lock().clone();
    calls.sort();
    assert_eq!(
        calls,
        [
            (0, 8192),
            (8192, 16384),
            (16384, 24576),
            (24576, 32768),
            (32768, 32779)
        ]
    );
}
#[tokio::test]
async fn refuses_wrong_ranges_extra_data_and_changed_etags() {
    for (mode, error) in [
        ("bad-range", "range"),
        ("full", "range"),
        ("overlong", "range"),
        ("changed", "changed"),
    ] {
        let rig = Rig::new(mode);
        assert_eq!(rig.run(1).await.unwrap_err(), error);
        assert!(!rig.j.path().exists());
        if mode == "overlong" {
            assert!(rig.r.db.pieces(&rig.j.id).unwrap().is_empty())
        }
    }
}
#[tokio::test]
async fn handles_a_small_whole_response_and_zero_byte_files() {
    let mut rig = Rig::new("full");
    rig.j.block = 64 * 1024;
    rig.run(1).await.unwrap();
    rig.matches();
    let mut rig = Rig::new("ok");
    rig.j.item.size = 0;
    rig.run(2).await.unwrap();
    assert_eq!(rig.j.path().metadata().unwrap().len(), 0);
    assert!(rig.source.calls.lock().is_empty());
}
#[tokio::test]
async fn retries_only_the_unread_suffix() {
    let rig = Rig::new("short");
    rig.run(1).await.unwrap();
    rig.matches();
    assert_eq!(rig.source.calls.lock()[1], (4096, 8192));
}
#[tokio::test]
async fn refreshes_expired_urls_and_reduces_load_on_429() {
    let rig = Rig::new("expired");
    rig.run(1).await.unwrap();
    rig.matches();
    assert_eq!(rig.source.signs.load(Ordering::SeqCst), 2);
    let rig = Rig::new("busy");
    rig.run(1).await.unwrap();
    rig.matches();
    assert_eq!(rig.r.governor.lock().limit, 2);
}
#[tokio::test]
async fn cancellation_keeps_durable_progress_and_does_not_publish() {
    let rig = Rig::new("stall");
    let live = Arc::new(Live::new(1, 0));
    let task = run_download(&rig.j, &live, &rig.r);
    let cancel = async {
        while rig.source.calls.lock().len() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await
        }
        live.stop.cancel();
    };
    let (result, _) =
        tokio::time::timeout(Duration::from_secs(3), async { tokio::join!(task, cancel) })
            .await
            .unwrap();
    assert_eq!(result.unwrap_err(), "cancelled");
    assert_eq!(rig.r.db.pieces(&rig.j.id).unwrap().get(&0), Some(&8192));
    assert!(!rig.j.path().exists())
}
#[test]
fn queue_uses_sqlite_with_the_wal_page_size_fix() {
    // RUSTSEC-2026-0459. Check the linked library, including bundled builds.
    assert!(
        rusqlite::version_number() >= 3_054_000,
        "SQLite {} predates the WAL fix",
        rusqlite::version()
    );
}

#[test]
fn unrepresentable_checkpoint_rolls_back_the_entire_batch() {
    let rig = Rig::new("ok");
    let db = &rig.r.db;
    let id = &rig.j.id;
    db.checkpoint(id, &[(0, 811)]).unwrap();
    assert!(db.checkpoint(id, &[(0, 8192), (1, u64::MAX)]).is_err());
    assert_eq!(db.pieces(id).unwrap(), [(0, 811)].into());
    assert_eq!(db.load().unwrap()[0].got, 811);
}

#[tokio::test]
async fn restart_uses_sqlite_offsets_not_sparse_file_length() {
    use std::os::unix::fs::FileExt;
    let mut rig = Rig::new("ok");
    let tmp = fs::File::create_new(rig.j.temporary()).unwrap();
    tmp.set_len(rig.j.item.size).unwrap();
    tmp.write_all_at(&rig.source.bytes[0..811], 0).unwrap();
    tmp.write_all_at(&rig.source.bytes[16384..24576], 16384)
        .unwrap();
    tmp.sync_all().unwrap();
    rig.r
        .db
        .bind(&rig.j.id, &range::identity(&tmp.metadata().unwrap()))
        .unwrap();
    rig.r
        .db
        .checkpoint(&rig.j.id, &[(0, 811), (2, 8192)])
        .unwrap();
    drop(tmp);
    rig.r = Rig::open(&rig.j, &rig.source);
    let jobs = rig.r.db.load().unwrap();
    assert_eq!(jobs[0].got, 9003);
    rig.run(3).await.unwrap();
    rig.matches();
    let calls = rig.source.calls.lock();
    assert!(calls.contains(&(811, 8192)));
    assert!(!calls.iter().any(|&(a, _)| a == 16384));
}
#[tokio::test]
async fn accepts_an_already_published_inode_after_interrupted_commit() {
    let rig = Rig::new("ok");
    rig.run(4).await.unwrap();
    rig.run(4).await.unwrap();
    rig.matches();
    assert_eq!(rig.source.calls.lock().len(), 5);
}
#[tokio::test]
async fn never_overwrites_existing_destinations_or_follows_a_symlink() {
    use std::os::unix::fs::symlink;
    let rig = Rig::new("ok");
    fs::write(rig.j.path(), b"mine").unwrap();
    assert_eq!(rig.run(4).await.unwrap_err(), "conflict");
    assert_eq!(fs::read(rig.j.path()).unwrap(), b"mine");
    let rig = Rig::new("ok");
    let other = rig.j.base.join("real");
    fs::write(&other, b"mine").unwrap();
    symlink(&other, rig.j.temporary()).unwrap();
    assert!(rig.run(4).await.is_err());
    assert_eq!(fs::read(other).unwrap(), b"mine");
}
#[tokio::test]
async fn checksum_mismatch_keeps_the_partial_private() {
    let mut rig = Rig::new("ok");
    rig.j.item.checksum = "0".repeat(32);
    assert_eq!(rig.run(4).await.unwrap_err(), "checksum");
    assert!(rig.j.temporary().is_file());
    assert!(!rig.j.path().exists());
}
#[tokio::test]
async fn imports_only_verified_prefixes_and_keeps_original_cache() {
    for valid in [true, false] {
        let mut rig = Rig::new("ok");
        let part = rig.j.base.join("data.part");
        let mut prefix = rig.source.bytes[..9001].to_vec();
        if !valid {
            prefix[0] ^= 123
        }
        fs::write(&part, &prefix).unwrap();
        rig.j.seed = Some(part.clone());
        if valid {
            rig.run(3).await.unwrap();
            rig.matches();
            assert!(rig.source.calls.lock().contains(&(9001, 16384)))
        } else {
            assert_eq!(rig.run(3).await.unwrap_err(), "changed");
            assert!(!rig.j.path().exists())
        }
        assert_eq!(fs::read(part).unwrap(), prefix);
    }
}
#[tokio::test]
async fn persists_bookmarks_paused_jobs_priority_and_deduplicates_by_content() {
    let rig = Rig::new("ok");
    let paths = Paths {
        root: rig.j.base.clone(),
        legacy: rig.j.base.clone(),
        cache: rig.j.base.clone(),
    };
    let q = Arc::new(Quark::new("fake=value".into()).unwrap());
    let engine = Engine::open(q, &paths, rig.r.settings.clone(), |_, _| {}).unwrap();
    let mut j = rig.j.clone();
    j.phase = Phase::Paused;
    j.item.checksum = "abc".into();
    let mut same = j.clone();
    same.id = id();
    same.rel = "another-name".into();
    same.item.fid = "new-fid".into();
    let mut added = Added::default();
    engine.add(vec![j.clone(), same], &mut added).unwrap();
    assert_eq!(added.added, 1);
    assert_eq!(added.duplicates, 1);
    engine
        .control("priority", std::slice::from_ref(&j.id))
        .unwrap();
    engine.mark(&[j.item.clone()], true).unwrap();
    assert!(engine.favorites().unwrap().contains_key(&j.item.fid));
    let entries = engine.shared.db.load().unwrap();
    assert_eq!(entries[0].phase, Phase::Paused);
    assert!(entries[0].priority);
    engine.control("remove", &[j.id]).unwrap();
    assert!(engine.shared.db.load().unwrap().is_empty());
    engine.close().await;
}
#[test]
fn legacy_progress_ignores_sparse_length_and_does_not_count_managed_files_twice() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    let paths = Paths {
        root: p.to_owned(),
        legacy: p.to_owned(),
        cache: p.join("quarklauncher"),
    };
    let base = p.join("group");
    fs::create_dir(&base).unwrap();
    let spec = json!([{"folder":base,"split":p,"files":{"old":128000,"done":3,"../escape":1}}]);
    fs::write(p.join("key.external.json"), spec.to_string()).unwrap();
    fs::write(base.join("done"), b"yes").unwrap();
    let sparse = fs::File::create_new(p.join(format!("{}.part", hash("group/old")))).unwrap();
    sparse.set_len(128000).unwrap();
    let mut m = external::Monitor::open(&paths, "key");
    assert!(!m.reserved(&base));
    assert!(m.reserved(&base.join("old")));
    assert!(!m.reserved(&base.join("new")));
    assert!(!m.reserved(&base.join("done")));
    let rows = m.snapshot(&HashSet::new());
    assert_eq!(rows[0]["got"], 3);
    assert_eq!(rows[0]["total"], 2);
    let mut owned = HashSet::new();
    owned.insert(base.join("old"));
    assert_eq!(m.snapshot(&owned)[0]["status"], "done");
    owned.clear();
    owned.insert(base.join("done"));
    assert_eq!(m.snapshot(&owned)[0]["status"], "external");
}

#[tokio::test]
async fn only_one_writer_can_own_an_account_until_a_clean_handoff() {
    let rig = Rig::new("ok");
    let paths = Paths {
        root: rig.j.base.clone(),
        legacy: rig.j.base.clone(),
        cache: rig.j.base.clone(),
    };
    let cloud = Arc::new(Quark::new("fake=value".into()).unwrap());
    let connect = || {
        Engine::connect(
            cloud.clone(),
            &paths,
            rig.r.settings.clone(),
            |_, _| {},
            false,
        )
    };
    let engine = connect().unwrap();
    let mut job = rig.j.clone();
    job.phase = Phase::Paused;
    job.group = id();
    job.rel = "album/part/video.mp4".into();
    engine
        .add(vec![job.clone()], &mut Added::default())
        .unwrap();
    assert!(matches!(connect(),Err(e) if e=="queue-in-use"));
    engine.close().await;
    let desktop = connect().unwrap();
    assert_eq!(desktop.snapshot(None)["jobs"][0]["status"], "paused");
    assert_eq!(
        desktop.folder_for(&job.id, true).unwrap(),
        job.base.join("album")
    );
    assert_eq!(
        desktop.folder_for(&job.id, false).unwrap(),
        job.base.join("album/part")
    );
    desktop.close().await;
    job.group = hash(job.base.as_os_str().as_encoded_bytes());
    assert_eq!(job.folder(), job.base);
}

#[tokio::test]
async fn import_validation_obeys_the_connection_limit_and_can_be_cancelled() {
    let mut rig = Rig::new("ok");
    let seed = rig.j.base.join("data.part");
    fs::write(&seed, &rig.source.bytes[..9001]).unwrap();
    rig.j.seed = Some(seed);
    rig.r.governor.lock().limit = 1;
    let permit = tokio::time::timeout(Duration::from_secs(1), rig.r.permit(8))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(permit.num_permits(), 1);
    let live = Arc::new(Live::new(1, 0));
    let mut run = Box::pin(run_download(&rig.j, &live, &rig.r));
    assert!(tokio::time::timeout(Duration::from_millis(100), &mut run)
        .await
        .is_err());
    assert!(rig.source.calls.lock().is_empty());
    live.stop.cancel();
    let result = tokio::time::timeout(Duration::from_secs(1), run)
        .await
        .unwrap();
    assert_eq!(result.unwrap_err(), "cancelled");
    drop(permit);
    rig.run(1).await.unwrap();
    rig.matches();
}
