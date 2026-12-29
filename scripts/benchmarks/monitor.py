"""Measure real native monitoring separately from database-only fixtures."""
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import threading
import time

import psutil

binary = Path("target/release/examples/monitor" + (".exe" if os.name == "nt" else ""))
out = Path("reports/monitor.json")
out.parent.mkdir(exist_ok=True)
mode = sys.argv[1]
results = dict(platform=platform.platform(), mode=mode,
               commit=subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip())
phase = "active"


def read(stream):
    global phase
    start_cpu = None
    for line in stream:
        key, value = line.split()
        if key == "phase":
            if value in ("Balanced", "BatterySaver", "Performance") or start_cpu is not None:
                try:
                    cpu = proc.cpu_times()
                    current = (time.monotonic(), cpu.user + cpu.system)
                    if start_cpu is not None:
                        dt = current[0]-start_cpu[0]
                        if dt > 0:
                            results[phase+"CpuPct"] = 100*(current[1]-start_cpu[1])/dt
                        start_cpu = None
                    else:
                        start_cpu = current
                except psutil.Error:
                    start_cpu = None
            phase = value
        else:
            results[key] = float(value)


with tempfile.TemporaryDirectory(dir=out.parent.resolve()) as tmp:
    child = subprocess.Popen([binary, mode, tmp], stdout=subprocess.PIPE, text=True)
    proc = psutil.Process(child.pid)
    reader = threading.Thread(target=read, args=(child.stdout,), daemon=True)
    reader.start()
    start = time.monotonic()
    peak = wal_peak = 0
    samples = {}
    db = Path(tmp)/"data"/"foundation.sqlite"
    wal = Path(str(db)+"-wal")
    try:
        while child.poll() is None:
            if time.monotonic()-start > 300:
                raise TimeoutError("Monitoring workload stalled")
            try:
                name = phase
                rss = proc.memory_info().rss
                peak = max(peak, rss)
                wal_bytes = wal.stat().st_size if wal.exists() else 0
                wal_peak = max(wal_peak, wal_bytes)
                if name != "active":
                    cpu = proc.cpu_times()
                    handles = proc.num_handles() if os.name == "nt" else proc.num_fds()
                    row = dict(time=time.monotonic(), cpu=cpu.user+cpu.system, rss=rss/1e6,
                               threads=proc.num_threads(), handles=handles, wal=wal_bytes,
                               stamp=(db.stat().st_mtime_ns, wal.stat().st_mtime_ns))
                    if hasattr(proc, "io_counters"):
                        row["writes"] = proc.io_counters().write_bytes
                    samples.setdefault(name, []).append(row)
            except (psutil.NoSuchProcess, FileNotFoundError):
                pass
            time.sleep(.04)
        reader.join(3)
        if child.wait() or "shutdownMs" not in results:
            raise RuntimeError("Incomplete monitoring workload")
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()

for name in ("off", "on", "settled", "stopped"):
    rows = samples[name]
    a, b = rows[0], rows[-1]
    results[name+"Cpu"] = 100*(b["cpu"]-a["cpu"])/(b["time"]-a["time"])
    results[name+"MB"] = sum(x["rss"] for x in rows)/len(rows)
    results[name+"Threads"] = b["threads"]
    results[name+"Handles"] = b["handles"]
    results[name+"DbChanges"] = sum(x["stamp"] != y["stamp"] for x,y in zip(rows,rows[1:]))
    if "writes" in b:
        results[name+"WriteBytes"] = b["writes"]-a["writes"]
results.update(peakMB=peak/1e6, walGrowthBytes=wal_peak-samples["off"][0]["wal"],
               cpuDelta=results["onCpu"]-results["offCpu"],
               memoryDeltaMB=results["onMB"]-results["offMB"])
out.write_text(json.dumps(results, indent=2))
print(json.dumps(results))
