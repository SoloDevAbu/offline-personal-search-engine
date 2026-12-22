"""Synthetic physical files only. Do not persist worker output or paths."""
import json
import os
from pathlib import Path
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time

import psutil

full = sys.argv[1] == "full"
exe = Path("target/release/examples/ocr" + (".exe" if os.name == "nt" else ""))
source = Path("fixtures/ocr")
metrics = {}

with subprocess.Popen([exe, "--offline-ocr-worker", "262144"], stdin=subprocess.PIPE,
                      stdout=subprocess.PIPE) as worker:
    for name, pages, label in [("light.png", 1, "image"), ("scans.pdf", 2, "pdfPage")]:
        data = (source/name).read_bytes()
        frame = struct.pack("<I", len(data) | ((pages == 2) << 31)) + data
        samples = []
        for _ in range(6 if full else 3):
            start = time.perf_counter()
            worker.stdin.write(frame)
            worker.stdin.flush()
            response = json.loads(worker.stdout.readline())
            elapsed = (time.perf_counter()-start)*1000
            assert response["state"] == "Recognized"
            if response["init_us"]:
                metrics.update(initMs=response["init_us"]/1000, firstRequestMs=elapsed)
            else:
                samples.append(elapsed/pages)
        metrics[label+"WarmMs"] = statistics.median(samples)
    worker.stdin.close()
    assert worker.wait(timeout=5) == 0

def cpu(p):
    times = p.cpu_times()
    return times.user+times.system

def sample(p):
    parent = psutil.Process(p.pid)
    phase = None
    def output():
        nonlocal phase
        for line in p.stdout:
            if line.startswith("{"):
                metrics.update(json.loads(line))
            else:
                phase = line.strip()
    reader = threading.Thread(target=output)
    reader.start()
    idle = {}
    peak = child_peak = child_count = 0
    active = {}
    while p.poll() is None:
        try:
            now = time.monotonic()
            rss = parent.memory_info().rss
            children = parent.children(recursive=True)
            child_count = max(child_count,len(children))
            for child in children:
                mem = child.memory_info().rss
                child_peak = max(child_peak,mem)
                rss += mem
                if phase == "batch":
                    active[child.pid] = cpu(child)
            peak = max(peak,rss)
            if phase in ("off","on","batch"):
                idle.setdefault(phase,[]).append((now,rss,cpu(parent),len(children)))
        except (psutil.NoSuchProcess,psutil.AccessDenied):
            pass
        time.sleep(.008)
    reader.join()
    assert p.returncode == 0 and "files" in metrics
    metrics.update(treePeakMB=peak/1e6, workerPeakMB=child_peak/1e6, maxChildren=child_count)
    for name in ("off","batch","on"):
        group = idle[name]
        if name != "batch":
            group = group[len(group)//4:]
            assert not any(x[3] for x in group)
            metrics[name+"MB"] = statistics.median(x[1] for x in group)/1e6
        seconds = group[-1][0]-group[0][0]
        cpu_time = group[-1][2]-group[0][2]+(sum(active.values()) if name=="batch" else 0)
        metrics[name+"CpuPct"] = cpu_time*100/seconds

with tempfile.TemporaryDirectory(dir=Path.cwd() if os.name=="nt" else None) as tmp:
    folder = Path(tmp)/"receipts"
    folder.mkdir()
    for i in range(36 if full else 6):
        name = "light.png" if i%6 else "scans.pdf"
        shutil.copyfile(source/name,folder/(str(i)+name))
    with subprocess.Popen([exe,tmp],stdout=subprocess.PIPE,text=True) as process:
        sample(process)
print("OCR", metrics)
Path("reports/ocr.json").write_text(json.dumps(metrics,indent=2))
