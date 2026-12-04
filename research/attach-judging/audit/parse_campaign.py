"""Tabulates AUDIT lines of one or more campaign logs: per candidate, allocator mode and workload,
the fastest `best` over the passes (preferring unflagged measurements), with the range of the
bests and the flags seen."""
import re
import sys
from collections import defaultdict

CANDS = ["lean-erased", "components", "embedded-slot", "static"]
line_re = re.compile(
    r"^AUDIT (\S+) (\S+) (\S+) allocs=(\S+) bytes=(\S+) ns=([\d.]+) median=([\d.]+) worst=([\d.]+) "
    r"spread=([\d.]+)% attempts=(\d+) discarded=(\d+) (\S+)"
)

data = defaultdict(list)  # (cand, mode, name) -> [(best, median, spread, flag)]
counts = {}
order = []
extra = defaultdict(list)
for path in sys.argv[1:]:
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.strip().lstrip("﻿")
        m = line_re.match(line)
        if m:
            cand, mode, name, allocs, nbytes, ns, median, worst, spread, attempts, discarded, flag = m.groups()
            data[(cand, mode, name)].append((float(ns), float(median), float(spread), flag))
            if allocs != "-":
                counts[(cand, name)] = (allocs, nbytes)
            if name not in order:
                order.append(name)
        elif line.startswith(("AUDITSIZE", "AUDITREG", "AUDITABORT", "AUDITNOTE")):
            if line not in extra[line.split()[0]]:
                extra[line.split()[0]].append(line)

for mode in ("sys", "pool"):
    print(f"\n=== mode {mode}: fastest best over passes [range of bests] (flags) ===")
    print("workload".ljust(22) + "".join(c.ljust(34) for c in CANDS))
    for name in order:
        row = name.ljust(22)
        for cand in CANDS:
            runs = data.get((cand, mode, name))
            if not runs:
                row += "-".ljust(34)
                continue
            ok = [r for r in runs if r[3] == "ok"]
            pool = ok if ok else runs
            best = min(r[0] for r in pool)
            lo = min(r[0] for r in runs)
            hi = max(r[0] for r in runs)
            flags = "".join("." if r[3] == "ok" else ("s" if r[3] == "SPREAD" else "D") for r in runs)
            cell = f"{best:8.2f} [{lo:.1f}-{hi:.1f}] {flags}"
            row += cell.ljust(34)
        print(row)

print("\n=== allocation counts (create+drop) ===")
print("workload".ljust(22) + "".join(c.ljust(22) for c in CANDS))
for name in order:
    if any((c, name) in counts for c in CANDS):
        print(name.ljust(22) + "".join(("%s allocs / %s B" % counts.get((c, name), ("-", "-"))).ljust(22) for c in CANDS))

for key in ("AUDITSIZE", "AUDITREG", "AUDITNOTE", "AUDITABORT"):
    for line in extra.get(key, []):
        print(line)
