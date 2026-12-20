use super::{Job, Phase};
use crate::common::*;
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use std::{collections::BTreeMap, path::Path};

fn state(_: rusqlite::Error) -> String {
    "state".into()
}
pub(super) struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_symlink() {
            return Err("symlink".into());
        }
        let db = Connection::open(path).map_err(state)?;
        db.execute_batch("PRAGMA foreign_keys=ON;
    PRAGMA journal_mode=WAL;
    PRAGMA synchronous=FULL;
    PRAGMA busy_timeout=5000;
    CREATE TABLE IF NOT EXISTS queue(id TEXT PRIMARY KEY, spec TEXT NOT NULL, etag TEXT, inode TEXT);
    CREATE TABLE IF NOT EXISTS segments(job TEXT REFERENCES queue(id) ON DELETE CASCADE, num INTEGER, bytes INTEGER NOT NULL, PRIMARY KEY(job,num));
    CREATE TABLE IF NOT EXISTS favorites(fid TEXT PRIMARY KEY, item TEXT NOT NULL);
    ").map_err(state)?;
        Ok(Self(Mutex::new(db)))
    }
    pub fn load(&self) -> Result<Vec<Job>> {
        let db = self.0.lock();
        let mut st=db.prepare("SELECT spec,COALESCE((SELECT sum(bytes) FROM segments WHERE job=queue.id),0) FROM queue ORDER BY rowid").map_err(state)?;
        let mut rows = st.query([]).map_err(state)?;
        let mut jobs = Vec::new();
        while let Some(row) = rows.next().map_err(state)? {
            let mut j: Job = serde_json::from_str(&row.get::<_, String>(0).map_err(state)?)
                .map_err(|_| "state")?;
            j.check()?;
            if j.phase == Phase::Running {
                j.phase = Phase::Queued
            }
            j.got = if j.phase.finished() {
                j.item.size
            } else {
                row.get(1).map_err(state)?
            };
            if j.got > j.item.size {
                return Err("invalid-part".into());
            }
            jobs.push(j);
        }
        Ok(jobs)
    }
    pub fn save(&self, jobs: &[&Job]) -> Result<()> {
        if jobs.is_empty() {
            return Ok(());
        }
        let mut db = self.0.lock();
        let tx = db.transaction().map_err(state)?;
        {
            let mut write=tx.prepare_cached("INSERT INTO queue(id,spec) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET spec=excluded.spec").map_err(state)?;
            for j in jobs {
                write
                    .execute(params![
                        j.id,
                        serde_json::to_string(j).map_err(|_| "state")?
                    ])
                    .map_err(state)?;
            }
        }
        tx.commit().map_err(state)
    }
    pub fn remove(&self, ids: &[String]) -> Result<()> {
        let mut db = self.0.lock();
        let tx = db.transaction().map_err(state)?;
        for key in ids {
            tx.execute("DELETE FROM queue WHERE id=?1", [key])
                .map_err(state)?;
        }
        tx.commit().map_err(state)
    }
    pub fn owned(&self, id: &str, identity: &str) -> Result<bool> {
        self.0
            .lock()
            .query_row(
                "SELECT coalesce(inode=?2,0) FROM queue WHERE id=?1",
                params![id, identity],
                |r| r.get(0),
            )
            .map_err(state)
    }
    pub fn bind(&self, id: &str, identity: &str) -> Result<()> {
        let db = self.0.lock();
        let old: Option<String> = db
            .query_row("SELECT inode FROM queue WHERE id=?1", [id], |row| {
                row.get(0)
            })
            .map_err(state)?;
        if let Some(old) = old {
            if old != identity {
                return Err("invalid-part".into());
            }
        } else {
            db.execute(
                "UPDATE queue SET inode=?2 WHERE id=?1",
                params![id, identity],
            )
            .map_err(state)?;
        }
        Ok(())
    }
    pub fn etag(&self, id: &str, tag: &str) -> Result<()> {
        let db = self.0.lock();
        if db
            .execute(
                "UPDATE queue SET etag=?2 WHERE id=?1 AND (etag IS NULL OR etag=?2)",
                params![id, tag],
            )
            .map_err(state)?
            == 1
        {
            Ok(())
        } else {
            Err("changed".into())
        }
    }
    pub fn pieces(&self, id: &str) -> Result<BTreeMap<u64, u64>> {
        let db = self.0.lock();
        let mut st = db
            .prepare("SELECT num,bytes FROM segments WHERE job=?1")
            .map_err(state)?;
        let rows = st
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(state)?;
        rows.collect::<rusqlite::Result<BTreeMap<u64, u64>>>()
            .map_err(state)
    }
    pub fn checkpoint(&self, id: &str, pieces: &[(u64, u64)]) -> Result<()> {
        if pieces.is_empty() {
            return Ok(());
        }
        let mut db = self.0.lock();
        let tx = db.transaction().map_err(state)?;
        {
            let mut st = tx
                .prepare_cached(
                    "INSERT INTO segments(job,num,bytes) VALUES(?1,?2,?3)
    ON CONFLICT(job,num) DO UPDATE SET bytes=max(bytes,excluded.bytes)",
                )
                .map_err(state)?;
            for (i, n) in pieces {
                st.execute(params![id, i, n]).map_err(state)?;
            }
        }
        tx.commit().map_err(state)
    }
    pub fn favorites(&self) -> Result<BTreeMap<String, Item>> {
        let db = self.0.lock();
        let mut st = db
            .prepare("SELECT fid,item FROM favorites")
            .map_err(state)?;
        let mut rows = st.query([]).map_err(state)?;
        let mut out = BTreeMap::new();
        while let Some(row) = rows.next().map_err(state)? {
            out.insert(
                row.get(0).map_err(state)?,
                serde_json::from_str(&row.get::<_, String>(1).map_err(state)?)
                    .map_err(|_| "state")?,
            );
        }
        Ok(out)
    }
    pub fn mark(&self, items: &[Item], enabled: bool) -> Result<()> {
        let mut db = self.0.lock();
        let tx = db.transaction().map_err(state)?;
        for item in items {
            if enabled {
                tx.execute(
                    "INSERT OR REPLACE INTO favorites(fid,item) VALUES(?1,?2)",
                    params![item.fid, serde_json::to_string(item).map_err(|_| "state")?],
                )
                .map_err(state)?;
            } else {
                tx.execute("DELETE FROM favorites WHERE fid=?1", [&item.fid])
                    .map_err(state)?;
            }
        }
        tx.commit().map_err(state)
    }
}
