"""Puts the logs that campaign.ps1 wrote side by side: target/logs/campaign-<tag>-<side>.txt.

usage: python tools/sides.py <tag> [--max-load N]

One column per side (after, before, components) and allocator mode (sys, pool). The rule for a
cell is the one of ../final-audit/tabulate.py: the fastest `best` over the passes, from the
measurements the harness did not flag where there are any; behind it the range of all bests and
how many there were. Runs that started above N percent total CPU load are left out.
"""

import re
import sys
from collections import defaultdict

args = sys.argv[1:]
max_load = None
if "--max-load" in args:
    at = args.index("--max-load")
    max_load = float(args[at + 1])
    del args[at : at + 2]
tag = args[0]
SIDES = ["after", "before", "components"]
line_re = re.compile(r"^AUDIT (\S+) (\S+) (\S+) allocs=(\S+) bytes=(\S+) ns=([\d.]+) .* (\S+)$")
load_re = re.compile(r"^LOAD .* cpu_total_percent=([\d.,]+)")

data = defaultdict(list)  # (side, mode, name) -> [(ns, flag)]
counts = {}
order = []
skipped = defaultdict(int)
for side in SIDES:
    try:
        lines = open(f"target/logs/campaign-{tag}-{side}.txt", encoding="utf-8", errors="replace").read().splitlines()
    except FileNotFoundError:
        continue
    skip = False
    for raw in lines:
        line = raw.strip().lstrip("﻿")
        load = load_re.match(line)
        if load:
            skip = max_load is not None and float(load.group(1).replace(",", ".")) > max_load
            skipped[side] += skip
            continue
        found = line_re.match(line)
        if found and not skip:
            _, mode, name, allocs, nbytes, ns, flag = found.groups()
            data[(side, mode, name)].append((float(ns), flag))
            if allocs != "-":
                counts[(side, name)] = f"{allocs}/{nbytes}"
            if name not in order:
                order.append(name)


def best(side, mode, name):
    runs = data.get((side, mode, name))
    if not runs:
        return None
    unflagged = [ns for ns, flag in runs if flag == "ok"]
    return min(unflagged if unflagged else [ns for ns, _ in runs])


def cell(side, mode, name):
    runs = data.get((side, mode, name))
    if not runs:
        return "-"
    values = [ns for ns, _ in runs]
    return f"{best(side, mode, name):7.2f} [{min(values):.1f}-{max(values):.1f}] n={len(values)}"


print("runs left out for load: " + ", ".join(f"{side} {skipped[side]}" for side in SIDES))
for mode in ("sys", "pool"):
    print(f"\n=== mode {mode} ===")
    print("workload".ljust(22) + "".join(side.ljust(30) for side in SIDES) + "allocs/bytes (after, before, components)")
    for name in order:
        allocated = ", ".join(counts.get((side, name), "-") for side in SIDES)
        print(name.ljust(22) + "".join(cell(side, mode, name).ljust(30) for side in SIDES) + allocated)

    def derived(label, formula):
        row = label.ljust(34)
        for side in SIDES:
            try:
                row += formula(side).ljust(18)
            except TypeError:
                row += "-".ljust(18)
        print(row)

    print(f"--- mode {mode}: derived ---")
    derived("m4 / floor", lambda s: f"{best(s, mode, 'm4') / best(s, mode, 'floor'):.2f}x")
    derived("m4 / plain", lambda s: f"{best(s, mode, 'm4') / best(s, mode, 'plain'):.2f}x")
    derived("resize: plain -> di", lambda s: f"{best(s, mode, 'plain-resize'):.2f} -> {best(s, mode, 'di-resize'):.2f}")
    derived("render: di - plain", lambda s: f"{best(s, mode, 'di-render') - best(s, mode, 'plain-render'):+.1f}")
    derived("use: di - plain", lambda s: f"{best(s, mode, 'di-use') - best(s, mode, 'plain-use'):+.1f}")
    derived("use: di - floor-use", lambda s: f"{best(s, mode, 'di-use') - best(s, mode, 'floor-use'):+.1f}")
    derived("use: di (time)", lambda s: f"{best(s, mode, 'di-use'):.1f}")
