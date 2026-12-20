import os
from pathlib import Path
import sys
import tempfile
import threading
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from quark import DriveError, allowed_url, find_url, valid_name
from transfers import MIB, Queue, plan


class Response:
    status_code = 206

    def __init__(self, server, start, end):
        self.server = server
        self.start, self.end = start, end
        self.headers = {"Content-Range": f"bytes {start}-{end-1}/{len(server.body)}"}

    def __enter__(self):
        return self

    def __exit__(self, *args):
        pass

    def iter_content(self, step):
        for i in range(self.start, self.end, step):
            yield self.server.body[i:min(i+step, self.end)]
            if self.server.block and i == 0:
                self.server.entered.set()
                self.server.proceed.wait(2)


class Server:
    def __init__(self):
        self.body = os.urandom(3*MIB+1234)
        self.requests = []
        self.block = False
        self.bad = False
        self.entered = threading.Event()
        self.proceed = threading.Event()

    def url(self, fid, remote):
        return "memory"

    def request(self, url, start, end):
        self.requests.append((start, end))
        r = Response(self, start, end)
        if self.bad:
            r.headers["Content-Range"] = "bytes 123-234/1000"
        return r


class QueueTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.server = Server()
        self.open()

    def open(self, lanes=4):
        self.queue = Queue(self.base / "queue.db", self.server,
                           dict(files=2, lanes=lanes, block=1))

    def tearDown(self):
        self.server.proceed.set()
        self.queue.close()
        self.tmp.cleanup()

    def add(self, name="test.bin"):
        row = {"fid": "123", "size": len(self.server.body)}
        return self.queue.add(self.base, [name], row, "/" + name)

    def wait_for(self, fn):
        deadline = time.monotonic()+4
        while time.monotonic() < deadline:
            if fn():
                return
            time.sleep(.01)
        self.fail(str(self.queue.snapshot()))

    def done(self):
        self.wait_for(lambda: self.queue.snapshot()[0]["status"] == "done")

    def test_ranges_publish_identical_bytes_and_skip_duplicates(self):
        self.assertTrue(self.add())
        self.assertFalse(self.add())
        self.done()
        self.assertEqual((self.base/"test.bin").read_bytes(), self.server.body)
        self.assertEqual(len(self.server.requests), 4)
        self.assertFalse(list(self.base.glob("*.part")))
        self.queue.control("remove", self.queue.snapshot()[0]["id"])
        self.assertTrue((self.base/"test.bin").is_file())

    def test_pause_restart_resumes_at_exact_byte(self):
        self.queue.configure(dict(files=1, lanes=1, block=1))
        self.server.block = True
        self.add()
        self.assertTrue(self.server.entered.wait(2))
        self.queue.control("pause", "*")
        self.server.proceed.set()
        self.queue.close()
        self.open(1)
        task = self.queue.snapshot()[0]
        self.assertEqual(task["status"], "paused")
        self.assertEqual(task["got"], 65536)
        self.queue.control("resume", "*")
        self.done()
        self.assertEqual(self.server.requests[1][0], 65536)
        self.assertEqual((self.base/"test.bin").read_bytes(), self.server.body)

    def test_wrong_range_is_not_written(self):
        self.server.bad = True
        self.add()
        self.wait_for(lambda: bool(self.queue.snapshot()[0]["error"]))
        self.assertFalse((self.base/"test.bin").exists())
        self.assertEqual(self.queue.snapshot()[0]["got"], 0)

    def test_protects_existing_file_and_symlink(self):
        (self.base/"existing").write_text("keep")
        (self.base/"link").symlink_to(self.base/"existing")
        for name in ["existing", "link", "../bad", "/bad"]:
            with self.assertRaises(DriveError):
                self.add(name)
        self.assertEqual((self.base/"existing").read_text(), "keep")

    def test_zero_length(self):
        self.server.body = b""
        self.add()
        self.done()
        self.assertEqual((self.base/"test.bin").read_bytes(), b"")
        self.assertEqual(self.server.requests, [])


class BoundaryTests(unittest.TestCase):
    def test_confines_credentials_to_download_hosts(self):
        good = "https://cdn.drive.quark.cn/file"
        for url in ["https://x.drive.quark.cn.other.net", "http://x.drive.quark.cn",
                    "https://name@x.drive.quark.cn", "https://x.drive.quark.cn:80",
                    "https://other.com", "file:///tmp/secret"]:
            self.assertFalse(allowed_url(url))
        self.assertEqual(list(find_url({"a": ["https://example.org", good]})), [good])

    def test_limits(self):
        for name in ["", ".", "..", "dir/file", "abc\0d"]:
            with self.assertRaises(DriveError):
                valid_name(name)
        with self.assertRaises(DriveError):
            plan(dict(files=32, lanes=128, block=8))


if __name__ == "__main__":
    unittest.main()

