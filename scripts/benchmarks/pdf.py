"""Bounded on-disk extraction workloads. Include parser children in peak samples."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import psutil
from pdf_fixture import document

mode = sys.argv[1]
binary = Path("target/release/examples/pdf" + (".exe" if os.name == "nt" else ""))
out = Path("reports/pdf.json")
out.parent.mkdir(exist_ok=True)
results = dict(mode=mode, commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(), total={})
with tempfile.TemporaryDirectory(dir=out.parent.resolve()) as tmp:
    for name, pages, lines, count in [("small",1,3,20),("medium",16,20,8),("large",128,48,3)]:
        texts = ["\n".join(f"Library guide, section {p}, item {i}. Local storage and privacy."
                           for i in range(lines)) for p in range(pages)]
        texts[-1] += "\nFinalsection"
        data = document(texts)
        results[name] = dict(inputBytes=len(data))
        folder = Path(tmp)/name
        folder.mkdir()
        for i in range(count if mode=="full" else 2):
            (folder/f"guide-{i}.pdf").write_bytes(data)
    child = subprocess.Popen([binary,tmp],stdout=subprocess.PIPE,text=True)
    proc = psutil.Process(child.pid)
    recovered = None
    peak = peak_cpu = peak_worker = 0
    start = last = time.monotonic()
    last_cpu = {}
    try:
        while child.poll() is None:
            now = time.monotonic()
            if now-start>150:
                raise TimeoutError("PDF benchmark stalled")
            try:
                rss = proc.memory_info().rss
                workers = proc.children()
                worker_rss = sum(w.memory_info().rss for w in workers)
                peak_worker = max(worker_rss,peak_worker)
                peak = max(peak,rss+worker_rss)
                if now-last>=.05:
                    cpu = {p.pid:sum(p.cpu_times()[:2]) for p in [proc,*workers]}
                    peak_cpu = max(peak_cpu,100*sum(max(0,t-last_cpu.get(pid,0)) for pid,t in cpu.items())/(now-last))
                    last_cpu,last = cpu,now
                if not workers and rss > 0:
                    recovered = rss
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
            time.sleep(.005)
        if child.wait():
            raise RuntimeError("PDF benchmark failed")
        for line in child.stdout:
            group, metric, value = line.split()
            results[group][metric] = float(value)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
    if recovered is None:
        raise RuntimeError("Missing post-extraction sample")
    results["total"].update(peakMB=peak/1e6,peakWorkerMB=peak_worker/1e6,postCloseMB=recovered/1e6,peakCpuPct=peak_cpu)
out.write_text(json.dumps(results, indent=2))
print(json.dumps(results))
