"""Summarizes the logs that timings.ps1 wrote (target/logs/timings/*.txt).

usage: python tools/summarize.py [--quiet-below N] target/logs/timings/<tag>-*.txt

Per program (the part of the file name between the tag and the pass number) and per number of
every `RESULT` line: the lowest, the median and the highest value over the runs, and how many
runs there were. For the comparisons (`RESULT versus use ..`, `RESULT versus-order use ..`) also
what each side adds to its floor and the difference of the two sides, run by run.

A run counts as quiet when the mean load of the machine while it ran was below N percent
(default 100: every run counts); `load_during_mean` is in the DONE line of every log. Times the
harness would not trust carry a `?` in the log and are left out.
"""

import re
import statistics
import sys
from collections import defaultdict

args = sys.argv[1:]
quiet_below = 100.0
if "--quiet-below" in args:
    at = args.index("--quiet-below")
    quiet_below = float(args[at + 1])
    del args[at : at + 2]

name_re = re.compile(r"[\\/]([a-z0-9]+)-([a-z0-9-]+)-(\d+)\.txt$")
field_re = re.compile(r"([a-z_]+)=(-?[\d.]+)(\??)(?=\s|$)")
values = defaultdict(lambda: defaultdict(list))  # program -> "result field" -> [value]
uses = defaultdict(list)  # program -> [(ours floor, ours, theirs floor, theirs, mean load, discarded)]
runs = defaultdict(int)
left_out = 0

for path in args:
    found = name_re.search(path)
    if not found:
        continue
    program = found.group(2)
    lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
    done = next((line for line in lines if line.startswith("DONE ")), "")
    load = re.search(r"load_during_mean=(-?[\d.]+)", done)
    load = float(load.group(1)) if load else -1.0
    order = re.search(r"rows=\[([^\]]*)\]", lines[0] if lines else "")
    if order and "theirs-first" in order.group(1):
        program += " theirs-first"
    if load >= quiet_below:
        left_out += 1
        continue
    runs[program] += 1
    discarded = re.search(r"(\d+) run\(s\) discarded", "\n".join(lines))
    discarded = int(discarded.group(1)) if discarded else -1
    for line in lines:
        if not line.startswith("RESULT "):
            continue
        words = line.split()
        # `RESULT versus use ..`, `RESULT emit hooks=1 ..`, `RESULT m4 ..`
        head = [word for word in words[1:] if "=" not in word or word.startswith(("hooks=", "order="))]
        result = " ".join(word for word in head if not word.startswith("order="))
        fields = {name: (float(value), mark) for name, value, mark in field_re.findall(line) if name != "hooks"}
        for name, (value, mark) in fields.items():
            if not mark:
                values[program][f"{result} {name}"].append(value)
        if result.endswith("use") and "attach_plain_ns" in fields and not any(mark for _, mark in fields.values()):
            row = [fields[name][0] for name in ("attach_plain_ns", "attach_ns", "components_plain_ns", "components_ns")]
            uses[program].append((*row, load, discarded))

if left_out:
    print(f"(left out {left_out} runs whose mean machine load was {quiet_below}% or more)")
for program in sorted(values):
    print(f"\n== {program}: {runs[program]} run(s)")
    for name, numbers in values[program].items():
        if len(set(numbers)) == 1:
            print(f"  {name:<42} {numbers[0]:g}")
        else:
            print(
                f"  {name:<42} min {min(numbers):7.2f}  median {statistics.median(numbers):7.2f}  max {max(numbers):7.2f}"
                f"  (n={len(numbers)})"
            )
    if uses[program]:
        print("  resize + render, run by run: attach over its floor | components over its floor | attach minus components")
        extras, differences = [], []
        for ours_floor, ours, theirs_floor, theirs, load, discarded in uses[program]:
            extras.append((ours - ours_floor, theirs - theirs_floor))
            differences.append(ours - theirs)
            print(
                f"    {ours - ours_floor:+6.2f} | {theirs - theirs_floor:+6.2f} | in time {ours - theirs:+5.2f}, in what"
                f" each adds {(ours - ours_floor) - (theirs - theirs_floor):+5.2f}   (load {load:.0f}%, {discarded} runs discarded)"
            )
        ours = [extra[0] for extra in extras]
        theirs = [extra[1] for extra in extras]
        print(
            f"    medians: attach {statistics.median(ours):+.2f}, components {statistics.median(theirs):+.2f},"
            f" attach minus components in time {statistics.median(differences):+.2f}"
        )
