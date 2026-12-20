//! Segment boundaries are half-open. A length or an allocated block count
//! alone is never treated as a durable checkpoint.
use super::{Job, Live, Resources};
use crate::{cloud::Quark, common::*};
use async_trait::async_trait;
use futures_util::{stream::FuturesUnordered, StreamExt};
use openssl::hash::{Hasher, MessageDigest};
use reqwest::{header, Response};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::Read,
    os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    path::Path,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use url::Url;

#[async_trait]
pub(super) trait Source: Send + Sync {
    async fn sign(&self, item: &Item) -> Result<Url>;
    async fn get(&self, link: &Url, start: u64, end: u64) -> Result<Response>;
}
#[async_trait]
impl Source for Quark {
    async fn sign(&self, item: &Item) -> Result<Url> {
        self.signed(item).await
    }
    async fn get(&self, link: &Url, start: u64, end: u64) -> Result<Response> {
        self.range(link, start, end).await
    }
}
pub(crate) fn validate(resp: &Response, start: u64, end: u64, total: u64) -> Result<String> {
    if start >= end || end > total {
        return Err("range".into());
    }
    let h = resp.headers();
    match resp.status().as_u16() {
        206 => {
            let expected = format!("bytes {start}-{}/{total}", end - 1);
            if h.get(header::CONTENT_RANGE).and_then(|s| s.to_str().ok()) != Some(expected.as_str())
            {
                return Err("range".into());
            }
        }
        200 if start == 0 && end == total => {}
        401 | 403 | 404 | 410 | 412 => return Err("refresh-url".into()),
        429 | 503 => return Err("busy".into()),
        500..=599 | 408 => return Err("network".into()),
        _ => return Err("range".into()),
    }
    if let Some(v) = h.get(header::CONTENT_LENGTH) {
        if v.to_str().ok().and_then(|n| n.parse::<u64>().ok()) != Some(end - start) {
            return Err("range".into());
        }
    }
    if h.get(header::CONTENT_ENCODING)
        .is_some_and(|v| v != "identity")
    {
        return Err("range".into());
    }
    Ok(h.get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string())
}
pub(super) fn identity(m: &Metadata) -> String {
    format!("{}-{}", m.dev(), m.ino())
}
fn disk(err: std::io::Error) -> String {
    match err.raw_os_error() {
        Some(libc::ENOSPC) | Some(libc::EDQUOT) => "no-space".into(),
        Some(libc::EEXIST) => "conflict".into(),
        _ => "disk".into(),
    }
}
fn open(j: &Job, res: &Resources) -> Result<(Arc<File>, BTreeMap<u64, u64>, bool)> {
    j.check()?;
    let dst = safe_join(&j.base, &j.rel)?;
    let dir = dst.parent().ok_or("folder")?;
    fs::create_dir_all(dir).map_err(disk)?;
    safe_join(&j.base, &j.rel)?;
    if fs::canonicalize(&j.base).map_err(disk)? != j.base {
        return Err("symlink".into());
    }
    let pieces = res.db.pieces(&j.id)?;
    let tmp = j.temporary();
    let existing = dst.symlink_metadata().ok();
    let file = if tmp.try_exists().map_err(disk)? {
        OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&tmp)
            .map_err(disk)?
    } else if existing.is_some() {
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&dst)
            .map_err(disk)?
    } else {
        if !pieces.is_empty() {
            return Err("invalid-part".into());
        }
        OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .write(true)
            .read(true)
            .open(&tmp)
            .map_err(disk)?
    };
    let m = file.metadata().map_err(disk)?;
    if !m.is_file() || m.len() > j.item.size {
        return Err("invalid-part".into());
    }
    let mut sum = 0;
    for (&num, &n) in &pieces {
        if num >= j.segments() || n > j.block || n == 0 || num * j.block + n > m.len() {
            return Err("invalid-part".into());
        }
        sum += n;
    }
    if let Some(old) = existing {
        // A crash after publication but before committing the final state.
        if identity(&old) != identity(&m)
            || sum != j.item.size
            || !res.db.owned(&j.id, &identity(&m))?
        {
            return Err("conflict".into());
        }
        if tmp.exists() {
            fs::remove_file(tmp).map_err(disk)?;
        }
        return Ok((Arc::new(file), pieces, true));
    }
    if m.nlink() != 1 {
        return Err("invalid-part".into());
    }
    res.db.bind(&j.id, &identity(&m))?;
    if fs2::available_space(dir).map_err(disk)? < j.item.size.saturating_sub(sum) {
        return Err("no-space".into());
    }
    Ok((Arc::new(file), pieces, false))
}

fn publish(job: &Job, f: &File, live: &Live) -> Result<()> {
    let path = safe_join(&job.base, &job.rel)?;
    let temp = job.temporary();
    let meta = f.metadata().map_err(disk)?;
    if meta.len() != job.item.size
        || meta.nlink() != 1
        || identity(&meta) != identity(&temp.symlink_metadata().map_err(disk)?)
    {
        return Err("invalid-part".into());
    }
    if job.item.checksum.len() == 32 && job.item.checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
        // A server-provided content checksum is only a file integrity check.
        let mut digest = Hasher::new(MessageDigest::md5()).map_err(|_| "checksum")?;
        let mut buf = vec![0; MIB as usize];
        let mut pos = 0;
        while pos < job.item.size {
            if live.stop.is_cancelled() {
                return Err("cancelled".into());
            }
            let n = f.read_at(&mut buf, pos).map_err(disk)?;
            if n == 0 {
                return Err("invalid-part".into());
            }
            digest.update(&buf[..n]).map_err(|_| "checksum")?;
            pos += n as u64;
        }
        let bytes = digest.finish().map_err(|_| "checksum")?;
        let text: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if !text.eq_ignore_ascii_case(&job.item.checksum) {
            return Err("checksum".into());
        }
    }
    if live.stop.is_cancelled() {
        return Err("cancelled".into());
    }
    f.sync_all().map_err(disk)?;
    // Atomic create-if-absent: never replace a user's existing file.
    fs::hard_link(&temp, &path).map_err(disk)?;
    fs::remove_file(temp).map_err(disk)?;
    if let Some(dir) = path.parent() {
        if let Ok(fd) = File::open(dir) {
            let _ = fd.sync_all();
        }
    }
    Ok(())
}
struct Download<'a> {
    job: &'a Job,
    live: &'a Arc<Live>,
    res: &'a Arc<Resources>,
    file: Arc<File>,
    link: Mutex<Option<(Instant, Url)>>,
    etag: parking_lot::Mutex<Option<String>>,
}
struct Connection<'a>(&'a Live);
impl Drop for Connection<'_> {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::Relaxed);
    }
}
impl Download<'_> {
    async fn signed(&self) -> Result<Url> {
        let mut link = self.link.lock().await;
        if let Some((t, u)) = &*link {
            if t.elapsed() < Duration::from_secs(480) {
                return Ok(u.clone());
            }
        }
        let u = self.res.source.sign(&self.job.item).await?;
        *link = Some((Instant::now(), u.clone()));
        Ok(u)
    }
    async fn persist(&self, pieces: Vec<(u64, u64)>) -> Result<()> {
        if pieces.is_empty() {
            return Ok(());
        }
        let db = self.res.db.clone();
        let id = self.job.id.clone();
        let f = self.file.clone();
        tokio::task::spawn_blocking(move || {
            f.sync_data().map_err(disk)?;
            db.checkpoint(&id, &pieces)
        })
        .await
        .map_err(|_| "disk")?
    }
    async fn request(&self, start: u64, end: u64) -> Result<Response> {
        let u = self.signed().await?;
        let resp = self.res.source.get(&u, start, end).await?;
        match validate(&resp, start, end, self.job.item.size) {
            Ok(tag) => {
                let mut etag = self.etag.lock();
                if let Some(prev) = etag.as_ref() {
                    if prev != &tag {
                        return Err("changed".into());
                    }
                } else {
                    self.res.db.etag(&self.job.id, &tag)?;
                    *etag = Some(tag)
                }
                Ok(resp)
            }
            Err(e) => {
                if e == "refresh-url" {
                    let mut cached = self.link.lock().await;
                    if cached.as_ref().is_some_and(|(_, url)| url == &u) {
                        *cached = None
                    }
                }
                if e == "busy" {
                    self.res.governor.lock().busy(Instant::now());
                }
                Err(e)
            }
        }
    }
    async fn verify_prefix(&self, src: &File, n: u64) -> Result<()> {
        let _permit = self.res.permit(1).await?;
        self.live.connections.fetch_add(1, Ordering::Relaxed);
        let _guard = Connection(self.live);
        for start in [0, n.saturating_sub(65536)] {
            let end = (start + 65536).min(n);
            let mut bytes = vec![0u8; (end - start) as usize];
            src.read_exact_at(&mut bytes, start).map_err(disk)?;
            let mut r = self.request(start, end).await?;
            let mut at = 0;
            while let Some(chunk) = r.chunk().await.map_err(|_| "network")? {
                if at + chunk.len() > bytes.len() || bytes[at..at + chunk.len()] != chunk[..] {
                    return Err("changed".into());
                }
                at += chunk.len();
            }
            if at != bytes.len() {
                return Err("network".into());
            }
            if n <= 65536 {
                break;
            }
        }
        Ok(())
    }
    async fn seed(&self, path: &Path) -> Result<BTreeMap<u64, u64>> {
        // Import only a stopped CLI prefix with a matching identity. Compare
        // both edges with the remote object before committing the copied data.
        let mut src = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(disk)?;
        let meta = src.metadata().map_err(disk)?;
        let n = meta.len();
        if !meta.is_file() || n == 0 || n > self.job.item.size || meta.blocks() * 512 < n {
            return Err("invalid-part".into());
        }
        tokio::select! {
            biased;
            _ = self.live.stop.cancelled() => return Err("cancelled".into()),
            verified = self.verify_prefix(&src, n) => verified?,
        }
        let stop = self.live.stop.clone();
        let target = self.file.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut buf = vec![0u8; MIB as usize];
            let mut pos = 0;
            while pos < n {
                if stop.is_cancelled() {
                    return Err("cancelled".into());
                }
                let count = src.read(&mut buf).map_err(disk)?;
                if count == 0 || pos + count as u64 > n {
                    return Err("changed".into());
                }
                target.write_all_at(&buf[..count], pos).map_err(disk)?;
                pos += count as u64;
            }
            let after = src.metadata().map_err(disk)?;
            if n != after.len() || meta.modified().ok() != after.modified().ok() {
                return Err("external-busy".into());
            }
            Ok(())
        })
        .await
        .map_err(|_| "disk")??;
        let block = self.job.block;
        let pieces = (0..n.div_ceil(block))
            .map(|i| (i, (n - i * block).min(block)))
            .collect::<Vec<_>>();
        self.persist(pieces.clone()).await?;
        Ok(pieces.into_iter().collect())
    }
    async fn segment(&self, idx: u64, mut offset: u64) -> Result<()> {
        let base = idx * self.job.block;
        let end = (base + self.job.block).min(self.job.item.size);
        let mut saved = offset;
        let mut last_save = Instant::now();
        let mut tries: u32 = 0;
        let work = async {
            while base + offset < end {
                let attempt = async {
                    let _permits = self.res.permit(1).await?;
                    self.live.connections.fetch_add(1, Ordering::Relaxed);
                    let _guard = Connection(self.live);
                    let mut resp = self.request(base + offset, end).await?;
                    while let Some(data) = resp.chunk().await.map_err(|_| "network".to_string())? {
                        if data.len() as u64 > end - base - offset {
                            return Err("range".to_string());
                        }
                        for part in data.chunks(32 * 1024) {
                            self.res.pacer.pace(part.len(), &self.res.settings).await;
                            self.file.write_all_at(part, base + offset).map_err(disk)?;
                            offset += part.len() as u64;
                            self.live
                                .got
                                .fetch_add(part.len() as u64, Ordering::Relaxed);
                            self.live
                                .transferred
                                .fetch_add(part.len() as u64, Ordering::Relaxed);
                        }
                        if base + offset < end
                            && (offset - saved >= 4 * MIB
                                || last_save.elapsed() >= Duration::from_secs(3))
                        {
                            self.persist(vec![(idx, offset)]).await?;
                            saved = offset;
                            last_save = Instant::now();
                        }
                    }
                    if base + offset != end {
                        return Err("network".into());
                    }
                    Ok(())
                }
                .await;
                match attempt {
                    Ok(()) => return Ok(()),
                    Err(e)
                        if matches!(e.as_str(), "refresh-url" | "network" | "busy")
                            && tries < 6
                            && base + offset < end =>
                    {
                        if e == "busy" {
                            self.res.governor.lock().busy(Instant::now());
                        }
                        let delay = if e == "refresh-url" {
                            250
                        } else if e == "busy" {
                            2000
                        } else {
                            500
                        };
                        tokio::time::sleep(Duration::from_millis(
                            delay * (1 << tries.min(4)) + idx % 103,
                        ))
                        .await;
                        tries += 1;
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        };
        let result =
            tokio::select! {r=work=>r,_=self.live.stop.cancelled()=>Err("cancelled".into())};
        // An extra byte or a broken response after the expected end must never
        // turn the segment into a completed checkpoint.
        if result.is_err() && base + offset == end {
            self.live.got.fetch_sub(offset - saved, Ordering::Relaxed);
            offset = saved;
        }
        if offset > saved {
            self.persist(vec![(idx, offset)]).await?
        }
        result
    }
}
pub(super) async fn run_download(job: &Job, live: &Arc<Live>, res: &Arc<Resources>) -> Result<()> {
    let (file, mut done, published) = open(job, res)?;
    if published {
        return Ok(());
    }
    let transfer = Download {
        job,
        live,
        res,
        file,
        link: Mutex::new(None),
        etag: Default::default(),
    };
    if done.is_empty() {
        if let Some(seed) = job.seed.as_deref() {
            done = transfer.seed(seed).await?;
        }
    }
    live.got.store(done.values().sum(), Ordering::Relaxed);
    let mut tasks = FuturesUnordered::new();
    let mut cursor = 0;
    let mut failure = None;
    loop {
        let limit = live.wanted.load(Ordering::Relaxed).max(1);
        while failure.is_none()
            && !live.stop.is_cancelled()
            && tasks.len() < limit
            && cursor < job.segments()
        {
            let idx = cursor;
            cursor += 1;
            let offset = *done.get(&idx).unwrap_or(&0);
            if offset < (job.item.size - idx * job.block).min(job.block) {
                tasks.push(transfer.segment(idx, offset));
            }
        }
        if tasks.is_empty() {
            break;
        }
        tokio::select! {
          Some(result)=tasks.next()=>if let Err(e)=result{
            if failure.is_none(){failure=Some(e);live.stop.cancel();}
          },
          _=tokio::time::sleep(Duration::from_millis(200)),if cursor<job.segments()&&!live.stop.is_cancelled()=>{}
        }
    }
    drop(tasks);
    if let Some(e) = failure {
        return Err(e);
    }
    if live.stop.is_cancelled() {
        return Err("cancelled".into());
    }
    if live.got.load(Ordering::Relaxed) != job.item.size {
        return Err("invalid-part".into());
    }
    let job = job.clone();
    let live = live.clone();
    let f = transfer.file;
    tokio::task::spawn_blocking(move || publish(&job, &f, &live))
        .await
        .map_err(|_| "disk")?
}
