"""Render synthetic data in the actual desktop WebView without account or network access."""
import sys
from pathlib import Path
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
import main
from main import Drive, Gdk, GLib
from gi.repository import Soup

out = Path(sys.argv[1]) if len(sys.argv) > 1 else None
if out:
    out.mkdir(parents=True, exist_ok=True)


class Preview(Drive):
    login_uri = "about:blank"
    passed = False
    screen = 0

    def do_activate(self):
        main.Gtk.Settings.get_default().props.gtk_xft_dpi = 96 * 1024
        Gdk.Screen.get_default().set_resolution(96)
        super().do_activate()
        self.ui.set_zoom_level(1.0)

    def start(self):
        self.emit("settings", dict(main.DEFAULT, folder="~/Downloads"))
        self.emit("profile", dict(name="演示用户", used=200000000000, total=1099511627776,
                                  member="SUPER_VIP"))
        samples = ["来自：分享", "摄影素材", "学习笔记", "设计资源", "城市漫步.mp4", "素材备份.zip",
                   "春季旅行计划.pdf", "草地与海.jpg"]
        rows = [dict(fid=str(i), name=s, folder=i<4, size=(i+1)*2000000, time=1772114000)
                for i,s in enumerate(samples)]
        self.emit("listing", dict(path="/", rows=rows))
        demo = [dict(id=str(i), name=name, size=6400000000, got=n*64000000, speed=s,
                     status=status, lanes=8 if s else 0, path="~/Downloads/"+name)
                for i,(name,n,s,status) in enumerate([
                    ("自然风光 · 海岛日落.mp4", 68, 7240000, "running"),
                    ("工作流与示例素材.zip", 32, 3500000, "running"),
                    ("项目备份.zip", 12, 0, "paused"),
                    ("素材说明.pdf", 100, 0, "done")])]
        self.emit("jobs", demo)
        GLib.timeout_add(700, self.check)

    def check(self):
        script = [
            "document.querySelectorAll('tbody tr').length===8",
            "document.querySelectorAll('.transfer').length===4",
            "document.querySelector('#lanes').value==='8'",
        ][self.screen]
        self.ui.evaluate_javascript(script, -1, None, None, None, self.done)
        return False

    def done(self, web, result):
        if not web.evaluate_javascript_finish(result).to_boolean():
            print("UI assertion failed", self.screen)
            self.quit()
            return
        if out:
            win = web.get_window()
            image = Gdk.pixbuf_get_from_window(win, 0, 0, web.get_allocated_width(), web.get_allocated_height())
            image.savev(str(out / (["files", "transfers", "settings"][self.screen]+".png")), "png", [], [])
        self.screen += 1
        if self.screen == 3:
            main.Client.profile = lambda _: dict(name="测试用户", used=0, total=100, member="")
            main.Client.listing = lambda *_: []
            self.open_login()
            view = self.login.get_child().get_children()[-1]
            manager = view.get_context().get_cookie_manager()
            for name in ("__pus", "__puus"):
                manager.add_cookie(Soup.Cookie.new(name, "synthetic", ".quark.cn", "/", 60))
            GLib.timeout_add(200, self.check_login)
        else:
            page = ["files", "transfers", "settings"][self.screen]
            web.evaluate_javascript(f"document.querySelector('[data-act={page}]').click()", -1, None, None, None, None)
            GLib.timeout_add(500, self.check)


    def check_login(self):
        if self.login or not self.queue:
            return True
        assert (main.STATE / "session.json").stat().st_mode & 0o777 == 0o600
        self.queue.close()
        self.queue = None
        self.passed = True
        self.quit()
        return False


with tempfile.TemporaryDirectory() as tmp:
    main.STATE = Path(tmp)
    app = Preview()
    GLib.timeout_add_seconds(14, app.quit)
    app.run([])
    if not app.passed:
        sys.exit("WebView smoke test did not pass")
    print("WebView smoke test passed")

