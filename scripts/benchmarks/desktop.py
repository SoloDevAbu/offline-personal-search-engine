"""Supplementary runs only. Keep smaps and workload markers out of v1."""
import json
import os
import platform
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil
from summary import summarize


def sample(root, details):
    groups = {}
    for proc in [root, *root.children(recursive=True)]:
        try:
            with proc.oneshot():
                name = proc.name().lower()
                kind = ("host" if proc.pid == root.pid else
                        "graphics" if "gpu" in name else
                        "web" if "webkitweb" in name or "webview" in name or "webkit.webcontent" in name else "other")
                mem = proc.memory_info()
                cpu = proc.cpu_times()
                row = groups.setdefault(kind, dict(rss=0, cpu=0, threads=0))
                row["rss"] += mem.rss
                row["cpu"] += cpu.user + cpu.system
                row["threads"] += proc.num_threads()
                if hasattr(proc, "io_counters"):
                    row["writes"] = row.get("writes", 0) + proc.io_counters().write_bytes
                if details and sys.platform == "linux":
                    full = proc.memory_full_info()
                    for key in ("pss", "uss"):
                        row[key] = row.get(key, 0) + getattr(full, key)
        except (psutil.Error, OSError):
            continue
    return groups


def trace(binary, env, mode):
    start = time.monotonic()
    child = subprocess.Popen([binary], stdout=subprocess.PIPE, text=True,
                             env=dict(env, PROFILE_MODE=mode))
    root = psutil.Process(child.pid)
    data = dict(samples=[], events=[], sql=[])
    phase = "startup"

    def read():
        nonlocal phase
        for line in child.stdout:
            if line.startswith("SHOT profile "):
                value = line[13:].strip()
                if value.startswith("{"):
                    data["events"].append(json.loads(value))
                else:
                    phase = value
                    print(mode, phase, file=sys.stderr, flush=True)
            elif line.startswith("SQL "):
                data["sql"].append([phase, *map(float, line.split()[1:])])

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    try:
        while child.poll() is None:
            elapsed = time.monotonic() - start
            if elapsed > 150:
                raise TimeoutError("Desktop profile stalled in " + phase)
            try:
                data["samples"].append([elapsed, phase, sample(root, len(data["samples"]) % 5 == 0)])
            except psutil.NoSuchProcess:
                break
            time.sleep(.2)
        reader.join(3)
        if child.wait(timeout=5) or phase != ("done" if mode == "session" else "restored"):
            raise RuntimeError("Incomplete desktop profile")
        return data
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()


def profile(binary, directory, fixture):
    env = dict(os.environ, PROBE_DB=str(Path(directory)/"profile"),
               XDG_DATA_HOME=directory, OFFLINE_SEARCH_FIXTURE=str(fixture))
    result = dict(platform=platform.platform(), hardware=os.getenv("BENCH_CLASS", "local"),
                  mode="release", arch=platform.machine(), files=1200,
                  commit=subprocess.check_output(["git","rev-parse","HEAD"], text=True).strip())
    for mode in ("session", "restart"):
        result[mode] = trace(binary, env, mode)
        result[mode]["summary"] = summarize(result[mode])
        if mode == "session" and len(result[mode]["events"]) != 13:
            raise RuntimeError("Incomplete feature trace")
        Path("reports/desktop.json").write_text(json.dumps(result))


def populate(fixture):
    fixture.mkdir()
    for i in range(1200):
        name = f"Research {i:02} – Architecture.md" if i < 12 else f"Journal {i}.txt"
        text = "Notes on distributed systems and databases" if i < 12 else "Design reviews and product plans. " * 250
        (fixture/name).write_text(text, encoding="utf-8")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=Path("reports").resolve() if os.name == "nt" else None) as directory:
        fixture = Path(directory)/"Field notes"
        populate(fixture)
        profile(sys.argv[1], directory, fixture)
