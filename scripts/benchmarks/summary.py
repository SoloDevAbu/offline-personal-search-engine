"""Summarize supplementary timings, with raw traces retained beside them."""
from math import ceil
from statistics import mean


def distribution(values):
    ordered = sorted(values)
    return dict(n=len(values), avg=mean(values), **{
        f"p{p}": ordered[ceil(len(values)*p/100)-1] for p in (50, 95, 99)
    })


def retention(data, usage):
    """Compare mean recovery windows 4–5 to 0–1 with consistent groups."""
    result = {}
    recoveries = [usage.get("recover"+str(i), {}).get("groups", {}) for i in range(6)]
    groups = set(recoveries[0])
    if "host" in groups and all(set(row) == groups for row in recoveries):
        for key in ("rss", "uss", "pss", "private", "footprint"):
            if all(row[group].get(key) is not None for row in recoveries for group in groups):
                values = [sum(row[group][key] for group in groups) for row in recoveries]
                result[key+"EarlyMB"] = mean(values[:2])
                result[key+"LateMB"] = mean(values[-2:])
                result[key+"DeltaMB"] = result[key+"LateMB"] - result[key+"EarlyMB"]
    if "lifecycle" in data:
        views = data["lifecycle"]
        for prefix, rows in [("recovery", data["events"]), ("preview", views["previews"])]:
            result[prefix+"Cycles"] = len(rows)
            result[prefix+"MaxRows"] = max(r["rows"] for r in rows)
            for key in ("elements", "heapMB"):
                if all(key in row for row in rows):
                    result[prefix+"Delta_"+key] = rows[-1][key] - rows[0][key]
        if "visibility" in views:
            result["hiddenEvents"] = views["visibility"].get("hidden", 0)
        if "controller" in data:
            result["controllerHides"] = data["controller"].count(True)
            result["controllerShows"] = data["controller"].count(False)
        result["idleAppRenders"] = views["idle"].get("appRender", 0)
        result["idleSnapshots"] = views["idle"].get("snapshot", 0)
        result["idleRenders"] = views["idle"].get("render", 0)
        result["idleListRenders"] = views["idle"].get("listRender", 0)
        result["idleSearches"] = views["idle"].get("dispatch", 0)
        result["minimizedDuringIndex"] = int(data["hiddenIndex"])
        result["recordsBeforeRestore"] = data["hiddenIndexTotal"]
    return result


def summarize(data):
    phases = {}
    for stamp, phase, groups in data["samples"]:
        phases.setdefault(phase, []).append((stamp, groups))
    # Retain all raw phases. Also report identical interior intervals for live
    # comparisons. Boundary ticks can straddle a screenshot or view transition.
    for name in ("liveOff", "liveOn", "liveRecovery"):
        if name in phases:
            series = phases[name]
            start = series[0][0]
            phases[name+"Idle"] = [(t, g) for t, g in series if .5 <= t-start <= 7.25]
    # Keep the full post-restore reading. Show an equal-time split as a
    # diagnostic for work continuing briefly after the last UI interaction.
    if "restoredIdle" in phases:
        series = phases["restoredIdle"]
        middle = (series[0][0] + series[-1][0]) / 2
        pivot = min(range(len(series)), key=lambda i: abs(series[i][0]-middle))
        phases["restoredFirst"] = series[:pivot+1]
        phases["restoredSecond"] = series[pivot:]
    usage = {}
    for name, series in phases.items():
        if len(series) < 2:
            continue
        seconds = series[-1][0] - series[0][0]
        if seconds <= 0:
            continue
        entry = dict(seconds=seconds, samples=len(series), groups={})
        for group in set.intersection(*(set(g) for _,g in series)):
            samples = [g[group] for _,g in series]
            if any(not s.get("processes") or any(s.get(k) is None for k in
                   ("threads","rss","cpu")) for s in samples):
                continue
            def delta(key):
                # A group losing a member cannot yield a valid cumulative delta.
                if any(s.get(key) is None for s in samples):
                    return None
                if any(b.get("members") != a.get("members") or b["processes"] != a["processes"] or b[key] < a[key]
                       for a,b in zip(samples,samples[1:])):
                    return None
                return samples[-1][key] - samples[0][key]
            cpu = delta("cpu")
            entry["groups"][group] = dict(
                cpu=100*cpu/seconds if cpu is not None else None,
                cpuSeconds=cpu,
                reads=delta("reads") if "reads" in samples[0] else None,
                handles=samples[-1].get("handles"),
                processes=samples[-1].get("processes"),
                writes=delta("writes") if "writes" in samples[0] else None,
                threads=samples[-1]["threads"],
                **{key:mean(s[key] for s in samples if s.get(key) is not None)/1e6
                   for key in ("rss","pss","uss","private","footprint") if any(s.get(key) is not None for s in samples)})
        usage[name] = entry
    summary = dict(usage=usage)
    if "recover0" in phases or "lifecycle" in data:
        summary["retention"] = retention(data, usage)
    events = data["events"]
    for event in events:
        if "intervals" in event:
            values = event["intervals"]
            summary[event["name"]] = dict(**distribution(values),
                over25=sum(v>25 for v in values), long50=sum(v>50 for v in values),
                **event["counts"])
    samples = [s for e in events if "samples" in e for s in e["samples"]]
    if samples:
        if len(samples) != 24:
            raise RuntimeError("Incomplete search sequence")
        for key, column in zip(("dispatch","ipc","present","total"),zip(*samples)):
            summary[key] = distribution(column)
        rows = [q for q in data["sql"] if q[0].startswith("search")]
        summary["database"] = distribution([q[1] for q in rows])
        summary["rust"] = distribution([q[2] for q in rows])
        if all(len(q)>3 for q in rows):
            summary["serialize"] = distribution([q[3] for q in rows])
            summary["scheduleAndWait"] = distribution([q[2]-q[1] for q in rows])
    return summary
