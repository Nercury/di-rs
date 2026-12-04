"""Tabulates the output of threads.exe (target/logs/threads-*.txt).

    python tools/threads.py target/logs/threads-t1.txt [more logs]

Per workload and number of threads: for each flavour the fastest `ns_median` over the processes
(the median thread of the best run of a process), with the range over the processes in brackets
and the slowest thread of that best run. Then `shared - private`: what sharing one registry
costs against a registry per thread, which is the claim of the crate docs under "Threads".
"""
import re
import sys
from collections import defaultdict

line_re = re.compile(r"^THREADS (\S+)\s+(.+?)\s+threads=(\d+) ns_median=([\d.]+) ns_slowest=([\d.]+)")
data = defaultdict(list)  # (row, threads, flavour) -> [(median, slowest)]
rows, flavours, counts = [], [], []
steps = defaultdict(list)
current = None
for path in sys.argv[1:]:
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.strip()
        header = re.match(r"^THREADS --- (\d+) thread", line)
        if header:
            current = int(header.group(1))
            continue
        step = re.match(r"^THREADS multiplication step where this process runs: ([\d.]+) ns", line)
        if step and current is not None:
            steps[current].append(float(step.group(1)))
            continue
        found = line_re.match(line)
        if not found:
            if line.startswith("THREADS processors"):
                print(line)
            continue
        flavour, row, threads, median, slowest = found.groups()
        threads = int(threads)
        data[(row, threads, flavour)].append((float(median), float(slowest)))
        if row not in rows:
            rows.append(row)
        if flavour not in flavours:
            flavours.append(flavour)
        if threads not in counts:
            counts.append(threads)

for threads in counts:
    if steps[threads]:
        print(f"{threads} thread(s): multiplication step of the processes {min(steps[threads]):.2f} to {max(steps[threads]):.2f} ns")
print()
print("workload".ljust(18) + "threads".ljust(9) + "".join(flavour.ljust(30) for flavour in flavours) + "shared - private")
for row in rows:
    for threads in counts:
        line = row.ljust(18) + str(threads).ljust(9)
        best = {}
        for flavour in flavours:
            measured = data.get((row, threads, flavour))
            if not measured:
                line += "-".ljust(30)
                continue
            fastest = min(measured)
            best[flavour] = fastest[0]
            lo, hi = min(m[0] for m in measured), max(m[0] for m in measured)
            line += f"{fastest[0]:6.1f} [{lo:.1f}-{hi:.1f}] slowest {fastest[1]:.1f}".ljust(30)
        if "shared" in best and "private" in best:
            line += f"{best['shared'] - best['private']:+.1f} ns ({(best['shared'] / best['private'] - 1) * 100:+.1f}%)"
        print(line)
