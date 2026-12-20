"""Durable queue with a global worker budget and per-file HTTP ranges."""
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
import os
from pathlib import Path
import sqlite3
import threading
import time
import uuid

from quark import DriveError, valid_name

MIB = 1024 ** 2
BUDGET = 32


def plan(settings):
    files = int(settings["files"])
    lanes = int(settings["lanes"])
    block = int(settings["block"])
    if not (1 <= files <= 16 and 1 <= lanes <= 32 and block in (1, 2, 4, 8, 16, 32)):
        raise DriveError("下载参数超出范围")
    return files, lanes, block * MIB


def destination(base, relative):
    path = base
    for part in relative:
        path = path / valid_name(part)
        if path.is_symlink():
            raise DriveError("目标路径中有符号链接，已停止写入")
    return path


@dataclass
class Task:
    id: str
    fid: str
    remote: str
    target: str
    size: int
    block: int
    state: str = "queued"
    error: str = ""
    offsets: dict = field(default_factory=dict)
    busy: set = field(default_factory=set)
    signed: str = ""
    refresh: float = 0
    cooldown: float = 0
    failures: int = 0
    head: int = 0
    received: int = 0
    rate: deque = field(default_factory=deque)
    url_lock: object = field(default_factory=threading.Lock)

    @property
    def temp(self):
        return Path(self.target).with_name(".qdrive-" + self.id + ".part")

    def reserve(self):
        i = self.head
        while i * self.block < self.size:
            lo, hi = i * self.block, min((i + 1) * self.block, self.size)
            offset = self.offsets.get(i, 0)
            if offset == hi - lo and i == self.head:
                self.head += 1
            if offset < hi - lo and i not in self.busy:
                self.busy.add(i)
                return i, lo + offset, hi
            i += 1
        return None

    def display(self, now):
        while self.rate and now - self.rate[0][0] > 10:
            self.rate.popleft()
        self.rate.append((now, self.received))
        then, count = self.rate[0]
        speed = (self.received - count) / max(1, now - then) if self.busy else 0
        return dict(id=self.id, name=Path(self.target).name, path=self.target,
                    size=self.size, got=self.received, status=self.state, error=self.error,
                    lanes=len(self.busy), speed=round(max(0, speed)))


class Queue:
    def __init__(self, database, client, settings):
        self.client = client
        self.lock = threading.Condition(threading.RLock())
        self.stop = False
        self.targets = set()
        self.jobs = {}
        self.pool = ThreadPoolExecutor(max_workers=BUDGET)
        self.throttle = 0
        self.limit = BUDGET
        self.db = sqlite3.connect(database, check_same_thread=False)
        self.db.execute("PRAGMA journal_mode=WAL")
        self.db.execute("PRAGMA busy_timeout=5000")
        self.db.executescript("""
            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY, fid TEXT, remote TEXT, target TEXT, size INTEGER,
                block INTEGER, state TEXT, error TEXT);
            CREATE TABLE IF NOT EXISTS pieces (
                id TEXT, idx INTEGER, n INTEGER, PRIMARY KEY (id, idx));
        """)
        for row in self.db.execute("SELECT * FROM tasks ORDER BY rowid"):
            task = Task(*row)
            path = Path(task.target)
            if task.state == "done":
                task.received = task.size
            elif task.temp.is_file() and not task.temp.is_symlink():
                length = task.temp.stat().st_size
                for idx, n in self.db.execute("SELECT idx,n FROM pieces WHERE id=?", (task.id,)):
                    if idx * task.block + n <= length:
                        task.offsets[idx] = n
                        task.received += n
            else:
                self.db.execute("DELETE FROM pieces WHERE id=?", (task.id,))
            if task.state == "running":
                task.state = "queued"
            if task.state != "done" and path.is_file() and task.temp.is_file():
                if path.samefile(task.temp) and path.stat().st_size == task.size:
                    self._complete(task)
            self.jobs[task.id] = task
            if task.state != "done":
                self.targets.add(task.target)
        self.db.commit()
        self.configure(settings)
        self.worker = threading.Thread(target=self._dispatch, daemon=True)
        self.worker.start()

    def configure(self, settings):
        with self.lock:
            self.files, self.lanes, self.block = plan(settings)
            self.lock.notify_all()

    def add(self, base, relative, row, remote):
        path = destination(base, relative)
        with self.lock:
            if self.stop:
                raise DriveError("下载队列已关闭")
            if str(path) in self.targets or (path.exists() and any(
                    t.target == str(path) for t in self.jobs.values())):
                return False
            if path.exists():
                raise DriveError("已有同名文件，未覆盖 " + path.name)
            task = Task(uuid.uuid4().hex, row["fid"], remote, str(path), row["size"], self.block)
            self.db.execute("INSERT INTO tasks VALUES(?,?,?,?,?,?,?,?)",
                            (task.id, task.fid, task.remote, task.target, task.size,
                             task.block, task.state, ""))
            self.db.commit()
            self.jobs[task.id] = task
            if task.state != "done":
                self.targets.add(task.target)
            self.lock.notify_all()
            return True

    def _state(self, t, state, error=""):
        t.state, t.error = state, error
        self.db.execute("UPDATE tasks SET state=?,error=? WHERE id=?", (state, error, t.id))
        self.db.commit()

    def control(self, action, key):
        with self.lock:
            if key != "*" and key not in self.jobs:
                raise DriveError("任务不存在")
            for t in list(self.jobs.values()) if key == "*" else [self.jobs[key]]:
                if action == "pause" and t.state in ("queued", "running"):
                    self._state(t, "paused")
                elif action == "resume" and t.state in ("paused", "failed"):
                    t.failures, t.cooldown, t.signed = 0, 0, ""
                    self._state(t, "queued")
                elif action == "remove" and key != "*":
                    if t.busy or t.state not in ("paused", "failed", "done"):
                        raise DriveError("请先暂停，等待线程停止后再移除")
                    if t.state != "done":
                        t.temp.unlink(missing_ok=True)
                    self.db.execute("DELETE FROM tasks WHERE id=?", (t.id,))
                    self.db.execute("DELETE FROM pieces WHERE id=?", (t.id,))
                    self.db.commit()
                    if t.state != "done":
                        self.targets.discard(t.target)
                    del self.jobs[t.id]
            self.lock.notify_all()

    def snapshot(self):
        with self.lock:
            now = time.monotonic()
            return [t.display(now) for t in self.jobs.values()]

    def _complete(self, t):
        self.db.execute("DELETE FROM pieces WHERE id=?", (t.id,))
        self._state(t, "done")
        self.targets.discard(t.target)
        t.temp.unlink(missing_ok=True)
        t.signed = ""
        t.offsets.clear()

    def _prepare(self, t):
        path = Path(t.target)
        if path.resolve() != path or path.exists() or t.temp.is_symlink():
            raise DriveError("目标已存在或路径不安全，未覆盖")
        path.parent.mkdir(exist_ok=True, parents=True)
        if not t.temp.exists():
            if t.received:
                raise DriveError("临时文件已丢失，请重新建立任务")
            t.temp.touch(mode=0o600, exist_ok=False)
        if t.temp.stat().st_nlink != 1 or not t.temp.is_file():
            raise DriveError("临时文件不可写")
        if t.received == t.size and not t.busy:
            if t.temp.stat().st_size != t.size:
                raise DriveError("文件大小校验失败")
            os.link(t.temp, path)
            self._complete(t)
        elif t.state == "queued":
            self._state(t, "running")

    def _dispatch(self):
        with self.lock:
            while not self.stop:
                now = time.monotonic()
                active = [t for t in self.jobs.values() if t.state in ("running", "queued")][:self.files]
                slots = self.limit - sum(len(t.busy) for t in self.jobs.values())
                for t in active:
                    try:
                        if t.state == "queued" or (not t.busy and t.received == t.size):
                            self._prepare(t)
                    except (OSError, DriveError) as e:
                        self._state(t, "failed", str(e) if isinstance(e, DriveError) else "检查目录权限或磁盘空间")
                if now >= self.throttle:
                    while slots > 0:
                        used = 0
                        for t in sorted(active, key=lambda x: len(x.busy)):
                            if t.state != "running" or t.cooldown > now or len(t.busy) >= self.lanes:
                                continue
                            piece = t.reserve()
                            if piece:
                                self.pool.submit(self._piece, t, *piece)
                                used += 1
                                slots -= 1
                                if not slots:
                                    break
                        if not used:
                            break
                self.lock.wait(0.35 if active else 5)

    def _checkpoint(self, t, idx, n, fd):
        os.fdatasync(fd)
        with self.lock:
            self.db.execute("INSERT OR REPLACE INTO pieces VALUES(?,?,?)", (t.id, idx, n))
            self.db.commit()
            t.received += n - t.offsets.get(idx, 0)
            t.offsets[idx] = n

    def _piece(self, t, idx, pos, end):
        fd = None
        initial = saved = pos
        fault = None
        try:
            with t.url_lock:
                if not t.signed or time.monotonic() > t.refresh:
                    t.signed = self.client.url(t.fid, t.remote)
                    t.refresh = time.monotonic() + 1200
                url = t.signed
            if self.stop or t.state != "running":
                return
            with self.client.request(url, pos, end) as r:
                if r.status_code in (401, 403, 412):
                    with t.url_lock:
                        if t.signed == url:
                            t.signed = ""
                    raise DriveError("下载链接失效，请重试或重新登录")
                if r.status_code in (429, 503):
                    with self.lock:
                        now = time.monotonic()
                        if now >= self.throttle:
                            self.limit = max(1, self.limit // 2)
                            self.throttle = now + 30
                    raise DriveError("服务繁忙，已降低并发")
                full = r.status_code == 200 and pos == 0 and end == t.size
                exact = (r.status_code == 206 and
                         r.headers.get("Content-Range") == f"bytes {pos}-{end - 1}/{t.size}")
                if not (full or exact) or r.headers.get("Content-Encoding", "identity") != "identity":
                    raise DriveError("服务器返回了不匹配的分段")
                fd = os.open(t.temp, os.O_WRONLY | os.O_NOFOLLOW)
                mark = time.monotonic()
                for data in r.iter_content(64 * 1024):
                    if self.stop or t.state != "running":
                        return
                    if pos + len(data) > end:
                        raise DriveError("分段长度超出请求范围")
                    if os.pwrite(fd, data, pos) != len(data):
                        raise OSError("short write")
                    pos += len(data)
                    if pos - saved >= 2 * MIB or time.monotonic() - mark > 2:
                        self._checkpoint(t, idx, pos - idx * t.block, fd)
                        saved, mark = pos, time.monotonic()
                if pos != end:
                    raise DriveError("连接中断")
        except DriveError as e:
            fault = str(e)
        except Exception:
            fault = "连接或写入失败，请检查网络和磁盘"
        finally:
            try:
                if fd is not None and pos > saved:
                    self._checkpoint(t, idx, pos - idx * t.block, fd)
            except (OSError, sqlite3.Error):
                fault = "保存断点失败，请检查磁盘空间"
            finally:
                if fd is not None:
                    os.close(fd)
                with self.lock:
                    t.busy.discard(idx)
                    if t.state == "running" and not self.stop:
                        if fault:
                            if time.monotonic() >= t.cooldown:
                                t.failures += 1
                                t.cooldown = time.monotonic() + min(30, 2 ** t.failures)
                            if t.failures >= 5:
                                self._state(t, "failed", fault)
                            else:
                                t.error = fault + "，稍后自动重试"
                        elif pos > initial:
                            t.error = ""
                            t.failures = 0
                    self.lock.notify_all()

    def close(self):
        with self.lock:
            self.stop = True
            self.lock.notify_all()
        self.worker.join()
        self.pool.shutdown()
        self.db.close()

