"""Puts the crate beside the research build, from one or more logs of campaign.ps1.

    python tools/compare.py target/logs/campaign-a1.txt [more logs] [--max-load N]

For each allocator mode and workload, and for each of the two builds in each link layout: the
fastest `best` over the passes, taken from the measurements the harness did not flag where there
are any. Then, per build, the range of those values over the layouts: the same source linked at
other addresses, which is what the harness cannot tell from a change. The crate and the research
build are called `same` where their ranges overlap or lie within `--tolerance` nanoseconds
(default 0.3) of each other, and the gap between the ranges is printed where they do not.

The rows `floor*` and `title-only` run the same hand-written code in both executables: what
they differ by is what two executables differ by on this machine when nothing was changed.

Runs that started on a busy machine, or ran on one, are left out with `--max-load N`: the
campaign writes the total CPU load it sampled before each run as a LOAD line and the mean while
the run lasted as a DURING line. The runs that were left out are listed.
"""
import re
import sys
from collections import defaultdict

line_re = re.compile(
    r"^AUDIT (\S+) (\S+) (\S+) allocs=(\S+) bytes=(\S+) ns=([\d.]+) median=([\d.]+) worst=([\d.]+) "
    r"spread=([\d.]+)% attempts=(\d+) discarded=(\d+) (\S+)"
)
run_re = re.compile(r"^RUN pass=(\d+) build=(\S+) layout=(\S+) mode=--(\S+) priming=(\d+) try=(\d+)")
load_re = re.compile(r"^LOAD .* cpu_total_percent=([\d.,]+)")
during_re = re.compile(r"^DURING .* cpu_total_mean=([\d.,]+) cpu_total_max=([\d.,]+)(?: sibling_mean=([\d.,]+) sibling_max=([\d.,]+))?")

args = sys.argv[1:]


def option(name, default):
    if name in args:
        at = args.index(name)
        value = float(args[at + 1])
        del args[at : at + 2]
        return value
    return default


max_load = option("--max-load", None)
max_sibling = option("--max-sibling", None)
tolerance = option("--tolerance", 0.3)

# One entry per started process.
runs = []
for path in args:
    current = None
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.strip().lstrip("﻿")
        started = run_re.match(line)
        if started:
            passno, build, layout, mode, priming, attempt = started.groups()
            current = {
                "log": path, "pass": int(passno), "build": build, "layout": layout, "mode": mode,
                "priming": int(priming), "try": int(attempt), "load": None, "during": None, "during_max": None,
                "sibling": None, "sibling_max": None, "rows": [], "extra": [], "aborted": False,
            }
            runs.append(current)
            continue
        if current is None:
            continue
        load = load_re.match(line)
        if load:
            current["load"] = float(load.group(1).replace(",", "."))
            continue
        during = during_re.match(line)
        if during:
            current["during"] = float(during.group(1).replace(",", "."))
            current["during_max"] = float(during.group(2).replace(",", "."))
            if during.group(3):
                current["sibling"] = float(during.group(3).replace(",", "."))
                current["sibling_max"] = float(during.group(4).replace(",", "."))
            continue
        row = line_re.match(line)
        if row:
            cand, mode, name, allocs, nbytes, ns, median, worst, spread, attempts, discarded, flag = row.groups()
            current["rows"].append((name, allocs, nbytes, float(ns), float(median), flag))
        elif line.startswith("AUDITABORT"):
            current["aborted"] = True
            current["extra"].append(line)
        elif line.startswith(("AUDITSIZE", "AUDITREG", "AUDITNOTE", "AUDITRENDER", "AUDITCAL")):
            current["extra"].append(line)


def trusted(run):
    # A process that gave up because the system heap went slow (AUDITABORT) keeps the rows it
    # printed before: each was measured between calibrations that were still fast.
    if max_sibling is not None and (run["sibling"] or 0) > max_sibling:
        return False
    if max_load is None:
        return True
    return (run["load"] or 0) <= max_load and (run["during"] or 0) <= max_load


data = defaultdict(list)  # (build, layout, mode, name) -> [(best, median, flag)]
counts = defaultdict(set)  # (build, name) -> {(allocs, bytes)}
order = []
extra = defaultdict(set)  # build -> lines
left_out = []
cal = defaultdict(list)
for run in runs:
    for line in run["extra"]:
        if line.startswith("AUDITCAL"):
            found = re.search(r"fastest_mul_per_1000=([\d.]+) fastest_pair_ns=([\d.]+)", line)
            if found:
                cal[(run["build"], run["mode"])].append((float(found.group(1)), float(found.group(2))))
        else:
            extra[run["build"]].add(line)
    if not trusted(run):
        left_out.append(run)
        continue
    for name, allocs, nbytes, ns, median, flag in run["rows"]:
        data[(run["build"], run["layout"], run["mode"], name)].append((ns, median, flag))
        if allocs != "-":
            counts[(run["build"], name)].add((allocs, nbytes))
        if name not in order:
            order.append(name)

builds = ["research", "crate"]
layouts = sorted({key[1] for key in data}, key=lambda name: (name != "plain", name))
modes = [mode for mode in ("sys", "pool") if any(key[2] == mode for key in data)]

limits = " ".join(f"{name} {value}" for name, value in (("--max-load", max_load), ("--max-sibling", max_sibling)) if value is not None)
print(f"runs: {len(runs)} processes, {len(left_out)} left out" + (f" ({limits})" if limits else ""))
for run in left_out:
    why = f"load before {run['load']}%, mean while running {run['during']}%, the other processor of the core {run['sibling']}%"
    print(f"  left out: pass {run['pass']} {run['build']}-{run['layout']} {run['mode']}: {why}")
aborted = [run for run in runs if run["aborted"]]
if aborted:
    by_build = ", ".join(f"{build} {sum(1 for run in aborted if run['build'] == build)}" for build in ("research", "crate"))
    print(f"processes that stopped early because the system heap went slow (their rows up to there are kept): {len(aborted)} ({by_build})")
loads = [run["load"] for run in runs if run["load"] is not None]
durings = [run["during"] for run in runs if run["during"] is not None]
siblings = [run["sibling"] for run in runs if run["sibling"] is not None]
if loads:
    print(f"total CPU load before a run: {min(loads):.1f} to {max(loads):.1f}%" + (f"; mean while a run lasted: {min(durings):.1f} to {max(durings):.1f}%" if durings else ""))
if siblings:
    worst = max(run["sibling_max"] for run in runs if run["sibling_max"] is not None)
    print(f"load of the other processor of the pinned core while a run lasted: mean {min(siblings):.1f} to {max(siblings):.1f}%, highest sample {worst:.1f}%")
flagged = defaultdict(int)
for run in runs:
    for row in run["rows"]:
        flagged[row[5]] += 1
print("measurements by the flag of the harness: " + ", ".join(f"{flag} {count}" for flag, count in sorted(flagged.items())))
for (build, mode), values in sorted(cal.items()):
    muls = [value[0] for value in values]
    pairs = [value[1] for value in values]
    print(f"calibration {build} {mode}: 1000 multiply steps {min(muls):.1f} to {max(muls):.1f} ns; an allocation pair {min(pairs):.2f} to {max(pairs):.2f} ns")


def best(build, layout, mode, name):
    measured = data.get((build, layout, mode, name))
    if not measured:
        return None
    ok = [m for m in measured if m[2] == "ok"]
    return min(m[0] for m in (ok if ok else measured))


def flags(build, layout, mode, name):
    measured = data.get((build, layout, mode, name), [])
    return "".join("." if m[2] == "ok" else ("s" if m[2] == "SPREAD" else "D") for m in measured)


def spans(mode, value_of):
    """(lo, hi) over the layouts for each build, from value_of(build, layout)."""
    result = {}
    for build in builds:
        values = [value_of(build, layout) for layout in layouts]
        values = [value for value in values if value is not None]
        result[build] = (min(values), max(values)) if values else None
    return result


def verdict(span):
    old, new = span["research"], span["crate"]
    if old is None or new is None:
        return "-"
    gap = max(new[0] - old[1], old[0] - new[1])
    if gap <= tolerance:
        return "same"
    return f"crate {'+' if new[0] > old[1] else '-'}{gap:.2f}"


def fmt(span, digits=2):
    if span is None:
        return "-"
    lo, hi = span
    return f"{lo:.{digits}f}" if abs(hi - lo) < 0.005 else f"{lo:.{digits}f}..{hi:.{digits}f}"


differing = []
for mode in modes:
    print(f"\n=== mode {mode}: fastest best over the passes, per layout ({', '.join(layouts)}); one character per pass: . ok, s spread, D doubtful ===")
    header = "workload".ljust(20) + "".join(f"research-{layout}".ljust(18) for layout in layouts) + "".join(f"crate-{layout}".ljust(18) for layout in layouts)
    print(header + "research".ljust(16) + "crate".ljust(16) + "crate against research")
    for name in order:
        row = name.ljust(20)
        for build in builds:
            for layout in layouts:
                value = best(build, layout, mode, name)
                cell = "-" if value is None else f"{value:7.2f} {flags(build, layout, mode, name)}"
                row += cell.ljust(18)
        span = spans(mode, lambda build, layout, name=name: best(build, layout, mode, name))
        result = verdict(span)
        if result not in ("same", "-"):
            differing.append((mode, name, result))
        print(row + fmt(span["research"]).ljust(16) + fmt(span["crate"]).ljust(16) + result)

    print(f"\n--- mode {mode}: derived, range over the layouts ---")
    print("row".ljust(44) + "research".ljust(18) + "crate".ljust(18) + "crate against research")

    def derived(label, f, digits=2):
        def value_of(build, layout):
            try:
                return f(lambda name: best(build, layout, mode, name))
            except TypeError:
                return None

        span = spans(mode, value_of)
        result = verdict(span)
        if result not in ("same", "-"):
            differing.append((mode, label, result))
        print(label.ljust(44) + fmt(span["research"], digits).ljust(18) + fmt(span["crate"], digits).ljust(18) + result)

    derived("m4 / plain (times)", lambda b: b("m4") / b("plain"))
    derived("m4 / floor (times)", lambda b: b("m4") / b("floor"))
    derived("m4 - plain (ns)", lambda b: b("m4") - b("plain"))
    derived("m0 - bare-window (ns): the miss", lambda b: b("m0") - b("bare-window"))
    derived("m1 - bare-window (ns): a patch", lambda b: b("m1") - b("bare-window"))
    derived("m2 - bare-window (ns): one child", lambda b: b("m2") - b("bare-window"))
    derived("unmodded-small - bare (ns)", lambda b: b("unmodded-small") - b("unmodded-small-bare"))
    derived("resize: di - plain (ns)", lambda b: b("di-resize") - b("plain-resize"))
    derived("render: di - plain (ns)", lambda b: b("di-render") - b("plain-render"))
    derived("use: di - plain (ns)", lambda b: b("di-use") - b("plain-use"))
    derived("usebuf: di - plain (ns)", lambda b: b("di-usebuf") - b("plain-usebuf"))
    derived("emit with hooks: emit-1 - per hook (ns)", lambda b: b("emit-1") - (b("emit-3") - b("emit-1")) / 2)
    derived("per hook: (emit-3 - emit-1) / 2 (ns)", lambda b: (b("emit-3") - b("emit-1")) / 2)
    derived("per hook, mut: (emitmut-3 - emitmut-1) / 2", lambda b: (b("emitmut-3") - b("emitmut-1")) / 2)
    derived("a child passed: (emit-slot7 - emit-1) / 7", lambda b: (b("emit-slot7") - b("emit-1")) / 7)

print("\n=== allocations and bytes of one create+drop (exact; the same in every layout and pass) ===")
print("workload".ljust(22) + "research".ljust(24) + "crate".ljust(24) + "verdict")
alloc_mismatch = []
for name in order:
    if not any((build, name) in counts for build in builds):
        continue
    cells = []
    for build in builds:
        seen = sorted(counts.get((build, name), set()))
        cells.append(" | ".join(f"{allocs} allocs / {nbytes} B" for allocs, nbytes in seen) or "-")
    # The floor and the bare window are not di: they are compared like the rest, as a control.
    same = cells[0] == cells[1] and " | " not in cells[0]
    if not same:
        alloc_mismatch.append(name)
    print(name.ljust(22) + cells[0].ljust(24) + cells[1].ljust(24) + ("identical" if same else "DIFFERENT"))
print("allocation counts: " + ("identical in both builds" if not alloc_mismatch else f"DIFFERENT for {alloc_mismatch}"))

for build in builds:
    for line in sorted(extra[build]):
        print(f"[{build}] {line}")

print("\n=== summary ===")
if differing:
    print(f"rows where the ranges of the two builds do not overlap within {tolerance} ns:")
    for mode, name, result in differing:
        print(f"  {mode} {name}: {result} ns")
else:
    print(f"every row: the ranges of the two builds overlap within {tolerance} ns")
