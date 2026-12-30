"""Supplementary runs only. Keep smaps and workload markers out of v1."""
import ctypes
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
from interactions import interactions


def mac_accounting(directory):
    if sys.platform != "darwin":
        return None
    dylib = str(Path(directory)/"usage.dylib")
    subprocess.run(["xcrun", "clang", "-dynamiclib", "scripts/benchmarks/darwin.c",
                    "-o", dylib], check=True, timeout=45)
    usage = ctypes.CDLL(dylib).process_usage
    usage.argtypes = [ctypes.c_int, ctypes.POINTER(ctypes.c_uint64)]
    usage.restype = ctypes.c_int
    return usage


def descendants(root):
    if sys.platform != "darwin":
        return root.children(recursive=True)
    # proc_listchildpids queries one parent. Walking the entire machine's
    # process table on each 100 ms tick can consume the sampling interval.
    pending = [root.pid]
    seen = {root.pid}
    children = []
    while pending:
        parent = pending.pop()
        buf = (ctypes.c_int * 128)()
        count = list_children(parent, buf, ctypes.sizeof(buf))
        if count < 0 or count >= len(buf):
            return root.children(recursive=True)
        for pid in buf[:count]:
            if pid <= 0 or pid in seen:
                continue
            seen.add(pid)
            try:
                children.append(psutil.Process(pid))
                pending.append(pid)
            except psutil.NoSuchProcess:
                continue
    return children


if sys.platform == "darwin":
    list_children = ctypes.CDLL("/usr/lib/libproc.dylib").proc_listchildpids
    list_children.argtypes = [ctypes.c_int, ctypes.POINTER(ctypes.c_int), ctypes.c_int]
    list_children.restype = ctypes.c_int


def sample(root, details, usage):
    groups = {}
    try:
        processes = [root, *descendants(root)]
    except (psutil.Error, OSError):
        return {}
    incomplete = set()
    ids = {p.pid for p in processes}
    # WebKit XPC services can be parented by launchd. Report these
    # separately on disposable macOS hosts. Attribution is approximate.
    if sys.platform == "darwin" and os.getenv("GITHUB_ACTIONS") == "true":
        processes.extend(p for p in psutil.process_iter(["name"])
                         if p.pid not in ids and "webkit." in (p.info["name"] or "").lower())
    for proc in processes:
        kind = None
        try:
            with proc.oneshot():
                name = proc.name().lower()
                kind = ("webkitXPC" if proc.pid not in ids else "host" if proc.pid == root.pid else
                        "graphics" if "gpu" in name else
                        "web" if "webkitweb" in name or "webview" in name or "webkit.webcontent" in name else "other")
                mem = proc.memory_info()
                cpu = proc.cpu_times()
                # Publish only a complete observation. Never mutate group
                # counters while a required process query can still fail.
                row = dict(rss=mem.rss, cpu=cpu.user+cpu.system,
                           threads=proc.num_threads(), processes=1)
                if getattr(mem, "private", None) is not None:
                    row["private"] = mem.private
                try:
                    row["handles"] = proc.num_handles() if os.name=="nt" else proc.num_fds()
                except (psutil.Error, OSError):
                    pass
                if usage is None and hasattr(proc, "io_counters"):
                    try:
                        counters = proc.io_counters()
                        row.update(reads=counters.read_bytes, writes=counters.write_bytes)
                    except (psutil.Error, OSError):
                        pass
                if usage is not None:
                    values = (ctypes.c_uint64 * 3)()
                    if usage(proc.pid, values) == 0:
                        row.update(zip(("footprint","reads","writes"), values))
                elif details:
                    try:
                        full = proc.memory_full_info()
                        for key in ("uss","pss"):
                            if getattr(full, key, None) is not None:
                                row[key] = getattr(full, key)
                    except (psutil.Error, OSError):
                        pass
                identity = (proc.pid, proc.create_time())
        except (psutil.Error, OSError):
            if kind is None:
                return {}  # Cannot attribute the missing process.
            incomplete.add(kind)
            continue
        groups.setdefault(kind, []).append((identity, row))
    result = {}
    for kind, members in groups.items():
        if kind in incomplete:
            continue
        rows = [row for _,row in members]
        # Optional counters must be available for every member.
        common = set.intersection(*(set(r) for r in rows))
        result[kind] = {k:sum(r[k] for r in rows) for k in common
                        if all(r[k] is not None and r[k] >= 0 for r in rows)}
        result[kind]["members"] = sorted(pid for pid,_ in members)
    return result


def trace(binary, env, mode, usage):
    start = time.monotonic()
    child = subprocess.Popen([binary], stdout=subprocess.PIPE, text=True,
                             env=dict(env, PROFILE_MODE=mode))
    root = psutil.Process(child.pid)
    data = dict(samples=[], events=[], sql=[],storage=[])
    phase = "startup"

    def read():
        nonlocal phase
        for line in child.stdout:
            if line.startswith("SHOT profile "):
                value = line[13:].strip()
                if value.startswith("{"):
                    message = json.loads(value)
                    if "previews" in message:
                        data["lifecycle"] = message
                    else:
                        data["events"].append(message)
                else:
                    phase = value
                    print(mode, phase, file=sys.stderr, flush=True)
                    if mode == "soak" and phase in ("liveOn","liveResults") and sys.platform == "linux":
                        subprocess.run(["import", "-window", "Offline Personal Search Engine",
                                        "reports/"+phase+".png"], check=True, timeout=3)
                    if mode == "soak" and phase in ("liveAdd","liveEdit","liveDelete"):
                        file = Path(env["OFFLINE_SEARCH_FIXTURE"])/"Field notebook.txt"
                        if phase == "liveDelete":
                            file.unlink()
                        else:
                            file.write_text("Observations from the " + ("orchard" if phase == "liveAdd" else "marshland") + " survey")
                    if mode == "soak" and phase in ("hiddenIndex", "removeFixture"):
                        file = Path(env["OFFLINE_SEARCH_FIXTURE"])/"Window fixture.txt"
                        if phase == "hiddenIndex":
                            # Allow the native minimize request to take effect.
                            # No commands depend on a hidden WebView timer.
                            time.sleep(1)
                            file.write_text("windowfixture")
                        else:
                            file.unlink()
                    if mode == "soak" and phase.startswith("change"):
                        fixture = Path(env["OFFLINE_SEARCH_FIXTURE"])
                        i = int(phase[6:])
                        (fixture/"Journal 42.txt").write_text(f"revisiontoken{i} " + "v"*i)
                        (fixture/f"Journal {100+i}.txt").unlink()
                        (fixture/f"Added {i}.txt").write_text("generated")
                    if mode == "soak" and phase.startswith("recover"):
                        db = Path(env["PROBE_DB"])/"foundation.sqlite"
                        data["storage"].append(dict(dbBytes=db.stat().st_size,walBytes=Path(str(db)+"-wal").stat().st_size))
            elif phase in ("minimized", "hiddenIndex") and line.startswith("MINIMIZED "):
                data[phase] = line.split()[1]=="true"
            elif phase in ("minimized", "hiddenIndex") and line.startswith("MINIMIZED_TOTAL "):
                data[phase+"Total"] = int(line.split()[1])
            elif line.startswith("CLOSING"):
                data["closing"] = time.monotonic()
            elif line.startswith("SQL "):
                data["sql"].append([phase, *map(float, line.split()[1:])])

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    try:
        while child.poll() is None:
            elapsed = time.monotonic() - start
            if elapsed > 300:
                raise TimeoutError("Desktop profile stalled in " + phase)
            try:
                data["samples"].append([elapsed, phase, sample(root, len(data["samples"]) % 5 == 0, usage)])
            except psutil.NoSuchProcess:
                break
            time.sleep(.2)
        ended = time.monotonic()
        reader.join(3)
        if child.wait(timeout=5) or phase != ("restored" if mode == "restart" else "done"):
            raise RuntimeError("Incomplete desktop profile in "+phase)
        data["shutdownMs"] = (ended-data.pop("closing"))*1000
        if mode == "soak":
            if data.get("minimizedTotal") != 1200 or data.get("hiddenIndexTotal") != 1201:
                raise RuntimeError("Unexpected index size before restore")
            if len(data.get("lifecycle", {}).get("previews", [])) != 3:
                raise RuntimeError("Incomplete view lifecycle sequence")
            if len(data["events"])!=6 or len(data["storage"])!=6:
                raise RuntimeError("Incomplete recovery sequence")
            for event,storage in zip(data["events"],data["storage"]):
                storage.update(event)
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
    usage = mac_accounting(directory)
    for mode in ("session", "restart", "soak"):
        result[mode] = trace(binary, env, mode, usage)
        result[mode]["summary"] = summarize(result[mode])
        if mode == "session" and len(result[mode]["events"]) != 13:
            raise RuntimeError("Incomplete feature trace")
        Path("reports/desktop.json").write_text(json.dumps(result))
    interactions(binary,env,fixture)
    return usage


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
