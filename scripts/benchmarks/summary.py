"""Summarize supplementary timings, with raw traces retained beside them."""
from math import ceil
from statistics import mean


def distribution(values):
    ordered = sorted(values)
    return dict(n=len(values), avg=mean(values), **{
        f"p{p}": ordered[ceil(len(values)*p/100)-1] for p in (50, 95, 99)
    })


def summarize(data):
    phases = {}
    for stamp, phase, groups in data["samples"]:
        phases.setdefault(phase, []).append((stamp, groups))
    usage = {}
    for name, series in phases.items():
        if len(series) < 2:
            continue
        seconds = series[-1][0] - series[0][0]
        entry = dict(seconds=seconds, samples=len(series), groups={})
        for group in set.intersection(*(set(g) for _,g in series)):
            samples = [g[group] for _,g in series]
            def delta(key):
                return samples[-1].get(key,0) - samples[0].get(key,0)
            entry["groups"][group] = dict(
                cpu=100*delta("cpu")/seconds,
                cpuSeconds=delta("cpu"),
                reads=delta("reads") if "reads" in samples[0] else None,
                handles=samples[-1].get("handles"),
                processes=samples[-1].get("processes"),
                writes=delta("writes") if "writes" in samples[0] else None,
                threads=samples[-1]["threads"],
                **{key:mean(s[key] for s in samples if key in s)/1e6
                   for key in ("rss","pss","uss","private","footprint") if any(key in s for s in samples)})
        usage[name] = entry
    summary = dict(usage=usage)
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
