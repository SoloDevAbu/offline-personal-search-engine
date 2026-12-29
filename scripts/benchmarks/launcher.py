"""Synthetic files and the real second WebView. Run only in the native test harness."""
import ctypes
import json
import os
from pathlib import Path
from queue import Queue, Empty
import subprocess
import sys
import tempfile
import threading
import time
import psutil
from desktop import sample
from summary import summarize

def inject(letter=False):
    # Only on a private Xvfb display or the dedicated hosted Windows runner.
    if sys.platform == "win32":
        key = ctypes.windll.user32.keybd_event
        for code in [17,18,74]:
            key(code,0,0,0)
        for code in [74,18,17]:
            key(code,0,2,0)
        return
    x = ctypes.CDLL("libX11.so.6")
    xt = ctypes.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    display = ctypes.c_void_p(x.XOpenDisplay(None))
    if not display:
        raise RuntimeError("No X server")
    try:
        keys = [x.XKeysymToKeycode(display,c) for c in ([ord("r")] if letter else [0xffe3,0xffe9,ord('j')])]
        for down,order in [(1,keys),(0,reversed(keys))]:
            for code in order:
                if not xt.XTestFakeKeyEvent(display,code,down,0):
                    raise RuntimeError("XTEST unavailable")
        x.XSync(display,0)
    finally:
        x.XCloseDisplay(display)

def measure(binary,base,metrics,enabled,keyboard):
    env = dict(os.environ, PROFILE_MODE="launcher-seed" if enabled is None else "launcher", PROBE_DB=str(base/"profile"),
               OFFLINE_SEARCH_FIXTURE=str(base/"Field notes"), XDG_DATA_HOME=str(base),
               HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1")
    if keyboard:
        env["PROBE_KEY"]="1"
    start = time.monotonic()
    child = subprocess.Popen([binary],stdout=subprocess.PIPE,text=True,env=env)
    root = psutil.Process(child.pid)
    events = Queue()
    def reader():
        for line in child.stdout:
            if line.startswith("SHOT "):
                events.put((time.monotonic(),line.split()[1:]))
    thread = threading.Thread(target=reader,daemon=True)
    thread.start()
    phase = "startup"
    traces = []
    timings = {k:[] for k in ["visible","focus","results","concurrent"]}
    count = focus = 0
    disposed = 0
    handoff = False
    hidden_at = None
    peak = None
    stamp = typed = None
    try:
        while child.poll() is None:
            now = time.monotonic()
            if now-start > 105:
                raise TimeoutError("Launcher probe timed out during "+phase)
            groups = sample(root,False,None)
            if groups and "host" in groups and all("rss" in g for g in groups.values()):
                total = sum(g["rss"] for g in groups.values())/1e6
                peak = max(peak or total,total)
            traces.append((now,phase,groups))
            try:
                at,tokens=events.get(timeout=.1)
            except Empty:
                continue
            label=tokens[0]
            print("session launcher",label,flush=True)
            if label in ("missingMain","failedHandoff","missedToggle","missedLetter"):
                raise RuntimeError("Launcher native interaction failed during "+label)
            if label in ("off","on"):
                assert (label=="on")==enabled
                metrics[label+"StartupMs"]=(at-start)*1000
                phase=label
            elif label in ("inject","trigger"):
                phase="active"
                if label=="inject":
                    assert keyboard
                    stamp=time.monotonic()
                    inject()
                else:
                    stamp=at
            elif label in ("panelVisible","inputReady"):
                timings["visible" if label=="panelVisible" else "focus"].append((at-stamp)*1000)
            elif label=="letter":
                assert keyboard and sys.platform=="linux"
                inject(True)
            elif label=="nativeFocus":
                focus+=1
            elif label=="typing":
                typed=at
            elif label=="panelResults":
                timings["results"].append((at-typed)*1000)
            elif label=="concurrent":
                timings["concurrent"].append(float(tokens[1]))
            elif label in ("launcher-light","launcher-dark") and sys.platform=="linux":
                subprocess.run(["import","-window","Offline Search Launcher","reports/"+label+".png"],check=True,timeout=4)
            elif label=="hidden":
                hidden_at=at
                count+=1
                phase="between"
            elif label=="recreated":
                phase=label
            elif label=="handoff":
                handoff=True
                phase="hidden"
            elif label=="panelDisposed":
                disposed+=1
                if disposed==1:
                    metrics["hiddenLifetimeMs"]=(at-hidden_at)*1000
                phase="disposed"
            elif label in ("recovered","saved","seeded"):
                phase=label
        assert child.returncode==0
        if enabled is None:
            assert phase=="seeded"
            return
        if not enabled:
            assert phase=="saved" and "offStartupMs" in metrics
        else:
            assert count==6 and handoff and disposed==2 and phase=="disposed"
            for name,values in timings.items():
                if name!="concurrent":
                    metrics["recreated"+name.title()+"Ms"]=values.pop()
                assert len(values)==6 and all(t>=0 for t in values)
                metrics["cold"+name.title()+"Ms"]=values[0]
                metrics["warm"+name.title()+"MaxMs"]=max(values[1:])
                metrics["warm"+name.title()+"MedianMs"]=sorted(values[1:])[2]
            metrics.update(cycles=count+1,focusObserved=focus,osActivation=int(keyboard),peakMB=peak)
        # Skip initial rendering/transition CPU in idle comparisons.
        starts={}
        steady=[(t,p,g) for t,p,g in traces if t-starts.setdefault(p,t)>=1.0]
        usage=summarize(dict(samples=steady,events=[]))["usage"]
        for name in (["on","hidden","recovered"] if enabled else ["off"]):
            group=usage.get(name,{}).get("groups",{})
            if "host" in group and all(set(g)==set(group) for _,phase,g in traces if phase==name):
                metrics[name+"MB"]=sum(g["rss"] for g in group.values())
                metrics[name+"Groups"]=len(group)
                if all(g["cpu"] is not None for g in group.values()):
                    metrics[name+"CpuPct"]=sum(g["cpu"] for g in group.values())
        Path("reports/launcher-"+("on" if enabled else "off")+".json").write_text(json.dumps(dict(samples=traces,usage=usage,timings=timings)))
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()

def run(binary,private):
    keyboard=(sys.platform=="linux" and private) or (sys.platform=="win32" and os.getenv("GITHUB_ACTIONS")=="true" and os.getenv("OS_INTERACTIONS")=="1")
    with tempfile.TemporaryDirectory(dir=Path("reports").resolve()) as tmp:
        base=Path(tmp)
        folder=base/"Field notes"
        folder.mkdir()
        for i,name in enumerate(["Customer experience","Design research","Operations","Market outlook","Team milestones","Project status"],1):
            source = {3:"office/Forecast.xlsx",4:"pdf/research.pdf",5:"office/Architecture.pptx"}.get(i)
            if source:
                (folder/f"{name} report {i}{Path(source).suffix}").write_bytes(Path("fixtures",source).read_bytes())
            else:
                ext="txt" if i==2 else "md"
                (folder/f"{name} report {i}.{ext}").write_text("Quarterly report for "+name.lower()+".")
        metrics={}
        for enabled in [None,False,True]:
            measure(binary,base,metrics,enabled,keyboard)
        Path("reports/launcher.json").write_text(json.dumps(metrics,indent=2))
        print("Launcher",metrics)

if __name__=="__main__":
    run(sys.argv[1],"--private-xvfb" in sys.argv)
