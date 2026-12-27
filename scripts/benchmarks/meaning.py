"""Sample the real CPU encoder separately from vector lookup and desktop tests."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import psutil

binary = Path("target/release/examples/meaning"+(".exe" if os.name=="nt" else ""))
with tempfile.TemporaryDirectory(dir=".") as root:
    start = time.monotonic()
    child = subprocess.Popen([binary, str(Path(root).resolve()), sys.argv[1]], stdout=subprocess.PIPE, text=True)
    proc = psutil.Process(child.pid)
    results = {"modelBytes": Path("src-tauri/minilm.q8").stat().st_size}
    stages = []
    def capture():
        for line in child.stdout:
            if line.startswith("{"):
                results.update(json.loads(line))
            else:
                stages.append(line.strip())
    thread = threading.Thread(target=capture)
    thread.start()
    peak = cpu = 0
    while child.poll() is None:
        if time.monotonic()-start>300:
            child.kill()
            child.wait()
            raise TimeoutError("Encoder timeout")
        try:
            rss = proc.memory_info().rss/1e6
            times = proc.cpu_times()
            cpu = max(cpu,times.user+times.system)
            peak = max(peak,rss)
            if stages and rss and (stages[-1]!="unloaded" or "unloadedMB" not in results):
                results[stages[-1]+"MB"]=rss
        except psutil.NoSuchProcess:
            break
        time.sleep(.01)
    thread.join()
    assert not child.wait() and results["chunks"]
    results.update(peakMB=peak,cpuSeconds=cpu,wallSeconds=time.monotonic()-start)
    Path("reports/semantic.json").write_text(json.dumps(results,indent=2))
    print(json.dumps(results))
