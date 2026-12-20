"""The CLI handles metadata. Only the download worker receives signed URLs."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import threading
from urllib.parse import urlsplit

import requests


class DriveError(Exception):
    """A message safe to display to the user."""


def atomic_write(path, data):
    tmp = path.with_suffix(".new")
    with tmp.open("w", encoding="utf-8") as f:
        os.fchmod(f.fileno(), 0o600)
        json.dump(data, f, ensure_ascii=False)
        f.flush()
        os.fsync(f.fileno())
    tmp.replace(path)


def valid_name(name):
    if not isinstance(name, str) or name in ("", ".", "..") or "/" in name or "\0" in name:
        raise DriveError("不支持此文件名")
    return name


def allowed_url(url):
    try:
        u = urlsplit(url)
        return (u.scheme == "https" and u.hostname and u.hostname.endswith(".drive.quark.cn")
                and u.port in (None, 443) and u.username is None and "\\" not in u.netloc)
    except (ValueError, TypeError):
        return False


def find_url(obj):
    if isinstance(obj, str):
        if allowed_url(obj):
            yield obj
    elif isinstance(obj, (dict, list)):
        for child in obj.values() if isinstance(obj, dict) else obj:
            yield from find_url(child)


def read_cookie(path):
    try:
        data = json.loads(path.read_text())
        return data.get("cookie") or data.get("Cookie") or ""
    except (OSError, ValueError, AttributeError):
        return ""


class Client:
    def __init__(self, cookie):
        if not cookie or "\r" in cookie or "\n" in cookie:
            raise DriveError("请先登录夸克网盘")
        self._cookie = cookie
        fields = dict(pair.strip().split("=", 1) for pair in cookie.split(";") if "=" in pair)
        identity = fields.get("__uid") or fields.get("__kp") or cookie
        self.account = hashlib.sha256(identity.encode()).hexdigest()
        installed = Path.home() / ".local/bin/kuake"
        self.cli = str(installed) if installed.is_file() else shutil.which("kuake")
        self.local = threading.local()

    def call(self, *args, payload=b""):
        if not self.cli:
            raise DriveError("未找到 kuake，请先运行安装脚本")
        env = {k: v for k, v in os.environ.items() if not k.startswith("KUAKE_")}
        env.update(KUAKE_COOKIE=self._cookie, KUAKE_LOAD_DOTENV="0")
        try:
            p = subprocess.run([self.cli, *args], input=payload, stdout=subprocess.PIPE,
                               stderr=subprocess.DEVNULL, timeout=60, env=env, cwd=Path.home())
            result = json.loads(p.stdout)
        except (ValueError, OSError, subprocess.TimeoutExpired):
            raise DriveError("网盘请求失败，请检查网络和 kuake 版本") from None
        if not result.get("success"):
            message = str(result.get("message", "")).lower()
            if "auth" in message or "登录" in message or "cookie" in message:
                raise DriveError("登录已过期，请重新登录")
            raise DriveError("网盘请求失败，请检查权限或稍后重试")
        return result["data"]

    def profile(self):
        data = self.call("user")
        return {"name": data.get("nickname") or "夸克用户", "used": data.get("use_capacity", 0),
                "total": data.get("total_capacity", 0), "member": data.get("member_type", "")}

    def listing(self, path):
        rows = self.call("list", path)["list"]
        return [dict(name=valid_name(r["file_name"]), fid=str(r["fid"]), size=int(r["size"]),
                     folder=bool(r["dir"]), time=r.get("mtime", 0)) for r in rows]

    def url(self, fid, remote):
        payload = (json.dumps({"fid": fid, "path": remote}) + "\n").encode()
        url = next(find_url(self.call("download", payload=payload)), None)
        if not url:
            raise DriveError("无法取得可信的夸克下载地址")
        return url

    def request(self, url, start, end):
        if not allowed_url(url):
            raise DriveError("拒绝非夸克下载地址")
        if not hasattr(self.local, "session"):
            self.local.session = requests.Session()
            self.local.session.trust_env = False
        headers = {"Cookie": self._cookie, "Range": f"bytes={start}-{end-1}",
                   "Accept-Encoding": "identity", "Referer": "https://pan.quark.cn/"}
        return self.local.session.get(url, headers=headers, allow_redirects=False,
                                      stream=True, timeout=(10, 25))

