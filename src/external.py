"""Read-only progress for opted-in, pre-existing kuake jobs."""
import hashlib
import json
from pathlib import Path
import time


class Monitor:
    def __init__(self, spec):
        self.groups = []
        self.reserved = set()
        self.last = {}
        self.rows = []
        self.checked = 0
        if not spec.is_file():
            return
        for item in json.loads(spec.read_text()):
            base = Path(item["folder"])
            self.reserved.add(base)
            files = []
            for name, size in item["files"].items():
                path = base / name
                if not path.is_relative_to(base) or ".." in path.parts:
                    continue
                split = item.get("split")
                key = hashlib.sha256((base.name + "/" + name).encode()).hexdigest()
                files.append((path, size, Path(split) / (key + ".part") if split else None))
            self.groups.append((base, files))

    def sample(self):
        now = time.monotonic()
        if not self.groups or now - self.checked < 6:
            return self.rows
        partials = {}
        cache = Path.home() / ".cache/kuake/downloads"
        for part in cache.glob("*/data.part"):
            try:
                target = json.loads(part.with_name("identity.json").read_text())["target"]
                partials[target] = part.stat().st_size
            except (OSError, KeyError, ValueError):
                continue
        rows = []
        for base, files in self.groups:
            got = total = count = 0
            for path, size, split in files:
                total += size
                try:
                    if path.is_file() and path.stat().st_size == size:
                        got += size
                        count += 1
                    elif split and split.is_file():
                        got += min(size, split.stat().st_blocks * 512)
                    else:
                        got += min(size, partials.get(str(path), 0))
                except OSError:
                    continue
            then, old = self.last.get(base, (now, got))
            self.last[base] = (now, got)
            rows.append(dict(name=base.name, path=str(base), got=got, size=total, external=True,
                             speed=max(0, (got - old) / max(1, now - then)), count=count,
                             total=len(files), status="done" if count == len(files) else "external"))
        self.checked, self.rows = now, rows
        return rows

