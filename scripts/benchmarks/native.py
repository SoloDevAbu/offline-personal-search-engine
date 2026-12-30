"""Run only the instrumented local release. No user paths or document data."""
from contextlib import nullcontext
from datetime import datetime
import json
import os
from pathlib import Path
import queue
import select
import subprocess
import sys
import tempfile
import threading
import time

import psutil
from desktop import descendants, populate, profile, sample
from summary import summarize


def capture(name="native"):
    path = str(Path(f"reports/{name}.png").absolute())
    if sys.platform == "linux":
        subprocess.run(["import", "-window", "Offline Personal Search Engine", path], check=True, timeout=3)
    elif sys.platform == "darwin":
        subprocess.run(["screencapture", "-x", path], check=True)
    else:
        subprocess.run(["powershell", "-NoProfile", "-Command",
                        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; "
                        "$r=[Windows.Forms.Screen]::PrimaryScreen.Bounds; "
                        "$b=New-Object Drawing.Bitmap $r.Width,$r.Height; "
                        "$g=[Drawing.Graphics]::FromImage($b); "
                        "$g.CopyFromScreen(0,0,0,0,$r.Size); $b.Save($env:SHOT,[Drawing.Imaging.ImageFormat]::Png)"],
                       env=dict(os.environ, SHOT=path), check=True)
    if not Path(path).stat().st_size:
        raise RuntimeError("Empty screenshot")


def read_tree(process, root):
    # The root can exit between poll() and children(). Windows can also
    # deny a process handle during teardown. Never accept a partial tree
    # on access denial or substitute a zero sample for a lost root.
    for attempt in range(3):
        try:
            rss = cpu = backend = 0
            for proc in [root, *descendants(root)]:
                try:
                    # On Darwin both values come from the same pidtaskinfo.
                    # Sample it once per process per tick, never across ticks.
                    with proc.oneshot() if sys.platform == "darwin" else nullcontext():
                        resident = proc.memory_info().rss
                        times = proc.cpu_times()
                    rss += resident
                    if proc.pid == process.pid:
                        backend = resident
                    cpu += times.user + times.system
                except psutil.NoSuchProcess:
                    if proc.pid == root.pid:
                        raise
                    continue
            return rss, cpu, backend
        except (psutil.AccessDenied, psutil.NoSuchProcess):
            if process.poll() is not None:
                return None
            if attempt == 2:
                raise
            time.sleep(.005)


def darwin_timer():
    # Keep the clock in the sampler only. NOTE_CRITICAL requests minimal
    # coalescing (Darwin sys/event.h). One timer event can represent several
    # expired intervals. Always take just one actual reading when woken.
    timer = select.kqueue()
    try:
        event = select.kevent(1, filter=select.KQ_FILTER_TIMER,
                              flags=select.KQ_EV_ADD | select.KQ_EV_ENABLE,
                              fflags=0x20, data=100)
        timer.control([event], 0, 0)
        return timer
    except BaseException:
        timer.close()
        raise


def wait_tick(timer):
    if timer is None:
        time.sleep(.1)
        return
    events = timer.control(None, 1, 1.)
    if not events or events[0].flags & select.KQ_EV_ERROR:
        raise RuntimeError("Native sampling timer unavailable")


def timing(line, stages):
    if line.startswith("SHOT startupTiming "):
        names = ["shellMs","renderConfigMs","engineOpenMs","resourcesMs","listenersMs","shortcutMs"]
    elif line.startswith("SHOT bootTiming "):
        names = ["appModuleMs","mountMs","elements"]
    else:
        return False
    for name, value in zip(names, line.split()[2:], strict=True):
        if float(value) >= 0:
            stages[name] = float(value)
    return True


def run(first):
    env = dict(os.environ, HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1")
    start = time.monotonic()
    process = subprocess.Popen([sys.argv[1]], stdout=subprocess.PIPE, text=True, env=env)
    events = queue.Queue()
    software = threading.Event()

    stages = {}
    last_stage = "launch"
    def read():
        nonlocal last_stage
        for line in process.stdout:
            if timing(line, stages):
                continue
            if line.startswith("SOFTWARE_PAINT"):
                software.set()
            elif line.startswith("SHOT advancedTiming "):
                values = sorted(map(float, line.split()[2:]))
                if len(values) != 10:
                    raise RuntimeError("Incomplete advanced desktop sample")
                Path("reports/advanced-visible.json").write_text(json.dumps(dict(
                    samples=values, p50=values[4], p95=values[9], p99=values[9])))
            elif line.startswith("SHOT smartTiming "):
                image, text = map(float, line.split()[2:])
                Path("reports/smart-visible.json").write_text(json.dumps(dict(imageMs=image,textMs=text)))
            elif line.startswith("SHOT previewTiming "):
                Path("reports/preview-visible.json").write_text(json.dumps(dict(
                    firstTextMs=float(line.split()[2]), audio=line.split()[3], video=line.split()[4])))
            elif line.startswith("SHOT metrics "):
                elapsed, frame = map(float,line.split()[2:])
                Path("reports/interaction.json").write_text(json.dumps({"inputToPaintMs":elapsed,"frameMs":frame}))
            elif line.startswith("SHOT "):
                name = line.split()[1]
                if name in {"onboarding","locations","indexing","results","inspector","light","dark","advanced","filtered","correction","pdf","pdf-scan","docx","xlsx","pptx","colors","camera","ocr","scanned","consent","plain","enlarged","audio","video","actions","dates","date-edit","semantic","visual","similar","smart","smart-text"}:
                    last_stage = name
                    if sys.platform=="linux":
                        capture(name)
                elif name in {"zoomed","mediaAudio","mediaVideo","videoPlay","videoProgress","previewEnd"}:
                    last_stage = name
            elif line.startswith("READY "):
                events.put((time.monotonic(), *map(float, line.split()[1:])))

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    root = psutil.Process(process.pid)
    peak = 0
    ready = None
    idle = []
    timer = None
    read_ms = gap_ms = 0.
    try:
        if sys.platform == "darwin":
            timer = darwin_timer()
        while process.poll() is None:
            now = time.monotonic()
            if now - start > 30:
                raise TimeoutError("No clean desktop shutdown after "+last_stage)
            if ready is None and not events.empty():
                ready, ipc, render = events.get()
                if first and (sys.platform == "linux" or os.getenv("CAPTURE_TEST_DESKTOP") == "1"):
                    capture()
            before = time.monotonic()
            sample = read_tree(process, root)
            if sample is None:
                break
            rss, cpu, backend = sample
            peak = max(peak, rss)
            if ready and 1.5 < now - ready < 5.5:
                if idle:
                    gap_ms = max(gap_ms, (now-idle[-1][0])*1000)
                read_ms = max(read_ms, (time.monotonic()-before)*1000)
                idle.append((now, cpu, rss, backend))
            wait_tick(timer)
        if process.returncode or not ready or len(idle) < 20:
            raise RuntimeError(f"Native probe failed (exit {process.returncode}, ready {bool(ready)}, idle samples {len(idle)}, max gap {gap_ms:.1f} ms, max read {read_ms:.1f} ms)")
        reader.join(2)
        delta = idle[-1][0] - idle[0][0]
        return {**({"softwarePaint": int(software.is_set())} if sys.platform=="linux" else {}),
                **stages, "idleSamples":len(idle), "maxIdleGapMs":gap_ms, "maxTreeReadMs":read_ms,
                "backendMB": sum(x[3] for x in idle)/len(idle)/1e6,
                "childrenMB": sum(x[2]-x[3] for x in idle)/len(idle)/1e6,
                "startupMs": (ready-start)*1000, "ipcMs": ipc, "renderMs": render,
                "idleCpuPct": sum(max(0, b[1]-a[1]) for a,b in zip(idle,idle[1:]))*100/delta,
                "idleMB": sum(x[2] for x in idle)/len(idle)/1e6, "peakMB": peak/1e6}
    finally:
        if timer is not None:
            timer.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def shell_pair(binary, directory, usage):
    # Supplementary only. Keep the v1 timings, sampling and working set separate.
    pair = {}
    for mode in ("control", "empty"):
        base = Path(directory)/mode
        base.mkdir()
        env = dict(os.environ, PROFILE_MODE=mode, PROBE_DB=str(base/"db"),
                   XDG_DATA_HOME=str(base), HTTP_PROXY="http://127.0.0.1:1",
                   HTTPS_PROXY="http://127.0.0.1:1")
        env.pop("OFFLINE_SEARCH_FIXTURE", None)
        stages = {}
        ready = queue.Queue()
        def read():
            for line in child.stdout:
                if line.startswith("READY "):
                    stamp, ipc, render = time.monotonic(), *map(float, line.split()[1:])
                    stages.update(startupMs=(stamp-start)*1000, ipcMs=ipc, renderMs=render)
                    ready.put(stamp)
                else:
                    timing(line, stages)
        start = time.monotonic()
        child = subprocess.Popen([binary], stdout=subprocess.PIPE, text=True, env=env)
        reader = threading.Thread(target=read, daemon=True)
        reader.start()
        try:
            root = psutil.Process(child.pid)
            when = ready.get(timeout=25)
            readings = []
            time.sleep(1.5)
            while (elapsed := time.monotonic()-when) < 5.5:
                readings.append((elapsed, mode, sample(root, len(readings)%5==0, usage)))
                time.sleep(.2)
            status = child.wait(timeout=10)
            reader.join(2)
            if (status or reader.is_alive() or len(readings)<2 or "elements" not in stages
                    or "engineOpenMs" not in stages or ("appModuleMs" in stages) != (mode=="empty")):
                raise RuntimeError("Incomplete WebView control " + mode)
            measured = summarize(dict(samples=readings, events=[]))["usage"][mode]
            if "host" not in measured["groups"]:
                raise RuntimeError("Unavailable host sample " + mode)
            pair[mode] = dict(timing=stages, **measured)
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
    Path("reports/shell.json").write_text(json.dumps(pair, indent=2))


def desktop_checks():
    # Windows TEMP usually lives under AppData, which the engine rejects.
    with tempfile.TemporaryDirectory(dir=Path("reports").resolve() if os.name == "nt" else None) as data:
        os.environ["XDG_DATA_HOME"] = data
        os.environ["PROBE_DB"] = str(Path(data)/"startup")
        runs = [run(i == 0) for i in range(int(sys.argv[2]))]
        # Keep measured starts even if a later feature or soak check fails.
        Path("reports/launches.json").write_text(json.dumps(runs))
        if len(runs) == 4 or os.getenv("TEST_INTERFACE"):
            os.environ["PROBE_DB"] = str(Path(data)/"feature")
            fixture = Path(data)/"Field notes"
            populate(fixture)
            for source, name in [("research","Local indexing handbook"), ("scan","Scanned worksheet")]:
                (fixture/(name+".pdf")).write_bytes(Path(f"fixtures/pdf/{source}.pdf").read_bytes())
            from office_fixture import archive, package
            office = {"Employment terms.docx":"docx","Budget forecast.xlsx":"xlsx","Architecture overview.pptx":"pptx"}
            for name,kind in office.items():
                parts=package(kind)
                if kind=="pptx":
                    # Keep the historical "distributed systems" ranking fixture unchanged.
                    path="ppt/slides/slide1.xml"
                    parts[path]=parts[path].replace("Distributed systems","Resilient storage")
                (fixture/name).write_bytes(archive(parts))
            stamp = datetime(2025,12,15,12).timestamp()
            os.utime(fixture/"Architecture overview.pptx",(stamp, stamp))
            policies = fixture.with_name("Policies")
            policies.mkdir()
            rules = policies / "Customer returns.md"
            rules.write_text("Refund policy for customer purchases and returns. Reimbursement is issued to the original card.")
            os.utime(rules,(stamp, stamp))
            for i in range(6):
                item = policies / f"Study {i+1:02}.png"
                item.write_bytes(Path(f"fixtures/visual/{i}.png").read_bytes())
                os.utime(item,(stamp,stamp))
            pictures={"Coastal tiles.png":"tiles.png","Morning study.jpg":"rotated.jpg","Glaze.png":"gradient.png","Sea glass.png":"alpha.png","Indigo.png":"near.png"}
            for name,source in pictures.items():
                (fixture/name).write_bytes(Path("fixtures/images",source).read_bytes())
            extra={"Browser confirmation.png":"light.png","Quarterly statement.pdf":"mixed.pdf"}
            for name,source in extra.items():
                (fixture/name).write_bytes(Path("fixtures/ocr",source).read_bytes())
            clips = ["Chime.wav","Pattern.webm"]
            for name in clips:
                (fixture/name).write_bytes(Path("fixtures/media",name).read_bytes())
            os.environ["OFFLINE_SEARCH_FIXTURE"]=str(fixture)
            Path("reports/interaction.json").unlink(missing_ok=True)
            usage=run(False)
            if not Path("reports/interaction.json").exists():
                raise RuntimeError("Native interaction failed")
            report=Path("reports/interaction.json")
            report.write_text(json.dumps({**json.loads(report.read_text()),"functionalRun":usage}))
            if len(runs) == 4:
                for name in ("Local indexing handbook","Scanned worksheet"):
                    (fixture/(name+".pdf")).unlink()
                for name in [*office,*pictures,*extra,*clips]:
                    (fixture/name).unlink()
                accounting = profile(sys.argv[1], data, fixture)
                shell_pair(sys.argv[1], data, accounting)


def main():
    # Independent temporary profile. Preserve any preceding failure even
    # when the launcher can still supply useful native verification.
    try:
        desktop_checks()
    finally:
        if int(sys.argv[2]) == 4:
            from launcher import run as probe_launcher
            probe_launcher(sys.argv[1], "--private-xvfb" in sys.argv)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        # Surface a safe breadcrumb even when the CI log service is unavailable.
        import traceback
        locations = [str(frame.lineno) for frame in traceback.extract_tb(error.__traceback__)
                     if frame.filename == __file__]
        print("NativeProbeError:", type(error).__name__, "lines", "/".join(locations), flush=True)
        raise
