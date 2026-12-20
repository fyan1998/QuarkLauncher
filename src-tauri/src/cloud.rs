//! Typed subset of the Quark Drive API. Only public display fields cross IPC.
use crate::common::*;
use parking_lot::RwLock;
use reqwest::{
    header::{HeaderValue, COOKIE, RANGE},
    Client, Response,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use url::Url;

const API: &str = "https://drive-pc.quark.cn/1/clouddrive";
const SHARE: &str = "https://drive-h.quark.cn/1/clouddrive";
const PAN: &str = "https://pan.quark.cn";
pub fn txt(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(x) => x.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn int(v: &Value, k: &str) -> u64 {
    v[k].as_u64()
        .or_else(|| v[k].as_str()?.parse().ok())
        .unwrap_or(0)
}
fn ts(v: &Value, k: &str) -> u64 {
    let n = int(v, k);
    if n < 100000000000 {
        n * 1000
    } else {
        n
    }
}
fn parse_item(v: &Value) -> Result<Item> {
    let fid = txt(v, "fid");
    valid_id(&fid)?;
    let s = txt(v, "file_name");
    if s.is_empty() {
        return Err("no-name".into());
    }
    let path = txt(v, "file_path");
    Ok(Item {
        fid,
        name: s,
        parent: txt(v, "pdir_fid"),
        size: int(v, "size"),
        folder: v["dir"]
            .as_bool()
            .unwrap_or(v["file_type"].as_i64() == Some(0)),
        updated: ts(v, "move_recycle_at")
            .max(ts(v, "updated_at"))
            .max(ts(v, "mtime"))
            .max(ts(v, "l_updated_at")),
        created: ts(v, "created_at")
            .max(ts(v, "ctime"))
            .max(ts(v, "l_created_at")),
        mime: txt(v, "format_type"),
        category: txt(v, "category"),
        children: int(v, "include_items"),
        duration: int(v, "duration"),
        record: txt(v, "record_id"),
        path,
        checksum: txt(v, "md5"),
        starred: false,
    })
}
pub fn valid_signed(s: &str) -> Result<Url> {
    let u = Url::parse(s).map_err(|_| "unsafe-url")?;
    if s.contains('\\')
        || u.scheme() != "https"
        || u.port_or_known_default() != Some(443)
        || !u.username().is_empty()
        || u.password().is_some()
        || !u.host_str().is_some_and(|h| {
            h.ends_with(".drive.quark.cn") || (h.starts_with("dl-") && h.ends_with(".pds.quark.cn"))
        })
    {
        return Err("unsafe-url".into());
    }
    Ok(u)
}
fn delivery_url(raw: &str) -> Result<Url> {
    // Some legacy responses use an http scheme. Never issue an HTTP request.
    let secure = if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        raw.to_owned()
    };
    valid_signed(&secure)
}
pub fn account_key(raw: &str) -> String {
    for k in ["__uid", "__kp"] {
        if let Some(s) = raw
            .split(';')
            .filter_map(|s| s.trim().split_once('='))
            .find(|(key, v)| *key == k && !v.is_empty())
        {
            return hash(s.1);
        }
    }
    hash(raw)
}
fn get_cli() -> Result<PathBuf> {
    let mut paths = Vec::new();
    if let Some(h) = dirs::home_dir() {
        paths.push(h.join(".local/bin/kuake"))
    }
    paths.extend([
        PathBuf::from("/usr/local/bin/kuake"),
        PathBuf::from("/usr/bin/kuake"),
    ]);
    paths
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "need-cli".into())
}
pub fn cli_available() -> bool {
    get_cli().is_ok()
}

#[derive(Clone)]
pub struct Quark {
    pub account: String,
    secret: Arc<String>,
    http: Client,
    pub known: Arc<RwLock<HashMap<String, Item>>>,
    thumbnails: Arc<RwLock<HashMap<String, Url>>>,
    #[cfg(test)]
    mock: Option<Arc<parking_lot::Mutex<std::collections::VecDeque<Value>>>>,
}
fn validate_response(v: &Value) -> Result<()> {
    let code = txt(v, "code");
    if v["success"] == false
        || !matches!(code.as_str(), "0" | "OK" | "200" | "")
        || int(v, "status") >= 400
    {
        let msg = txt(v, "message") + &txt(v, "msg");
        if matches!(code.as_str(), "401" | "31001" | "32003" | "TOKEN_EXPIRED")
            || int(v, "status") == 401
            || msg.contains("登录")
            || msg.to_ascii_lowercase().contains("login")
        {
            return Err("expired".into());
        }
        if code.bytes().all(|b| b.is_ascii_digit()) && !code.is_empty() {
            return Err(format!("cloud:{code}"));
        }
        return Err("cloud".into());
    }
    if !v.is_object() || (code.is_empty() && v["success"] != true && int(v, "status") != 200) {
        return Err("invalid-response".into());
    }
    Ok(())
}
impl Quark {
    pub fn new(raw: String) -> Result<Self> {
        if raw.is_empty()
            || raw.len() > 65536
            || raw.contains(['\r', '\n'])
            || HeaderValue::from_str(&raw).is_err()
        {
            return Err("expired".into());
        }
        Ok(Self {
            account: account_key(&raw),
            secret: Arc::new(raw),
            http: Client::builder()
                .user_agent(concat!(
                    "QuarkLauncher/",
                    env!("CARGO_PKG_VERSION"),
                    " (Unofficial Ubuntu client)"
                ))
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .https_only(true)
                .connect_timeout(Duration::from_secs(12))
                .read_timeout(Duration::from_secs(35))
                .pool_max_idle_per_host(32)
                .build()
                .map_err(|_| "network")?,
            known: Default::default(),
            thumbnails: Default::default(),
            #[cfg(test)]
            mock: None,
        })
    }
    fn header(&self) -> HeaderValue {
        let mut v = HeaderValue::from_str(&self.secret).expect("validated cookie");
        v.set_sensitive(true);
        v
    }
    async fn request(
        &self,
        base: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value> {
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            let entry = mock.lock().pop_front().expect("unexpected mock request");
            let service = match base {
                API => "drive",
                SHARE => "share",
                PAN => "account",
                _ => panic!("unexpected service"),
            };
            assert_eq!(entry["service"], service);
            assert_eq!(entry["path"], path);
            assert_eq!(entry["body"], json!(body));
            if !entry["query"].is_null() {
                assert_eq!(entry["query"], json!(query));
            }
            validate_response(&entry["response"])?;
            return Ok(entry["response"].clone());
        }
        let url = format!("{base}/{path}");
        let write = body.is_some();
        let mut req = match body {
            Some(data) => self.http.post(url).json(&data),
            None => self.http.get(url),
        };
        if base != PAN {
            req = req.query(&[("pr", "ucpro"), ("fr", "pc"), ("uc_param_str", "")])
        }
        let resp = req
            .header(COOKIE, self.header())
            .header("Referer", "https://pan.quark.cn/")
            .header("Origin", PAN)
            .header("Accept", "application/json")
            .query(query)
            .timeout(Duration::from_secs(45))
            .send()
            .await
            .map_err(|_| if write { "uncertain" } else { "network" })?;
        let status = resp.status().as_u16();
        if status == 401 || status == 403 {
            return Err("expired".into());
        }
        if status == 429 || status == 503 {
            return Err("busy".into());
        }
        let v = resp
            .json::<Value>()
            .await
            .map_err(|_| if write { "uncertain" } else { "network" })?;
        validate_response(&v)?;
        if !(200..300).contains(&status) {
            return Err("cloud".into());
        }
        Ok(v)
    }
    async fn get(&self, route: &str, params: &[(&str, &str)]) -> Result<Value> {
        self.request(API, route, params, None).await
    }
    async fn post(&self, route: &str, data: Value) -> Result<Value> {
        let v = self.request(API, route, &[], Some(data)).await?;
        let mut result = v["data"].clone();
        let task = txt(&result, "task_id");
        if !task.is_empty() && result["task_sync"] != true {
            for i in 0..35 {
                tokio::time::sleep(Duration::from_millis(450)).await;
                let r = self
                    .get(
                        "task",
                        &[("task_id", &task), ("retry_index", &i.to_string())],
                    )
                    .await
                    .map_err(|_| "uncertain")?;
                match int(&r["data"], "status") {
                    2 => {
                        result = r["data"].clone();
                        return Ok(result);
                    }
                    3 | 4 => return Err("cloud".into()),
                    _ => (),
                }
            }
            return Err("uncertain".into());
        }
        Ok(result)
    }
    pub async fn profile(&self) -> Result<Profile> {
        let v = self
            .request(
                PAN,
                "account/info",
                &[("fr", "pc"), ("platform", "pc")],
                None,
            )
            .await?;
        if v["success"] != true || v["data"].is_null() {
            return Err("expired".into());
        }
        let m = self
            .get(
                "member",
                &[("fetch_subscribe", "true"), ("fetch_identity", "true")],
            )
            .await
            .unwrap_or(Value::Null);
        let cap = &m["data"];
        let nickname = txt(&v["data"], "nickname");
        Ok(Profile {
            id: self.account.clone(),
            name: if nickname.is_empty() {
                "Quark".into()
            } else {
                nickname
            },
            used: int(cap, "use_capacity"),
            total: int(cap, "total_capacity"),
            member: txt(cap, "member_type"),
            ..Default::default()
        })
    }
    fn keep_thumbnails(&self, files: &[Value]) {
        let mut known = self.thumbnails.write();
        for file in files {
            let fid = txt(file, "fid");
            if fid.is_empty() {
                continue;
            }
            for field in [
                "thumbnail",
                "thumbnail_url",
                "thumbnail_middle",
                "thumbnail_big",
            ] {
                if let Some(raw) = file[field].as_str() {
                    if let Ok(link) = Url::parse(raw) {
                        if link.scheme() == "https"
                            && link.port_or_known_default() == Some(443)
                            && link.username().is_empty()
                            && link.password().is_none()
                            && link.host_str().is_some_and(|v| {
                                v.ends_with(".quark.cn") || v.ends_with(".alicdn.com")
                            })
                        {
                            known.insert(fid, link);
                            break;
                        }
                    }
                }
            }
        }
    }
    pub async fn thumbnail(&self, fid: &str) -> Result<Vec<u8>> {
        let link = self
            .thumbnails
            .read()
            .get(fid)
            .cloned()
            .ok_or("preview-type")?;
        let mut r = self
            .http
            .get(link)
            .header("Referer", "https://pan.quark.cn/")
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|_| "network")?;
        if !r.status().is_success()
            || !r
                .headers()
                .get("content-type")
                .and_then(|s| s.to_str().ok())
                .is_some_and(|v| v.starts_with("image/"))
        {
            return Err("preview-type".into());
        }
        let mut out = Vec::new();
        while let Some(bytes) = r.chunk().await.map_err(|_| "network")? {
            if out.len() + bytes.len() > MIB as usize {
                return Err("preview-size".into());
            }
            out.extend_from_slice(&bytes);
        }
        Ok(out)
    }
    pub fn item(&self, fid: &str) -> Result<Item> {
        self.known
            .read()
            .get(fid)
            .cloned()
            .ok_or_else(|| "refresh".into())
    }
    pub fn remember(&self, entries: &[Item]) {
        let mut k = self.known.write();
        for e in entries {
            if e.record.is_empty() {
                let mut item = e.clone();
                if item.path.is_empty() {
                    if let Some(prev) = k
                        .get(&e.fid)
                        .filter(|p| p.parent == e.parent && p.name == e.name)
                    {
                        item.path = prev.path.clone()
                    }
                }
                k.insert(e.fid.clone(), item);
            }
        }
    }
    async fn pages(&self, path: &str, params: &[(&str, &str)]) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut visited = HashSet::new();
        for page in 1..=10000 {
            let s = page.to_string();
            let mut query = vec![
                ("_page", s.as_str()),
                ("_size", "100"),
                ("_fetch_total", "1"),
            ];
            query.extend_from_slice(params);
            let result = self.get(path, &query).await?;
            let list = result["data"]["list"]
                .as_array()
                .ok_or("invalid-response")?;
            let total =
                int(&result["metadata"], "_total").max(int(&result["data"], "total")) as usize;
            if list.is_empty() {
                return Ok(out);
            }
            let key =
                txt(&list[0], "record_id") + &txt(&list[0], "fid") + &txt(&list[0], "share_id");
            if !visited.insert(key) {
                return Err("pagination".into());
            }
            out.extend(list.iter().cloned());
            if (total > 0 && out.len() >= total) || (total == 0 && list.len() < 100) {
                return Ok(out);
            }
        }
        Err("pagination".into())
    }
    pub async fn list(&self, parent: &str) -> Result<Vec<Item>> {
        valid_id(parent)?;
        let parent_path = if parent == "0" {
            String::from("/")
        } else {
            self.known
                .read()
                .get(parent)
                .map(|i| i.path.clone())
                .unwrap_or_default()
        };
        let data = self
            .pages(
                "file/sort",
                &[
                    ("pdir_fid", parent),
                    ("_sort", "file_type:asc,updated_at:desc"),
                    ("_fetch_sub_dirs", "1"),
                    ("fetch_all_file", "1"),
                ],
            )
            .await?;
        self.keep_thumbnails(&data);
        let mut entries = Vec::new();
        for v in data {
            let mut i = parse_item(&v)?;
            if !parent_path.is_empty() {
                i.path = format!("{}/{}", parent_path.trim_end_matches('/'), i.name)
            }
            if i.parent.is_empty() {
                i.parent = parent.into()
            }
            entries.push(i)
        }
        self.remember(&entries);
        Ok(entries)
    }
    pub async fn search(&self, word: &str) -> Result<Vec<Item>> {
        if word.trim().is_empty() || word.len() > 400 {
            return Err("invalid-name".into());
        }
        let data = self
            .pages(
                "file/search",
                &[
                    ("q", word),
                    ("_sort", "file_type:asc,updated_at:desc"),
                    ("_is_hl", "0"),
                ],
            )
            .await?;
        self.keep_thumbnails(&data);
        let entries = data.iter().map(parse_item).collect::<Result<Vec<_>>>()?;
        self.remember(&entries);
        Ok(entries)
    }
    /// One ordered page of recently added files, across the entire account.
    pub async fn recent(&self, page: u64) -> Result<Vec<Item>> {
        if !(1..=10000).contains(&page) {
            return Err("pagination".into());
        }
        let v = self
            .get(
                "file/category",
                &[
                    ("_page", &page.to_string()),
                    ("_size", "100"),
                    ("_fetch_total", "1"),
                    ("_sort", "created_at:desc"),
                ],
            )
            .await?;
        let items = v["data"]["list"]
            .as_array()
            .ok_or("invalid-response")?
            .iter()
            .map(parse_item)
            .collect::<Result<Vec<_>>>()?;
        self.remember(&items);
        Ok(items)
    }
    pub async fn trash(&self) -> Result<Vec<Item>> {
        self.pages("file/recycle/list", &[])
            .await?
            .iter()
            .map(parse_item)
            .collect()
    }
    pub async fn item_info(&self, fid: &str) -> Result<Item> {
        let data = self
            .get(
                "file/info",
                &[
                    ("fid", valid_id(fid)?),
                    ("_fetch_full_path", "1"),
                    ("need_profile_tags", "1"),
                ],
            )
            .await?;
        self.parse_info(fid, &data["data"])
    }
    fn parse_info(&self, fid: &str, data: &Value) -> Result<Item> {
        let mut i = parse_item(data)?;
        if i.fid != fid {
            return Err("refresh".into());
        }
        if let Some(rows) = data["full_path"].as_array() {
            let mut parent = String::from("0");
            let mut path = String::new();
            let mut dirs = vec![];
            for r in rows {
                let key = txt(r, "fid");
                if key == "0" || key == i.fid {
                    continue;
                }
                valid_id(&key)?;
                let label = txt(r, "file_name");
                path.push('/');
                path.push_str(name(&label)?);
                let mut dir = self.item(&key).unwrap_or_default();
                dir.fid = key.clone();
                dir.name = label;
                dir.path = path.clone();
                dir.folder = true;
                dir.parent = parent;
                dirs.push(dir);
                parent = key
            }
            if parent == i.parent || i.parent.is_empty() {
                i.parent = parent;
                i.path = format!("{path}/{}", name(&i.name)?);
                self.remember(&dirs);
            }
        }
        if i.path.is_empty() {
            i.path = self
                .item(fid)
                .ok()
                .filter(|v| v.name == i.name && v.parent == i.parent)
                .map(|r| r.path)
                .unwrap_or_default()
        }
        self.remember(std::slice::from_ref(&i));
        Ok(i)
    }
    pub async fn ancestors(&self, parent: &str) -> Result<Vec<Item>> {
        let mut chain = Vec::new();
        let mut p = parent.to_string();
        while p != "0" && !p.is_empty() {
            if chain.len() >= 100 {
                return Err("invalid-name".into());
            }
            let i = match self.item(&p) {
                Ok(i) => i,
                Err(_) => self.item_info(&p).await?,
            };
            p = i.parent.clone();
            chain.push(i);
        }
        chain.reverse();
        let mut path = String::new();
        for i in &mut chain {
            path.push('/');
            path.push_str(name(&i.name)?);
            i.path = path.clone()
        }
        self.remember(&chain);
        Ok(chain)
    }
    pub async fn mkdir(&self, parent: &str, title: &str) -> Result<Value> {
        valid_id(parent)?;
        self.post(
            "file",
            json!({"pdir_fid":parent,"file_name":name(title)?,"dir_path":"","dir_init_lock":false}),
        )
        .await
    }
    pub async fn mutate(
        &self,
        action: &str,
        ids: &[String],
        dest: &str,
        title: &str,
    ) -> Result<Value> {
        if ids.is_empty() || ids.len() > 1000 {
            return Err("selection".into());
        }
        for fid in ids {
            valid_id(fid)?;
            if fid == "0" {
                return Err("selection".into());
            }
        }
        let (op, data) = match action {
            "rename" if ids.len() == 1 => (
                "file/rename",
                json!({"fid":ids[0],"file_name":name(title)?}),
            ),
            "move" | "copy" => {
                valid_id(dest)?;
                if ids.iter().any(|i| i == dest) {
                    return Err("self-move".into());
                }
                let op = if action == "move" {
                    "file/move"
                } else {
                    "file/copy"
                };
                (
                    op,
                    json!({"action_type":1,"filelist":ids,"exclude_fids":[],"to_pdir_fid":dest}),
                )
            }
            "delete" => (
                "file/delete",
                json!({"action_type":1,"filelist":ids,"exclude_fids":[]}),
            ),
            "restore" => (
                "file/recycle/recover",
                json!({"record_list":ids,"select_mode":2}),
            ),
            "revoke" => ("share/delete", json!({"share_ids":ids})),
            _ => return Err("selection".into()),
        };
        if ids.len() > 100 && matches!(action, "restore" | "delete" | "copy" | "move") {
            for chunk in ids.chunks(100) {
                let mut msg = data.clone();
                msg[if action == "restore" {
                    "record_list"
                } else {
                    "filelist"
                }] = json!(chunk);
                self.post(op, msg).await.map_err(|_| "uncertain")?;
            }
        } else {
            self.post(op, data).await?;
        }
        if matches!(action, "delete" | "move" | "rename") {
            let mut known = self.known.write();
            for i in ids {
                known.remove(i);
            }
        }
        Ok(json!({"count":ids.len()}))
    }
    pub async fn shares(&self) -> Result<Vec<Value>> {
        let list = self
            .pages(
                "share/mypage/detail",
                &[
                    ("_order_field", "created_at"),
                    ("_order_type", "desc"),
                    ("_fetch_notify_follow", "1"),
                ],
            )
            .await?;
        Ok(list.iter().map(|i|json!({"id":txt(i,"share_id"),"name":txt(i,"title"),"created":ts(i,"created_at"),"expires":ts(i,"expired_at"),"count":int(i,"file_num"),"views":int(i,"click_pv"),"protected":int(i,"url_type")==2,"url":txt(i,"share_url")})).collect())
    }
    pub async fn share_url(&self, share_id: &str) -> Result<Value> {
        valid_id(share_id)?;
        let v = self
            .post("share/password", json!({"share_id":share_id}))
            .await?;
        let url = txt(&v, "share_url");
        parse_share(&url)?;
        Ok(json!({"url":url,"code":txt(&v,"passcode"),"id":share_id}))
    }
    pub async fn share(&self, ids: &[String], title: &str, days: u64, code: &str) -> Result<Value> {
        if ids.is_empty() || ids.len() > 1000 {
            return Err("selection".into());
        }
        for i in ids {
            if valid_id(i)? == "0" {
                return Err("selection".into());
            }
        }
        let expiry = match days {
            0 => 1,
            1 => 2,
            7 => 3,
            30 => 4,
            _ => return Err("invalid-share".into()),
        };
        let mut body =
            json!({"fid_list":ids,"title":name(title)?,"url_type":1,"expired_type":expiry});
        if !code.is_empty() {
            check_code(code)?;
            body["url_type"] = json!(2);
            body["passcode"] = json!(code)
        }
        let data = self.post("share", body).await?;
        let mut sid = txt(&data, "share_id");
        if sid.is_empty() {
            sid = txt(&data["task_resp"]["data"], "share_id")
        }
        if sid.is_empty() {
            return Err("uncertain".into());
        }
        let link = self.share_url(&sid).await.map_err(|_| "uncertain")?;
        if !code.is_empty() && txt(&link, "code").is_empty() {
            // The server may have created the share already. Never advertise
            // a link as protected if the response did not confirm a code.
            return Err("share-protection".into());
        }
        Ok(link)
    }
    pub async fn save_share(&self, link: &str, code: &str, dest: &str) -> Result<()> {
        let pwd = parse_share(link)?;
        valid_id(dest)?;
        if !code.is_empty() {
            check_code(code)?;
        }
        let data = self
            .request(
                SHARE,
                "share/sharepage/token",
                &[],
                Some(
                    json!({"pwd_id":pwd,"passcode":code,"support_visit_limit_private_share":true}),
                ),
            )
            .await?;
        let token = data["data"]["stoken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("invalid-share")?;
        self.post("share/sharepage/save",json!({"pwd_id":pwd,"stoken":token,"fid_list":[],"share_token_list":[],"pdir_fid":"0","to_pdir_fid":dest,"pdir_save_all":true,"exclude_fids":[],"scene":"link"})).await?;
        Ok(())
    }
    fn cli(&self) -> Result<Command> {
        let mut cmd = Command::new(get_cli()?);
        cmd.current_dir(dirs::home_dir().ok_or("home")?)
            .env_clear()
            .env("KUAKE_LOAD_DOTENV", "0")
            .env("KUAKE_COOKIE", self.secret.as_str())
            .env("HOME", dirs::home_dir().ok_or("home")?)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        Ok(cmd)
    }
    pub async fn signed(&self, item: &Item) -> Result<Url> {
        valid_id(&item.fid)?;
        let payload = json!({"fids":[item.fid]});
        let query = self.request(API, "file/download", &[], Some(payload)).await;
        match query {
            Ok(val) => {
                if let Some(url) = val["data"][0]["download_url"]
                    .as_str()
                    .or_else(|| val["data"]["task_resp"]["data"][0]["download_url"].as_str())
                {
                    if let Ok(link) = delivery_url(url) {
                        return Ok(link);
                    }
                }
            }
            Err(s) if s == "expired" || s == "busy" => return Err(s),
            _ => (),
        }
        let mut path = item.path.clone();
        if path.is_empty() {
            let p = self.ancestors(&item.parent).await?;
            path = format!(
                "{}/{}",
                p.last().map(|r| r.path.as_str()).unwrap_or(""),
                name(&item.name)?
            );
        }
        let mut child = self
            .cli()?
            .arg("download")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| "need-cli")?;
        let line = format!("{}\n", json!({"path":path,"fid":item.fid}));
        child
            .stdin
            .take()
            .ok_or("cli")?
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "cli")?;
        let output = tokio::time::timeout(Duration::from_secs(75), child.wait_with_output())
            .await
            .map_err(|_| "network")?
            .map_err(|_| "cli")?;
        let data = check_cli(&output.stdout)?;
        let v = &data["data"];
        if txt(v, "fid") != item.fid {
            return Err("changed".into());
        }
        delivery_url(&txt(v, "download_url"))
    }
    pub async fn range(&self, url: &Url, start: u64, end: u64) -> Result<Response> {
        if start >= end {
            return Err("range".into());
        }
        valid_signed(url.as_str())?;
        self.http
            .get(url.clone())
            .header(COOKIE, self.header())
            .header("Referer", "https://pan.quark.cn/")
            .header("Accept-Encoding", "identity")
            .header(RANGE, format!("bytes={start}-{}", end - 1))
            .send()
            .await
            .map_err(|_| "network".into())
    }
    pub async fn upload(
        &self,
        file: &Path,
        remote: &str,
        parallel: usize,
        progress: impl Fn(u64) + Send,
    ) -> Result<bool> {
        if !remote.starts_with('/')
            || remote.split('/').skip(1).any(|s| name(s).is_err())
            || !file.is_absolute()
        {
            return Err("invalid-name".into());
        }
        let mut child = self
            .cli()?
            .arg("upload")
            .arg(file)
            .arg(remote)
            .arg("--policy")
            .arg("skip")
            .arg("--max_upload_parallel")
            .arg(parallel.clamp(1, 16).to_string())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "need-cli")?;
        let mut stream = BufReader::new(child.stderr.take().ok_or("cli")?);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if stream
                .read_until(b'\r', &mut buf)
                .await
                .map_err(|_| "cli")?
                == 0
            {
                break;
            }
            if let Some((n, _)) = String::from_utf8_lossy(&buf).split_once('%') {
                if let Some(val) = n
                    .split_whitespace()
                    .next_back()
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    progress(val.min(100))
                }
            }
        }
        let result = child.wait_with_output().await.map_err(|_| "cli")?;
        Ok(txt(&check_cli(&result.stdout)?, "code") == "SKIPPED")
    }
}
fn check_cli(raw: &[u8]) -> Result<Value> {
    let data: Value = serde_json::from_slice(raw).map_err(|_| "cli")?;
    if data["success"] == true {
        return Ok(data);
    }
    let msg = txt(&data, "message").to_lowercase();
    if msg.contains("auth") || msg.contains("登录") {
        return Err("expired".into());
    }
    Err("cli".into())
}
fn parse_share(link: &str) -> Result<String> {
    let u = Url::parse(link.trim()).map_err(|_| "invalid-share")?;
    if u.scheme() != "https"
        || u.host_str() != Some("pan.quark.cn")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return Err("invalid-share".into());
    }
    let key = u
        .path()
        .trim_end_matches('/')
        .strip_prefix("/s/")
        .ok_or("invalid-share")?;
    valid_id(key)
        .map(str::to_string)
        .map_err(|_| "invalid-share".into())
}
fn check_code(code: &str) -> Result<()> {
    if code.len() == 4 && code.bytes().all(|c| c.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err("invalid-share".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_quark_https_downloads() {
        for s in [
            "https://evil.com",
            "https://ok.drive.quark.cn.example.com",
            "https://abc@cdn.drive.quark.cn/",
            "https://cdn.drive.quark.cn:8443",
            "http://cdn.drive.quark.cn",
        ] {
            assert!(valid_signed(s).is_err())
        }
        assert!(valid_signed("https://cdn.drive.quark.cn/file?sign=example").is_ok());
        assert!(valid_signed("https://dl-pc-sz.pds.quark.cn/file").is_ok());
        assert!(valid_signed("https://dl-pc-sz.pds.quark.cn.example.org/file").is_err());
        assert!(valid_signed("https://other.pds.quark.cn/file").is_err());
        assert_eq!(
            delivery_url("http://cdn.drive.quark.cn/file")
                .unwrap()
                .scheme(),
            "https"
        );
        assert!(delivery_url("http://example.com/file").is_err());
    }
    fn mock_drive(data: &str) -> Quark {
        let mut client = Quark::new("mock=session".into()).unwrap();
        client.mock = Some(Arc::new(parking_lot::Mutex::new(
            serde_json::from_str(data).unwrap(),
        )));
        client
    }
    #[tokio::test]
    async fn share_create_lookup_save_and_revoke_only_use_expected_fields() {
        let q = mock_drive(include_str!("../../tests/fixtures/shares.json"));
        let share = q
            .share(&["example-file".into()], "Example.txt", 7, "A0bc")
            .await
            .unwrap();
        assert_eq!(
            share,
            json!({"id":"example-share","url":"https://pan.quark.cn/s/example-link","code":"A0bc"})
        );
        q.save_share(share["url"].as_str().unwrap(), "A0bc", "target")
            .await
            .unwrap();
        q.mutate("revoke", &["example-share".into()], "", "")
            .await
            .unwrap();
        assert!(q.mock.unwrap().lock().is_empty());
    }
    #[tokio::test]
    async fn invalid_share_inputs_never_reach_the_service() {
        let q = mock_drive("[]");
        for (id, days, code) in [
            ("file", 14, ""),
            ("file", 7, "test+"),
            ("0", 7, ""),
            ("file", 7, "!!12"),
        ] {
            assert!(q.share(&[id.into()], "File", days, code).await.is_err());
        }
        assert!(q
            .save_share("https://example.com/s/untrusted", "", "0")
            .await
            .is_err());
        assert!(q
            .save_share("https://pan.quark.cn/s/example", "bad", "0")
            .await
            .is_err());
    }
    #[tokio::test]
    async fn missing_code_does_not_report_a_protected_share() {
        let mut steps: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/fixtures/shares.json")).unwrap();
        steps[2]["response"]["data"]["passcode"] = Value::Null;
        let q = mock_drive(&json!(steps).to_string());
        assert_eq!(
            q.share(&["example-file".into()], "Example.txt", 7, "A0bc")
                .await
                .unwrap_err(),
            "share-protection"
        );
    }
    #[test]
    fn share_links_are_not_open_redirects() {
        assert_eq!(
            parse_share("https://pan.quark.cn/s/abcd1#/list").unwrap(),
            "abcd1"
        );
        assert!(parse_share("https://pan.quark.cn.evil.test/s/foo").is_err());
        assert!(parse_share("https://pan.quark.cn/s/foo/bar").is_err());
    }
    #[test]
    fn response_does_not_echo_secrets() {
        assert_eq!(
            validate_response(&json!({"code":4,"message":"sensitive text"})).unwrap_err(),
            "cloud:4"
        );
        assert!(validate_response(&Value::Null).is_err());
    }
    #[test]
    fn maps_trash_and_does_not_leak_extra_fields() {
        let row=parse_item(&json!({"file_name":"photo","fid":"123","record_id":"abc","move_recycle_at":1234567890,"stoken":"sensitive","file_type":0})).unwrap();
        assert!(row.folder);
        assert_eq!(row.updated, 1234567890000);
        assert!(!serde_json::to_string(&row).unwrap().contains("sensitive"));
    }
    #[test]
    fn resolves_nested_by_id_and_never_substitutes_the_first_root_entry() {
        let q = Quark::new("a=test".into()).unwrap();
        let data = json!({"fid":"file","file_name":"a.bin","pdir_fid":"b","full_path":[{"fid":"0","file_name":"/"},{"fid":"a","file_name":"Alpha"},{"fid":"b","file_name":"Beta"}]});
        assert!(q.parse_info("other", &data).is_err());
        let i = q.parse_info("file", &data).unwrap();
        assert_eq!(i.path, "/Alpha/Beta/a.bin");
        assert_eq!(q.item("b").unwrap().parent, "a")
    }
    #[test]
    fn matches_prior_account_identifier() {
        assert_eq!(account_key("a=b; __kp=key; __uid=test"), hash("test"))
    }
}
