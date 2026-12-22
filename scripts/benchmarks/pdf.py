"""Bounded on-disk extraction workloads. Include parser children in peak samples."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import struct
from image_fixture import png

import psutil
from pdf_fixture import document
from office_fixture import package, archive

mode = sys.argv[1]
binary = Path("target/release/examples/pdf" + (".exe" if os.name == "nt" else ""))
def fixtures(tmp,results,office):
    if office:
        for kind in ("docx","xlsx","pptx"):
            for tier,rows,count in [("small",2,10),("medium",512,4),("large",12000,2)]:
                name=kind+tier
                if mode!="full":
                    rows=min(rows,1500)
                    count=1
                data=archive(package(kind,rows))
                folder=Path(tmp)/name
                folder.mkdir()
                results[name]=dict(inputBytes=len(data),records=rows)
                for i in range(count):
                    (folder/f"guide-{i}.{kind}").write_bytes(data)
        folder=Path(tmp)/"mixed"
        folder.mkdir()
        batch={kind:archive(package(kind,256)) for kind in ("docx","xlsx","pptx")}
        batch["pdf"]=document(["Library guide","Finalsection"])
        results["mixed"]=dict(batchBytes=sum(map(len,batch.values())))
        for i in range(4 if mode=="full" else 1):
            for kind,data in batch.items():
                (folder/f"guide-{i}.{kind}").write_bytes(data)
        return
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

def images(tmp,results):
    study=Path("fixtures/images")
    files=["tiles.png","tiles.bmp","tiles.webp","motion.gif","tiles.tiff","rotated.jpg","alpha.png"]
    for name,batch in [
        ("vectors",[(study/"vector.svg").read_bytes()]*96),
        ("icons",[(study/"blue.png").read_bytes()]*256),
        ("raster",[(study/path).read_bytes() for path in files]*12),
        ("largephotos",[png(4096,2048,gradient=True)]*8)
    ]:
        folder=Path(tmp)/name
        folder.mkdir()
        if mode!="full":
            batch=batch[:8 if name!="largephotos" else 2]
        results[name]=dict(inputBytes=sum(map(len,batch)))
        for i,data in enumerate(batch):
            ext="svg" if name=="vectors" else files[i%len(files)].split(".")[1] if name=="raster" else "png"
            (folder/f"picture-{i}.{ext}").write_bytes(data)
    # First response includes process launch. Subsequent responses use the same worker.
    for name,source in [("header","vector.svg"),("palette","gradient.png")]:
        frame=(study/source).read_bytes()
        payload=struct.pack("<I",len(frame))+frame
        times=[]
        start=time.monotonic()
        with subprocess.Popen([binary,"--offline-image-worker"],stdin=subprocess.PIPE,stdout=subprocess.PIPE) as proc:
            try:
                for _ in range(16):
                    proc.stdin.write(payload)
                    proc.stdin.flush()
                    _,state,p=json.loads(proc.stdout.readline())
                    assert state in (0,1) and p["width"]>0
                    times.append((time.monotonic()-start)*1000)
                    start=time.monotonic()
                proc.stdin.close()
                assert proc.wait(timeout=3)==0
            finally:
                if proc.poll() is None:
                    proc.kill()
        cold=times.pop(0)
        times.sort()
        results[name]=dict(firstMs=cold,p50Ms=times[7],p95Ms=times[-1],perSec=len(times)*1000/sum(times))


def sample(tmp,results,workload,metrics):
    # Windows anonymous pipes can fill before the sampler waits for exit.
    child = subprocess.Popen([binary,tmp,workload],stdout=metrics,text=True)
    proc = psutil.Process(child.pid)
    recovered = None
    peak = peak_cpu = peak_worker = peak_host = 0
    start = last = time.monotonic()
    last_cpu = {}
    try:
        while child.poll() is None:
            now = time.monotonic()
            if now-start>150:
                raise TimeoutError("Document benchmark stalled")
            try:
                rss = proc.memory_info().rss
                peak_host=max(peak_host,rss)
                workers = proc.children()
                worker_rss = sum(w.memory_info().rss for w in workers)
                peak_worker = max(worker_rss,peak_worker)
                peak = max(peak,rss+worker_rss)
                if now-last>=.05:
                    cpu = {p.pid:sum(p.cpu_times()[:2]) for p in [proc,*workers]}
                    peak_cpu = max(peak_cpu,100*sum(max(0,t-last_cpu.get(pid,0)) for pid,t in cpu.items())/(now-last))
                    last_cpu,last = cpu,now
                if rss > 0:
                    recovered = None if workers else rss
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
            time.sleep(.005)
        if child.wait():
            raise RuntimeError("Document benchmark failed")
        metrics.seek(0)
        for line in metrics:
            group, metric, value = line.split()
            results[group][metric] = float(value)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
    if recovered is None:
        raise RuntimeError("Missing post-extraction sample")
    results["total"].update(peakHostMB=peak_host/1e6,peakMB=peak/1e6,peakWorkerMB=peak_worker/1e6,postCloseMB=recovered/1e6,peakCpuPct=peak_cpu)

for workload in (sys.argv[2:] or ["pdf","office","images"]):
    office=workload=="office"
    out=Path(f"reports/{workload}.json")
    out.parent.mkdir(exist_ok=True)
    results=dict(mode=mode,commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(),total={})
    with tempfile.TemporaryDirectory(dir=out.parent.resolve()) as tmp:
        if workload=="images":
            images(tmp,results)
        else:
            fixtures(tmp,results,office)
        with tempfile.TemporaryFile(mode="w+t") as metrics:
            sample(tmp,results,workload,metrics)
    out.write_text(json.dumps(results,indent=2))
    print(json.dumps(results))
