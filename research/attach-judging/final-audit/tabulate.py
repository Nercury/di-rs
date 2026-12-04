"""Tabulates the AUDIT lines of one or more logs of campaign.ps1 (target/logs/campaign-*.txt).

Per candidate, allocator mode and workload: the fastest `best` over the passes, taken from the
measurements the harness did not flag where there are any, with the range of all bests and one
character per pass ('.' unflagged, 's' the runs spread more than 10%, 'D' runs were kept although
the calibration around them was slow). Then the derived rows the audit reports: each create
variant against the hand-written floor of the same process, and the use-time overhead.

    python tabulate.py target/logs/campaign-q2.txt [more logs]

Runs that started while the machine was busy are left out when `--max-load N` is given: the
campaign writes the total CPU load it sampled before each run as a LOAD line.
"""
import re
import sys
from collections import defaultdict

CANDS = ["attach", "embedded-slot", "static", "components", "lean-erased"]
line_re = re.compile(
    r"^AUDIT (\S+) (\S+) (\S+) allocs=(\S+) bytes=(\S+) ns=([\d.]+) median=([\d.]+) worst=([\d.]+) "
    r"spread=([\d.]+)% attempts=(\d+) discarded=(\d+) (\S+)"
)
load_re = re.compile(r"^LOAD .* cpu_total_percent=([\d.,]+)")

args = sys.argv[1:]
max_load = None
if "--max-load" in args:
    at = args.index("--max-load")
    max_load = float(args[at + 1])
    del args[at : at + 2]

data = defaultdict(list)  # (cand, mode, name) -> [(best, median, flag)]
counts = {}
order = []
extra = defaultdict(list)
skipped = 0
for path in args:
    skip = False
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.strip().lstrip("﻿")
        load = load_re.match(line)
        if load:
            value = float(load.group(1).replace(",", "."))
            skip = max_load is not None and value > max_load
            skipped += skip
            continue
        if skip:
            continue
        m = line_re.match(line)
        if m:
            cand, mode, name, allocs, nbytes, ns, median, worst, spread, attempts, discarded, flag = m.groups()
            data[(cand, mode, name)].append((float(ns), float(median), flag))
            if allocs != "-":
                counts[(cand, name)] = (allocs, nbytes)
            if name not in order:
                order.append(name)
        elif line.startswith(("AUDITSIZE", "AUDITREG", "AUDITABORT", "AUDITNOTE", "AUDITRENDER")):
            if line not in extra[line.split()[0]]:
                extra[line.split()[0]].append(line)

if skipped:
    print(f"(left out {skipped} runs that started above {max_load}% total CPU load)")


def best(cand, mode, name):
    runs = data.get((cand, mode, name))
    if not runs:
        return None
    ok = [r for r in runs if r[2] == "ok"]
    return min(r[0] for r in (ok if ok else runs))


def cell(cand, mode, name):
    runs = data.get((cand, mode, name))
    if not runs:
        return "-"
    lo = min(r[0] for r in runs)
    hi = max(r[0] for r in runs)
    flags = "".join("." if r[2] == "ok" else ("s" if r[2] == "SPREAD" else "D") for r in runs)
    return f"{best(cand, mode, name):8.2f} [{lo:.1f}-{hi:.1f}] {flags}"


W = 31
for mode in ("sys", "pool"):
    if not any(key[1] == mode for key in data):
        continue
    print(f"\n=== mode {mode}: fastest best over passes [range of bests] (flags) ===")
    print("workload".ljust(20) + "".join(c.ljust(W) for c in CANDS))
    for name in order:
        print(name.ljust(20) + "".join(cell(c, mode, name).ljust(W) for c in CANDS))

    print(f"\n--- mode {mode}: derived ---")
    print("row".ljust(34) + "".join(c.ljust(18) for c in CANDS))

    def derived(label, f):
        row = label.ljust(34)
        for c in CANDS:
            try:
                value = f(c)
            except TypeError:
                value = None
            row += ("-" if value is None else value).ljust(18)
        print(row)

    for name in ("m0", "m1", "m2", "m3", "m4", "plain"):
        derived(
            f"{name} / floor (x), - floor (ns)",
            lambda c, name=name: f"{best(c, mode, name) / best(c, mode, 'floor'):.2f}x {best(c, mode, name) - best(c, mode, 'floor'):+.1f}",
        )
    derived("m4 / plain", lambda c: f"{best(c, mode, 'm4') / best(c, mode, 'plain'):.2f}x")
    derived("m0 - bare-window (ns)", lambda c: f"{best(c, mode, 'm0') - best(c, mode, 'bare-window'):+.2f}")
    derived("m1 - bare-window (ns)", lambda c: f"{best(c, mode, 'm1') - best(c, mode, 'bare-window'):+.2f}")
    derived("m1 - m0 (ns)", lambda c: f"{best(c, mode, 'm1') - best(c, mode, 'm0'):+.2f}")
    derived(
        "unmodded-small - bare (ns)",
        lambda c: f"{best(c, mode, 'unmodded-small') - best(c, mode, 'unmodded-small-bare'):+.2f}",
    )
    derived("resize: plain -> di (ns)", lambda c: f"{best(c, mode, 'plain-resize'):.2f} -> {best(c, mode, 'di-resize'):.2f}")
    derived("render: di - plain (ns)", lambda c: f"{best(c, mode, 'di-render') - best(c, mode, 'plain-render'):+.1f}")
    derived("use: di - plain (ns)", lambda c: f"{best(c, mode, 'di-use') - best(c, mode, 'plain-use'):+.1f}")
    derived("use: di - floor-use (ns)", lambda c: f"{best(c, mode, 'di-use') - best(c, mode, 'floor-use'):+.1f}")
    derived("usebuf: di - plain (ns)", lambda c: f"{best(c, mode, 'di-usebuf') - best(c, mode, 'plain-usebuf'):+.1f}")
    derived("resize+render parts: di - plain", lambda c: f"{best(c, mode, 'di-resize') + best(c, mode, 'di-render') - best(c, mode, 'plain-resize') - best(c, mode, 'plain-render'):+.1f}")

print("\n=== allocation counts (create+drop) ===")
print("workload".ljust(20) + "".join(c.ljust(22) for c in CANDS))
for name in order:
    if any((c, name) in counts for c in CANDS):
        print(name.ljust(20) + "".join(("%s allocs / %s B" % counts.get((c, name), ("-", "-"))).ljust(22) for c in CANDS))

for key in ("AUDITSIZE", "AUDITREG", "AUDITRENDER", "AUDITNOTE", "AUDITABORT"):
    for line in extra.get(key, []):
        print(line)
