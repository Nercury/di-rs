"""Tables from the logs of timings.sh.

For every row the fastest value over the passes, and how far the slowest pass was from it. A
pass whose machine load before the program started was above --max-load is left out of that
program's rows.

Usage: python tools/tabulate.py target/logs/timings-*.txt [--max-load 25]
"""
import re
import sys
from collections import defaultdict

args = sys.argv[1:]
max_load = 1000.0
if '--max-load' in args:
    at = args.index('--max-load')
    max_load = float(args[at + 1])
    del args[at:at + 2]

single = defaultdict(list)   # (row, flavour) -> [ns]
threads = defaultdict(list)  # (row, flavour, threads) -> [(median, slowest)]
used = defaultdict(int)
for path in args:
    load = {}
    program = None
    for line in open(path, encoding='utf-8', errors='replace'):
        line = line.rstrip()
        found = re.match(r'LOAD before (\w+): ([\d.,]+)', line)
        if found:
            program = found.group(1)
            load[program] = float(found.group(2).replace(',', '.'))
            used[program] += load[program] <= max_load
            continue
        if program is None or load[program] > max_load:
            continue
        found = re.match(r'SINGLE (.+?)\s{2,}(\S+)\s+ns=\s*([\d.]+)', line)
        if found:
            single[(found.group(1).strip(), found.group(2))].append(float(found.group(3)))
        found = re.match(r'THREADS (\S+)\s+(.+?)\s+threads=(\d+) ns_median=([\d.]+) ns_slowest=([\d.]+)', line)
        if found:
            key = (found.group(2).strip(), found.group(1), int(found.group(3)))
            threads[key].append((float(found.group(4)), float(found.group(5))))

print(f'passes used: single {used["single"]}, threads {used["threads"]} of {len(args)} (max load {max_load:g}%)')
print()
print('SINGLE THREAD, one fast core: ns per iteration, fastest pass (slowest pass), difference to step1')
rows = []
for (row, flavour) in single:
    if row not in rows:
        rows.append(row)
for row in rows:
    base = min(single[(row, 'step1')])
    for (name, flavour), values in single.items():
        if name == row:
            print(f'  {row:<18} {flavour:<12} {min(values):7.2f} ({max(values):7.2f})  {min(values) - base:+6.2f}')
print()
print('THREADS, one compact core each: ns per iteration of the median thread, fastest pass (slowest thread of that pass)')
names = []
for (row, flavour, count) in threads:
    if (row, flavour) not in names:
        names.append((row, flavour))
print(f'  {"row":<17} {"flavour":<11}' + ''.join(f'{str(count) + " thr":>17}' for count in (1, 2, 4, 8)) + '   8 thr / 1 thr')
for (row, flavour) in names:
    cells, medians = [], {}
    for count in (1, 2, 4, 8):
        values = threads.get((row, flavour, count))
        if not values:
            cells.append(f'{"-":>17}')
            continue
        median, slowest = min(values)
        medians[count] = median
        cells.append(f'{median:8.1f} ({slowest:6.1f})')
    ratio = f'{medians[8] / medians[1]:6.2f}' if 1 in medians and 8 in medians else ''
    print(f'  {row:<17} {flavour:<11}' + ''.join(cells) + f'   {ratio}')
