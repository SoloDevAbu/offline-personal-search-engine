"""Physical preview process tree, separate from the indexed-record tiers."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import psutil

exe = Path("target/release/examples/preview"+(".exe" if os.name == "nt" else ""))
with tempfile.TemporaryDirectory(dir=Path("reports").resolve()) as temp:
    worker = subprocess.Popen([exe,temp,"30" if sys.argv[1]=="full" else "5"],
                              stdout=subprocess.PIPE,text=True)
    process = psutil.Process(worker.pid)
    values = {}
    state = []
    def read():
        for line in worker.stdout:
            if line.startswith("{"):
                values.update(json.loads(line))
            else:
                state.append(line.strip())
    output = threading.Thread(target=read)
    output.start()
    peak = 0
    while worker.poll() is None:
        try:
            rss = process.memory_info().rss
            children = process.children(recursive=True)
            total = rss + sum(c.memory_info().rss for c in children)
            if state:
                peak = max(peak, total)
                values[state[-1]+"MB"] = round(total/1e6,3)
                if state[-1]=="closed":
                    values["remainingWorkers"] = len(children)
        except (psutil.NoSuchProcess,psutil.AccessDenied):
            pass
        time.sleep(.005)
    output.join()
    assert worker.returncode == 0 and values["remainingWorkers"] == 0 and values["cycles"]
    values["treePeakMB"] = round(peak/1e6,3)
    Path("reports/preview.json").write_text(json.dumps(values,indent=2))
