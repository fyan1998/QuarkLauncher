//! Opt-in, read-only throughput comparison against existing CLI data.
//! No real filenames or account identifiers are included in the output.
use super::*;
use async_trait::async_trait;
use reqwest::Response;
use std::os::unix::fs::FileExt;
use url::Url;

struct Sample {
    cloud: Arc<Quark>,
    link: Url,
    requests: Mutex<Vec<(u64, u64)>>,
}
#[async_trait]
impl Source for Sample {
    async fn sign(&self, _: &Item) -> Result<Url> {
        Ok(self.link.clone())
    }
    async fn get(&self, link: &Url, a: u64, b: u64) -> Result<Response> {
        self.requests.lock().push((a, b));
        self.cloud.range(link, a, b).await
    }
}
async fn measure(
    job: &Job,
    res: &Arc<Resources>,
    lanes: usize,
    initial: u64,
    max: u64,
) -> Result<f64> {
    let live = Arc::new(Live::new(lanes, initial));
    let t = Instant::now();
    let stop = async {
        while live.transferred.load(Ordering::Relaxed) < max
            && t.elapsed() < Duration::from_secs(25)
        {
            tokio::time::sleep(Duration::from_millis(25)).await
        }
        live.stop.cancel()
    };
    let (result, _) = tokio::join!(run_download(job, &live, res), stop);
    let elapsed = t.elapsed().as_secs_f64();
    if let Err(e) = result {
        if e != "cancelled" {
            return Err(e);
        }
    }
    let durable = res.db.pieces(&job.id)?.values().sum::<u64>();
    if durable != live.got.load(Ordering::Relaxed) || durable <= initial {
        return Err("checkpoint mismatch".into());
    }
    let speed = (durable - initial) as f64 / elapsed / 1e6;
    eprintln!(
        "{} lanes, {} durable bytes in {:.2}s, {:.2} MB/s",
        lanes,
        durable - initial,
        elapsed,
        speed
    );
    Ok(speed)
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires a running CLI transfer and a matching legacy account manifest"]
async fn compare_and_verify_resume() -> Result<()> {
    if std::env::var("QUARKLAUNCHER_MEASURE").as_deref() != Ok("read-only") {
        return Err("explicit consent required".into());
    }
    let cloud = Arc::new(crate::live::session()?);
    let tmp = tempfile::tempdir().map_err(|_| "tmp")?;
    let paths = Paths {
        root: tmp.path().to_owned(),
        cache: dirs::cache_dir().ok_or("cache")?.join("quarklauncher"),
        legacy: dirs::state_dir().ok_or("state")?.join("qingzhou"),
    };
    let mon = external::Monitor::open(&paths, &cloud.account);
    let samples = mon.samples();
    let aggregate = || {
        samples
            .iter()
            .filter_map(|(p, _)| fs::metadata(&p.path).ok().map(|v| v.len()))
            .sum::<u64>()
    };
    let before = aggregate();
    let start = Instant::now();
    let (file, size) = samples
        .iter()
        .filter(|(p, n)| *n > 1024 * MIB && p.path.metadata().is_ok_and(|m| m.len() > 400 * MIB))
        .max_by_key(|(_, n)| *n)
        .ok_or("need larger sample")?;
    let item = cloud
        .item_info(&file.fid)
        .await
        .map_err(|e| format!("info {e}"))?;
    if item.size != *size {
        return Err("size mismatch".into());
    }
    let origin = Arc::new(Sample {
        link: cloud.signed(&item).await.map_err(|e| format!("sign {e}"))?,
        cloud,
        requests: Default::default(),
    });
    let job = Job::new(item, tmp.path().to_owned(), "sample.bin".into(), 4 * MIB);
    let prefs = Settings {
        mode: Mode::Manual,
        lanes: 16,
        ..Default::default()
    };
    let open = || -> Result<Arc<Resources>> {
        Ok(Arc::new(Resources {
            pool: tokio::sync::Semaphore::new(32),
            source: origin.clone(),
            db: Arc::new(Store::open(&tmp.path().join("benchmark.sqlite"))?),
            settings: Arc::new(RwLock::new(prefs.clone())),
            governor: Mutex::new(Governor::new(Instant::now(), &prefs)),
            pacer: Pacer::new(),
        }))
    };
    let r = open()?;
    r.db.save(&[&job])?;
    tokio::time::sleep(Duration::from_secs(12).saturating_sub(start.elapsed())).await;
    let baseline = aggregate().saturating_sub(before) as f64 / start.elapsed().as_secs_f64() / 1e6;
    eprintln!(
        "CLI aggregate, {:.2} seconds, {baseline:.2} MB/s",
        start.elapsed().as_secs_f64()
    );
    let fast = measure(&job, &r, 16, 0, 144 * MIB).await?;
    let pieces = r.db.pieces(&job.id)?;
    let initial = pieces.values().sum::<u64>();
    drop(r);
    origin.requests.lock().clear();
    let r = open()?;
    let again = measure(&job, &r, 8, initial, 64 * MIB).await?;
    for &(a, _) in origin.requests.lock().iter() {
        if a % job.block != *pieces.get(&(a / job.block)).unwrap_or(&0) {
            return Err("overlapping resume".into());
        }
    }
    let partial = fs::File::open(job.temporary()).map_err(|_| "partial")?;
    let old = fs::File::open(&file.path).map_err(|_| "source")?;
    let mut compared = 0;
    for (num, len) in r.db.pieces(&job.id)? {
        let at = num * job.block;
        let mut buf = vec![0; len as usize];
        let mut original = buf.clone();
        partial
            .read_exact_at(&mut buf, at)
            .map_err(|_| "partial read")?;
        old.read_exact_at(&mut original, at)
            .map_err(|_| "cache read")?;
        if original != buf {
            return Err("byte mismatch".into());
        }
        compared += len;
    }
    eprintln!("Verified {compared} bytes, no duplicate ranges. CLI {baseline:.2}, first {fast:.2}, resumed {again:.2} MB/s.");
    Ok(())
}
