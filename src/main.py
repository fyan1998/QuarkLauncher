"""Lightweight GTK shell. The remote sign-in page has no native message bridge."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import Gdk, Gio, GLib, Gtk, WebKit2
from external import Monitor
from quark import Client, DriveError, atomic_write, read_cookie
from transfers import Queue, destination, plan

ASSETS = Path(__file__).resolve().parents[1] / "assets"
STATE = Path(GLib.get_user_state_dir()) / "qingzhou"
DEFAULT = dict(files=4, lanes=8, block=8,
               folder=GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_DOWNLOAD)
               or str(Path.home() / "Downloads"))


def preferences():
    try:
        data = json.loads((STATE / "settings.json").read_text())
        plan(data)
        return {k: data[k] for k in DEFAULT}
    except (OSError, ValueError, KeyError, TypeError, DriveError):
        return DEFAULT.copy()


def selection(path, rows):
    for row in rows:
        yield (row, [row["name"]], path.rstrip("/") + "/" + row["name"])


class Drive(Gtk.Application):
    login_uri = "https://pan.quark.cn/"

    def __init__(self):
        super().__init__(application_id="io.github.qingzhou.Drive")
        self.window = self.login = self.queue = self.client = None
        self.pool = ThreadPoolExecutor(max_workers=5)
        self.settings = preferences()
        self.listing = {}
        self.path = "/"
        self.version = self.sequence = 0
        self.checking = self.scanning = self.polling = False
        self.monitor = None

    def do_activate(self):
        if self.window:
            self.window.present()
            return
        STATE.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.window = Gtk.ApplicationWindow(application=self, title="轻舟 · 夸克网盘")
        self.window.set_default_size(1190, 780)
        self.window.set_size_request(860, 560)
        self.window.set_icon_from_file(str(ASSETS / "icon.svg"))
        self.window.connect("delete-event", self.quit_window)
        bridge = WebKit2.UserContentManager()
        bridge.register_script_message_handler("drive")
        bridge.connect("script-message-received::drive", self.message)
        self.ui = WebKit2.WebView.new_with_user_content_manager(bridge)
        self.ui.get_settings().set_enable_developer_extras(False)
        self.ui.connect("decide-policy", self.policy)
        self.ui.connect("context-menu", lambda *a: True)
        self.window.add(self.ui)
        self.window.show_all()
        self.ui.load_uri((ASSETS / "index.html").as_uri())
        GLib.timeout_add(1000, self.poll)

    def policy(self, web, decision, kind):
        if kind in (WebKit2.PolicyDecisionType.NAVIGATION_ACTION,
                    WebKit2.PolicyDecisionType.NEW_WINDOW_ACTION):
            url = decision.get_navigation_action().get_request().get_uri()
            if url != (ASSETS / "index.html").as_uri():
                decision.ignore()
                return True
        return False

    def emit(self, topic, data=None):
        if self.window:
            js = "window.receive?.(" + json.dumps(topic) + "," + json.dumps(data) + ")"
            self.ui.evaluate_javascript(js, -1, None, None, None, None)

    def work(self, fn, success, failure=None):
        def finish(task):
            if not self.window:
                return
            try:
                result = task.result()
            except Exception as e:
                msg = str(e) if isinstance(e, DriveError) else "操作失败，请检查网络、文件路径或权限"
                (failure or (lambda s: self.emit("error", s)))(msg)
            else:
                success(result)

        self.pool.submit(fn).add_done_callback(lambda task: GLib.idle_add(finish, task))

    def poll(self):
        if not self.window:
            return False
        if self.queue and not self.polling:
            queue, monitor = self.queue, self.monitor
            self.polling = True

            def deliver(rows):
                self.polling = False
                if queue is self.queue:
                    self.emit("jobs", rows)

            self.work(lambda: queue.snapshot() + monitor.sample(), deliver, lambda _: deliver(queue.snapshot()))
        return True

    def start(self):
        self.emit("settings", self.settings)
        session = STATE / "session.json"
        if session.exists():
            cookie = read_cookie(session)
        else:
            cookie = read_cookie(Path(GLib.get_user_config_dir()) / "kuake/credentials.json")
        if cookie and not self.client:
            self.verify(cookie, None)
        elif self.client:
            self.emit("profile", self.profile)
            self.browse(self.path)
        else:
            self.emit("loggedOut")

    def verify(self, cookie, window):
        if self.checking:
            return
        self.checking = True
        client = Client(cookie)
        version = self.version

        def fail(msg):
            self.checking = False
            if window and window is self.login:
                self.hint.set_text("正在等待有效的网盘登录，请完成网页验证")
            elif not window and version == self.version:
                self.emit("loggedOut", msg)

        def ok(profile):
            self.checking = False
            if self.login is not window or self.version != version:
                return
            if window:
                atomic_write(STATE / "session.json", {"cookie": cookie})
                window.destroy()
            self.version += 1
            self.client = client
            self.profile = profile
            self.monitor = Monitor(STATE / (client.account + ".external.json"))
            self.queue = Queue(STATE / (client.account + ".sqlite"), client, self.settings)
            self.emit("profile", profile)
            self.browse("/")
            self.poll()

        self.work(client.profile, ok, fail)

    def open_login(self):
        if self.login:
            self.login.present()
            return
        if self.queue:
            self.emit("error", "请先退出当前账号")
            return
        self.version += 1
        w = self.login = Gtk.Window(title="夸克网盘 · 网页登录", transient_for=self.window, modal=True)
        w.set_default_size(1040, 730)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        bar = Gtk.Box(spacing=10, margin=10)
        self.hint = Gtk.Label(label="请在夸克官网完成登录，验证后将自动返回轻舟")
        bar.pack_start(self.hint, False, False, 0)
        web = WebKit2.WebView.new_with_context(WebKit2.WebContext.new_ephemeral())
        reload_button = Gtk.Button(label="重新加载")
        reload_button.connect("clicked", lambda _: web.load_uri(self.login_uri))
        bar.pack_end(reload_button, False, False, 0)
        box.pack_start(bar, False, False, 0)
        box.pack_start(web, True, True, 0)
        w.add(box)
        w.show_all()
        manager = web.get_context().get_cookie_manager()
        last = [0]

        def got(source, result):
            if self.login is not w or self.checking:
                return
            try:
                values = {c.get_name(): c.get_value() for c in source.get_cookies_finish(result)}
                if values.get("__pus") and values.get("__puus"):
                    self.hint.set_text("登录信息已收到，正在验证…")
                    last[0] = GLib.get_monotonic_time()
                    self.verify("; ".join(k + "=" + v for k, v in values.items()), w)
            except (GLib.Error, DriveError):
                self.hint.set_text("读取登录状态失败，请重试")

        def tick():
            if self.login is not w:
                return False
            if not self.checking and GLib.get_monotonic_time() - last[0] > 6000000:
                manager.get_cookies("https://pan.quark.cn/", None, got)
            return True

        def dismissed(*_):
            self.login = None
            self.window.present()

        w.connect("destroy", dismissed)
        web.connect("load-failed", lambda *_: self.hint.set_text("页面加载失败，请检查网络后重新加载"))
        web.load_uri(self.login_uri)
        GLib.timeout_add(1400, tick)

    def browse(self, path):
        client = self.client
        self.sequence += 1
        num = self.sequence
        self.emit("busy", True)

        def loaded(rows):
            if client is self.client and self.sequence == num:
                self.path = path
                self.listing = {r["fid"]: r for r in rows}
                self.emit("listing", dict(path=path, rows=rows))

        def failed(msg):
            if client is self.client and self.sequence == num:
                self.emit("error", msg)

        self.work(lambda: client.listing(path), loaded, failed)

    def download(self, keys):
        if self.scanning:
            raise DriveError("正在添加目录，请稍后再试")
        queue, client, monitor = self.queue, self.client, self.monitor
        base = Path(self.settings["folder"]).resolve()
        paths = list(selection(self.path, [self.listing[k] for k in keys]))
        self.scanning = True

        def scan():
            count = skipped = 0
            seen = set()
            while paths and not queue.stop:
                row, rel, remote = paths.pop()
                if row["fid"] in seen:
                    continue
                seen.add(row["fid"])
                dest = destination(base, rel)
                if any(dest.is_relative_to(p) for p in monitor.reserved):
                    skipped += 1
                    continue
                if row["folder"]:
                    dest.mkdir(exist_ok=True, parents=True)
                    for child, sub, childpath in selection(remote, client.listing(remote)):
                        paths.append((child, rel + sub, childpath))
                elif dest.exists() or not queue.add(base, rel, row, remote):
                    skipped += 1
                else:
                    count += 1
            return f"已加入 {count} 个文件" + (f"，跳过 {skipped} 项已有文件或任务" if skipped else "")

        def end(message):
            self.scanning = False
            if self.queue is queue:
                self.emit("added", message)
                self.poll()

        self.work(scan, end, end)

    def message(self, manager, result):
        if self.ui.get_uri() != (ASSETS / "index.html").as_uri():
            return
        try:
            m = json.loads(result.get_js_value().to_string())
            action = m["action"]
            if action == "ready":
                self.start()
            elif action == "login":
                self.open_login()
            elif action == "save":
                new = dict(self.settings, **{k: int(m[k]) for k in ("files", "lanes", "block")})
                plan(new)
                if self.queue:
                    self.queue.configure(new)
                self.settings = new
                atomic_write(STATE / "settings.json", self.settings)
                self.emit("settings", new)
                self.emit("notice", "设置已保存")
            elif action == "choose":
                dialog = Gtk.FileChooserDialog(title="选择下载目录", transient_for=self.window,
                                               action=Gtk.FileChooserAction.SELECT_FOLDER)
                dialog.add_buttons("取消", Gtk.ResponseType.CANCEL, "选择", Gtk.ResponseType.OK)
                dialog.set_current_folder(self.settings["folder"])
                if dialog.run() == Gtk.ResponseType.OK:
                    self.settings["folder"] = str(Path(dialog.get_filename()).resolve())
                    atomic_write(STATE / "settings.json", self.settings)
                    self.emit("settings", self.settings)
                dialog.destroy()
            elif action == "open":
                path = Path(self.settings["folder"])
                if m.get("id"):
                    path = Path(self.queue.jobs[m["id"]].target).parent
                elif m.get("external") and self.monitor:
                    path = next(p for p in self.monitor.reserved if str(p) == m["external"])
                path.mkdir(parents=True, exist_ok=True)
                Gio.AppInfo.launch_default_for_uri(path.as_uri(), None)
            elif not self.queue:
                raise DriveError("请先登录")
            elif action == "list":
                path = m["path"]
                if not path.startswith("/") or any(s in (".", "..") for s in path.split("/")):
                    raise DriveError("无效路径")
                self.browse(path)
            elif action == "download":
                self.download(m["ids"])
            elif action in ("resume", "pause", "remove"):
                self.queue.control(action, m["id"])
                self.poll()
            elif action == "logout":
                self.version += 1
                old = self.queue
                self.queue = self.client = self.monitor = None
                self.listing = {}
                self.pool.submit(old.close)
                atomic_write(STATE / "session.json", {})
                self.emit("loggedOut")
        except DriveError as e:
            self.emit("error", str(e))
        except Exception:
            self.emit("error", "操作未完成，请刷新后重试")

    def quit_window(self, *_):
        if self.login:
            self.login.destroy()
        self.window = None
        if self.queue:
            self.pool.submit(self.queue.close)
        self.pool.shutdown(wait=False, cancel_futures=False)
        return False


if __name__ == "__main__":
    os.umask(0o077)
    GLib.set_application_name("轻舟")
    Drive().run(None)

