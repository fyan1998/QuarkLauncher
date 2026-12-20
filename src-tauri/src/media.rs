//! Image and text bytes are bounded before decoding. The media player sees only
//! a short-lived, random loopback route, never a CDN URL or account cookies.
use crate::{cloud::Quark, common::*, transfer::validate};
use base64::Engine;
use image::{ImageReader, Limits};
use serde_json::{json, Value};
use std::{fs, io::Cursor, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, Semaphore},
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use url::Url;

pub struct Player {
    pub q: Arc<Quark>,
    root: std::path::PathBuf,
    decoders: Semaphore,
    current: parking_lot::Mutex<Option<CancellationToken>>,
}
fn extension(name: &str) -> String {
    name.rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn mime(name: &str) -> Result<&'static str> {
    Ok(match extension(name).as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogg" | "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "opus" => "audio/ogg",
        _ => return Err("preview-type".into()),
    })
}
fn parse_range(value: Option<&str>, size: u64) -> Result<(u64, u64)> {
    if size == 0 {
        return Err("range".into());
    }
    let Some(value) = value else {
        return Ok((0, size));
    };
    let (a, b) = value
        .strip_prefix("bytes=")
        .and_then(|s| s.split_once('-'))
        .ok_or("range")?;
    let (start, end) = if a.is_empty() {
        let tail = b.parse::<u64>().map_err(|_| "range")?;
        (size.saturating_sub(tail), size)
    } else {
        let start = a.parse::<u64>().map_err(|_| "range")?;
        let end = if b.is_empty() {
            size
        } else {
            b.parse::<u64>()
                .map_err(|_| "range")?
                .saturating_add(1)
                .min(size)
        };
        (start, end)
    };
    if start >= end {
        return Err("range".into());
    }
    Ok((start, end))
}
fn decode_image(bytes: Vec<u8>, edge: u32) -> Result<Vec<u8>> {
    let mut image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "preview-type")?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12500);
    limits.max_image_height = Some(12500);
    limits.max_alloc = Some(160 * MIB);
    image.limits(limits);
    let image = image.decode().map_err(|_| "preview-type")?;
    let scaled = if image.width() > edge || image.height() > edge {
        image.thumbnail(edge, edge)
    } else {
        image
    };
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut bytes,
        if edge <= 256 { 78 } else { 92 },
    )
    .encode_image(&scaled.to_rgb8())
    .map_err(|_| "preview-type")?;
    Ok(bytes)
}
impl Player {
    pub fn new(q: Arc<Quark>, paths: &Paths) -> Result<Self> {
        let root = paths.cache.join(&q.account);
        private_dir(&root)?;
        Ok(Self {
            q,
            root,
            decoders: Semaphore::new(3),
            current: Default::default(),
        })
    }
    pub fn close(&self) {
        if let Some(t) = self.current.lock().take() {
            t.cancel()
        }
    }
    pub async fn preview(&self, fid: &str, small: bool) -> Result<Value> {
        let item = self.q.item(fid)?;
        if item.folder || item.size == 0 {
            return Err("preview-type".into());
        }
        if !small && mime(&item.name).is_ok() {
            return self.play(item).await;
        }
        let ext = extension(&item.name);
        let text = matches!(
            ext.as_str(),
            "txt"
                | "md"
                | "json"
                | "csv"
                | "srt"
                | "log"
                | "toml"
                | "vtt"
                | "ini"
                | "yaml"
                | "yml"
                | "rs"
                | "js"
                | "py"
                | "css"
                | "html"
        );
        if !text
            && !matches!(
                ext.as_str(),
                "jpg" | "png" | "gif" | "jpeg" | "webp" | "jfif"
            )
        {
            return Err("preview-type".into());
        }
        let cache = self
            .root
            .join(hash(format!("{}-{}-{}", item.fid, item.size, item.updated)));
        let encode = |bytes: &[u8]| json!({"kind":"image","src":format!("data:image/jpeg;base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes))});
        if small
            && !text
            && cache
                .symlink_metadata()
                .is_ok_and(|s| s.is_file() && s.len() < MIB)
        {
            if let Ok(data) = fs::read(&cache) {
                return Ok(encode(&data));
            }
        }
        let _slot = self.decoders.acquire().await.map_err(|_| "cancelled")?;
        let max = if small { 6 * MIB } else { 32 * MIB };
        let end = if text {
            item.size.min(256 * 1024)
        } else if !small && item.size > max {
            return Err("preview-size".into());
        } else {
            item.size
        };
        let mut data = Vec::with_capacity(end as usize);
        if small && !text {
            if let Ok(bytes) = self.q.thumbnail(fid).await {
                data = bytes
            }
        }
        if data.is_empty() {
            if !text && item.size > max {
                return Err("preview-size".into());
            }
            let u = self.q.signed(&item).await?;
            let mut r = self.q.range(&u, 0, end).await?;
            validate(&r, 0, end, item.size)?;
            while let Some(chunk) = r.chunk().await.map_err(|_| "network")? {
                if data.len() + chunk.len() > end as usize {
                    return Err("range".into());
                }
                data.extend_from_slice(&chunk)
            }
            if data.len() != end as usize {
                return Err("network".into());
            }
        }
        if text {
            return Ok(
                json!({"kind":"text","body":String::from_utf8_lossy(&data),"trimmed":end<item.size}),
            );
        }
        let out =
            tokio::task::spawn_blocking(move || decode_image(data, if small { 160 } else { 2800 }))
                .await
                .map_err(|_| "preview-type")??;
        if small {
            let _ = atomic_write(&cache, &out);
        }
        Ok(encode(&out))
    }
    async fn play(&self, item: Item) -> Result<Value> {
        let ty = mime(&item.name)?;
        let link = self.q.signed(&item).await?;
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|_| "player")?;
        let address = listener.local_addr().map_err(|_| "player")?;
        let path = format!("/{}", id());
        let url = format!("http://{address}{path}");
        let service = Arc::new(Stream {
            q: self.q.clone(),
            item,
            link: Mutex::new(link),
            path,
            address,
            ty,
        });
        let cancel = CancellationToken::new();
        self.close();
        *self.current.lock() = Some(cancel.clone());
        tokio::spawn(async move {
            let semaphore = Arc::new(Semaphore::new(4));
            loop {
                let result =
                    tokio::select! {_=cancel.cancelled()=>break,result=listener.accept()=>result};
                let Ok((socket, client)) = result else { break };
                if !client.ip().is_loopback() {
                    continue;
                }
                let Ok(slot) = semaphore.clone().try_acquire_owned() else {
                    continue;
                };
                let stream = service.clone();
                let close = cancel.clone();
                tokio::spawn(async move {
                    let _slot = slot;
                    tokio::select! {_=close.cancelled()=>{},_=stream.send(socket)=>{}}
                });
            }
        });
        Ok(json!({"kind":if ty.starts_with("audio"){"audio"}else{"video"},"src":url}))
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.close()
    }
}
struct Stream {
    q: Arc<Quark>,
    item: Item,
    link: Mutex<Url>,
    path: String,
    address: SocketAddr,
    ty: &'static str,
}
impl Stream {
    async fn send(&self, mut socket: TcpStream) -> Result<()> {
        let mut buf = [0; 8192];
        let mut n = 0;
        timeout(Duration::from_secs(4), async {
            while n < buf.len() {
                let len = socket.read(&mut buf[n..]).await.map_err(|_| "network")?;
                if len == 0 {
                    break;
                }
                n += len;
                if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    return Ok(());
                }
            }
            Err("request")
        })
        .await
        .map_err(|_| "timeout")??;
        let request = std::str::from_utf8(&buf[..n]).map_err(|_| "request")?;
        let mut lines = request.lines();
        let mut first = lines.next().ok_or("request")?.split_whitespace();
        let method = first.next().ok_or("request")?;
        if !matches!(method, "GET" | "HEAD") || first.next() != Some(&self.path) {
            return Err("request".into());
        }
        let mut range = None;
        let mut host = None;
        for l in lines.take_while(|l| !l.is_empty()) {
            let Some((k, v)) = l.split_once(':') else {
                return Err("request".into());
            };
            let val = v.trim();
            if k.eq_ignore_ascii_case("host") {
                host = Some(val)
            }
            if k.eq_ignore_ascii_case("range") {
                if range.is_some() {
                    return Err("request".into());
                }
                range = Some(val)
            }
            if k.eq_ignore_ascii_case("origin")
                && !matches!(val, "tauri://localhost" | "http://tauri.localhost" | "null")
            {
                return Err("request".into());
            }
        }
        if host != Some(self.address.to_string().as_str()) {
            return Err("request".into());
        }
        let size = self.item.size;
        let Ok((mut start, end)) = parse_range(range, size) else {
            let _=socket.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
            return Ok(());
        };
        let status = if range.is_some() {
            format!(
                "206 Partial Content\r\nContent-Range: bytes {start}-{}/{size}",
                end - 1
            )
        } else {
            "200 OK".to_owned()
        };
        let headers=format!("HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",self.ty,end-start);
        socket
            .write_all(headers.as_bytes())
            .await
            .map_err(|_| "player")?;
        if method == "HEAD" {
            return Ok(());
        }
        while start < end {
            let hi = (start + 4 * MIB).min(end);
            let url = self.link.lock().await.clone();
            let mut res = self.q.range(&url, start, hi).await?;
            if matches!(res.status().as_u16(), 401 | 403 | 410 | 412) {
                let signed = self.q.signed(&self.item).await?;
                *self.link.lock().await = signed.clone();
                res = self.q.range(&signed, start, hi).await?;
            }
            validate(&res, start, hi, size)?;
            while let Some(chunk) = res.chunk().await.map_err(|_| "network")? {
                if start + chunk.len() as u64 > hi {
                    return Err("range".into());
                }
                timeout(Duration::from_secs(45), socket.write_all(&chunk))
                    .await
                    .map_err(|_| "timeout")?
                    .map_err(|_| "player")?;
                start += chunk.len() as u64;
            }
            if start != hi {
                return Err("network".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_media_seeks_and_rejects_invalid_ranges() {
        for (s, expected) in [
            ("bytes=0-0", (0, 1)),
            ("bytes=-5", (5, 10)),
            ("bytes=0-100", (0, 10)),
            ("bytes=5-", (5, 10)),
        ] {
            assert_eq!(parse_range(Some(s), 10).unwrap(), expected)
        }
        for s in [
            "bytes=3-2",
            "bytes=10-",
            "bytes=0-2,3-4",
            "items=1-2",
            "bytes=-0",
        ] {
            assert!(parse_range(Some(s), 10).is_err())
        }
    }
    #[test]
    fn thumbnails_are_reencoded_and_never_render_active_content() {
        assert!(decode_image(b"<svg><script></script></svg>".to_vec(), 100).is_err());
        let image = decode_image(include_bytes!("../icons/icon.png").to_vec(), 80).unwrap();
        assert_eq!(image::load_from_memory(&image).unwrap().width(), 80);
    }
}
