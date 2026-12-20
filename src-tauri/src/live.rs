//! Optional live checks. Neither test is run by the standard test suite or CI.
use crate::{cloud::Quark, common::*};
use serde_json::Value;
use std::fs;

pub(crate) fn session() -> Result<Quark> {
    let raw = fs::read(
        dirs::config_dir()
            .ok_or("config")?
            .join("kuake/credentials.json"),
    )
    .map_err(|_| "login")?;
    let v: Value = serde_json::from_slice(&raw).map_err(|_| "login")?;
    Quark::new(v["cookie"].as_str().ok_or("login")?.to_owned())
}
#[tokio::test]
#[ignore = "requires a local Quark session"]
async fn live_read_only() -> Result<()> {
    let q = session()?;
    let profile = q.profile().await.map_err(|e| format!("profile {e}"))?;
    if profile.total == 0 {
        return Err("capacity missing".into());
    }
    let roots = q.list("0").await.map_err(|e| format!("root {e}"))?;
    eprintln!("profile and listing ok");
    let _ = q.recent(1).await.map_err(|e| format!("recent {e}"))?;
    let _ = q.shares().await.map_err(|e| format!("shares {e}"))?;
    let _ = q.trash().await.map_err(|e| format!("trash {e}"))?;
    let _ = q
        .search("QuarkLauncher-qa")
        .await
        .map_err(|e| format!("search {e}"))?;
    if let Some(root) = roots.first() {
        let _ = q
            .item_info(&root.fid)
            .await
            .map_err(|e| format!("info {e}"))?;
    }
    Ok(())
}

async fn find(q: &Quark, parent: &str, title: &str) -> Result<Item> {
    for _ in 0..8 {
        if let Some(i) = q.list(parent).await?.into_iter().find(|i| i.name == title) {
            return Ok(i);
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    Err("missing-test-file".into())
}

async fn scratch(q: &Quark, root: &Item) -> Result<()> {
    let dir = tempfile::tempdir().map_err(|_| "temp")?;
    let local = dir.path().join("sample.txt");
    let sample = b"QuarkLauncher upload and download test.\n";
    fs::write(&local, sample).map_err(|_| "temp")?;
    let dest = format!("/{}/sample.txt", root.name);
    if q.upload(&local, &dest, 2, |_| {}).await? {
        return Err("unexpected conflict".into());
    }
    let file = find(q, &root.fid, "sample.txt").await?;
    eprintln!("upload ok");
    if file.size != sample.len() as u64 {
        return Err("size".into());
    }
    let read_result: Result<()> = async {
        let link = q.signed(&file).await.map_err(|e| format!("sign {e}"))?;
        let chunk = q.range(&link, 1, 12).await?;
        if chunk.status() != 206 || chunk.bytes().await.map_err(|_| "body")?[..] != sample[1..12] {
            return Err("range mismatch".into());
        }
        eprintln!("range ok");
        Ok(())
    }
    .await;
    q.mutate("rename", std::slice::from_ref(&file.fid), "", "renamed.txt")
        .await?;
    let renamed = find(q, &root.fid, "renamed.txt").await?;
    q.mkdir(&root.fid, "destination").await?;
    let dst = find(q, &root.fid, "destination").await?;
    q.mutate("copy", std::slice::from_ref(&renamed.fid), &dst.fid, "")
        .await?;
    let copy = find(q, &dst.fid, "renamed.txt").await?;
    if copy.fid == renamed.fid {
        return Err("same fid".into());
    }
    eprintln!("rename and copy ok");
    q.mutate("rename", std::slice::from_ref(&copy.fid), "", "copy.txt")
        .await?;
    let copy = find(q, &dst.fid, "copy.txt").await?;
    q.mutate("move", std::slice::from_ref(&copy.fid), &root.fid, "")
        .await?;
    let moved = find(q, &root.fid, "copy.txt").await?;
    eprintln!("move ok");
    q.mutate("delete", std::slice::from_ref(&moved.fid), "", "")
        .await?;
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let deleted = q
        .trash()
        .await?
        .into_iter()
        .find(|i| i.fid == moved.fid && i.name == moved.name)
        .ok_or("missing trash entry")?;
    eprintln!("delete ok");
    if !deleted.record.is_empty() {
        q.mutate("restore", &[deleted.record], "", "").await?;
        find(q, &root.fid, "copy.txt").await?;
        eprintln!("restore ok");
    } else {
        return Err("missing record".into());
    }
    read_result
}

#[tokio::test]
#[ignore = "creates a temporary folder and moves only those test files to trash"]
async fn live_scratch_directory() -> Result<()> {
    if std::env::var("QUARKLAUNCHER_WRITE_TEST").as_deref() != Ok("temporary-folder") {
        return Err("explicit consent required".into());
    }
    let q = session()?;
    let title = format!("QuarkLauncher-qa-{}", id());
    if q.list("0").await?.iter().any(|i| i.name == title) {
        return Err("conflict".into());
    }
    q.mkdir("0", &title).await?;
    let root = find(&q, "0", &title).await?;
    if !root.folder || root.parent != "0" || root.fid == "0" {
        return Err("unexpected parent".into());
    }
    eprintln!("new test folder ok");
    let result = scratch(&q, &root).await;
    let current = find(&q, "0", &title).await?;
    if current.fid != root.fid {
        return Err("test folder changed".into());
    }
    q.mutate("delete", std::slice::from_ref(&root.fid), "", "")
        .await
        .map_err(|e| format!("test folder cleanup {e}"))?;
    if q.list("0").await?.iter().any(|i| i.fid == root.fid) {
        return Err("cleanup not confirmed".into());
    }
    eprintln!("test folder removed from drive");
    result
}
