"""Generate immutable SQLite fixtures once, then benchmark isolated working copies."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import sqlite3
import time

import psutil

binary = Path("target/release/examples/workload" + (".exe" if os.name == "nt" else ""))
cache = Path("benchmarks/datasets")
cache.mkdir(parents=True, exist_ok=True)
out = Path("reports/search.json")
out.parent.mkdir(exist_ok=True)
sizes = [1000] if sys.argv[1] == "smoke" else [1000, 10000, 100000, 500000, 1000000]


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run(*args):
    start = time.monotonic()
    rss = []
    cpu = 0
    with tempfile.TemporaryFile() as log:
        child = subprocess.Popen([binary, *map(str, args)], stdout=log)
        proc = psutil.Process(child.pid)
        while child.poll() is None:
            if time.monotonic()-start > 600:
                child.kill()
                child.wait()
                raise TimeoutError(f"{args[0]} exceeded 10 minutes")
            try:
                rss.append(proc.memory_info().rss)
                times = proc.cpu_times()
                cpu = times.user + times.system
            except psutil.NoSuchProcess:
                break
            time.sleep(.01)
        if child.wait():
            raise RuntimeError(f"{args[0]} failed")
        log.seek(0)
        result = {"peakMB": max(rss, default=0)/1e6, "lastMB": rss[-1]/1e6 if rss else None,
                  "cpuPct": cpu*100/(time.monotonic()-start)}
        for line in log:
            name, *values = line.decode().split()
            if name == "plan":
                result.setdefault("plans", {}).setdefault(values[0], []).append(" ".join(values[1:]))
                continue
            nums = sorted(map(float, values))
            if name.endswith(("Ms","Bytes")):
                result[name] = nums[0]
            elif nums:
                result[name] = dict(samples=len(nums), **{
                    f"p{p}": nums[(p*len(nums)-1)//100] for p in [50,95,99]})
        if rss:
            result["firstMB"]=rss[0]/1e6
            result["recoveredMB"]=(max(rss)-rss[-1])/1e6
        return result


report = dict(mode="release", platform=platform.system(), arch=platform.machine(),
              cpu=platform.processor() or platform.machine(),ram=psutil.virtual_memory().total, cores=os.cpu_count(), hardware=os.getenv("BENCH_CLASS","local"),
              date=time.time(), commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(), tiers=[])
# Seed 7919, deterministic v4. Only generated synthetic records are reused.
previous = None
start = 0
total_ms = 0
for size in sizes:
    key = f"v5-generator5-7919-{sys.platform}-{platform.machine()}-{size}"
    immutable = cache / (key+".sqlite")
    metadata = cache / (key+".json")
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        working = Path(tmp)/"index.sqlite"
        cached=immutable.exists() and metadata.exists()
        if not cached:
            if previous:
                shutil.copyfile(previous,working)
            stats = run("generate",working,start,size)
            stats["sha256"] = digest(working)
            working.replace(immutable)
            metadata.write_text(json.dumps(stats))
        stats = json.loads(metadata.read_text())
        if digest(immutable) != stats["sha256"]:
            raise RuntimeError("Fixture integrity mismatch: "+key)
        total_ms += stats["buildMs"]
        tier = dict(count=size,fixture=key,reused=cached,generation=stats,bytes=immutable.stat().st_size,
                    bytesPerRecord=immutable.stat().st_size/size,recordsPerSec=size*1000/total_ms)
        if sys.argv[1] != "prepare":
            shutil.copyfile(immutable,working)
            tier["searchMs"] = run("search",working,size)
            tier["advancedMs"] = run("advanced", working, size, 3 if sys.argv[1] == "smoke" else 15)
            if size in (100000, 1000000):
                tier["extendedMs"] = run("extended",working,size)
                tier["repeatMs"] = run("repeat",working,size)
            tier["dateMs"] = run("dates",working,3 if sys.argv[1]=="smoke" else 16)
            with sqlite3.connect(working) as con:
                tier["plans"] = {label:[r[3] for r in con.execute("EXPLAIN QUERY PLAN "+statement)]
                    for label,statement in {
                        "prefix": "SELECT id FROM files WHERE name >= 'report' AND name < 'reporu' ORDER BY name,id LIMIT 61",
                        "ext": "SELECT id FROM files WHERE ext='txt' ORDER BY modified DESC,id DESC LIMIT 61",
                        "content":"SELECT rowid FROM docs WHERE docs MATCH 'weekly' ORDER BY rowid DESC LIMIT 61",
                        "substring":"SELECT rowid FROM names WHERE names MATCH 'ésumé' ORDER BY rowid DESC LIMIT 61"
                    }.items()}
                try:
                    tier["indexBytes"] = con.execute("SELECT sum(pgsize) FROM dbstat WHERE name NOT IN ('files','docs_content')").fetchone()[0]
                    tier["storage"] = dict(con.execute("SELECT name,sum(pgsize) FROM dbstat GROUP BY name"))
                    tier["imageBytes"]=sum(tier["storage"].get(name,0) for name in ["images","swatches","pixels","gamut","capture"])
                except sqlite3.OperationalError:
                    tier["indexBytes"] = None
            con.close()
            tier["visualMs"]=run("visual",working,size,3 if sys.argv[1]=="smoke" else 16)
            tier["semanticMs"]=run("vectors",working,size,3 if sys.argv[1]=="smoke" else 16)
            tier["smartMs"]=run("smart",working,size,3 if sys.argv[1]=="smoke" else 16)
            # Run after the original timings and storage snapshots. The dense
            # collision fixture mutates only the disposable 100K copy.
            tier["stages"] = run("stages",working,size,3 if sys.argv[1]=="smoke" else 16)
            tier["vectorCosts"] = dict(
                bytesPerPassage=tier["semanticMs"]["vectorBytes"]/(size//5),
                bytesPerImage=tier["visualMs"]["visualBytes"]/(size//10))
            if "storage" in tier:
                pages = tier["storage"]
                costs = {
                    "metadata": ["files", "sqlite_autoindex_files_1", "links", "owners"],
                    "names": [k for k in pages if k.startswith("names_")]+["filename"],
                    "docs": [k for k in pages if k.startswith("docs_")],
                    "ocr": [k for k in pages if k.startswith(("recognized_", "ocr_"))],
                    "images": ["images","swatches","pixels","gamut","capture"],
                }
                used = {k for names in costs.values() for k in names}
                costs["remaining"] = [k for k in pages if k not in used]
                tier["allocatedBytes"] = {label:sum(pages.get(k,0) for k in keys)
                                          for label,keys in costs.items()}
            with tempfile.TemporaryDirectory(dir=cache) as disposable:
                shutil.copyfile(immutable, Path(disposable)/"foundation.sqlite")
                tier["privacy"] = run("privacy", disposable, size)
            target={100000:50,1000000:150}.get(size)
            if target:
                tier["targetMisses"]=[k for k,v in tier["searchMs"].items() if isinstance(v,dict) and v["p95"]>=target]
                tier["advancedMisses"] = [k for k,v in tier["advancedMs"].items() if isinstance(v,dict) and v.get("p95",0)>=target]
                if tier["advancedMisses"]:
                    print("Advanced p95 target missed",size,tier["advancedMisses"])
                if tier["targetMisses"]:
                    print("Search p95 target missed",size,tier["targetMisses"])
        report["tiers"].append(tier)
        print(size, round(tier["recordsPerSec"]), "records/s",flush=True)
        previous,start = immutable,size
if sys.argv[1] != "prepare":
    report["dateParser"] = run("parseDates",10 if sys.argv[1]=="smoke" else 300)
    report["physical"] = run("physical")
    report["writes"] = run("writes")
    if sys.argv[1] == "full":
        report["sustained"] = run("sustained")
    out.write_text(json.dumps(report,indent=2))
