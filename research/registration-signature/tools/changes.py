"""Counts the lines of code that change in each crate of the scenario from one stage to the next.

Lines are compared after removing comments that take a whole line, doc comments and blank lines,
so that a count is code only. `+a -r` is what a line diff of the crate's src/lib.rs reports; a
changed line counts once on each side. A crate that a stage adds counts all its lines as added.

Also prints the size of stage s0 per crate and candidate, and the diff of candidate c's s0 against
candidate a's (the cost of writing the scenario in plugin form once).

Run from the workspace directory: python tools/changes.py [--show]
--show also prints the changed lines.
"""

import difflib
import os
import sys

CRATES = ["core", "mod-theme", "mod-logger", "mod-statusbar", "mod-clock", "mod-db",
          "mod-fetch", "mod-palette", "app"]
STAGES = ["s0-base", "s1-fallible", "s2-async", "s3-shared", "s4-disable"]


def code(path):
    if not os.path.exists(path):
        return None
    lines = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            stripped = line.strip()
            if not stripped or stripped.startswith("//"):
                continue
            lines.append(stripped)
    return lines


def diff(old, new):
    old = old or []
    new = new or []
    added, removed, shown = 0, 0, []
    for line in difflib.unified_diff(old, new, lineterm="", n=0):
        if line.startswith(("+++", "---", "@@")):
            continue
        if line.startswith("+"):
            added += 1
        elif line.startswith("-"):
            removed += 1
        shown.append(line)
    return added, removed, shown


def source(candidate, stage, crate):
    return code(os.path.join(candidate, stage, crate, "src", "lib.rs"))


def main():
    show = "--show" in sys.argv
    print("## Lines changed per stage (code lines; +added -removed)\n")
    print("| candidate | stage | " + " | ".join(CRATES) + " | total |")
    print("|---|---|" + "---|" * (len(CRATES) + 1))
    details = []
    for candidate in ("a", "b", "c"):
        for before, after in zip(STAGES, STAGES[1:]):
            cells, total_a, total_r = [], 0, 0
            for crate in CRATES:
                old, new = source(candidate, before, crate), source(candidate, after, crate)
                if old is None and new is None:
                    cells.append("")
                    continue
                a, r, shown = diff(old, new)
                total_a += a
                total_r += r
                if old is None:
                    cells.append(f"new {a}")
                elif a or r:
                    cells.append(f"+{a} -{r}")
                else:
                    cells.append("0")
                if shown:
                    details.append((candidate, after, crate, shown))
            print(f"| {candidate} | {after} | " + " | ".join(cells) + f" | +{total_a} -{total_r} |")
    print("\n## Size of s0 (code lines)\n")
    print("| candidate | " + " | ".join(CRATES[:5] + ["app"]) + " | total |")
    print("|---|" + "---|" * 7)
    for candidate in ("a", "b", "c"):
        sizes = [len(source(candidate, "s0-base", c) or []) for c in CRATES[:5] + ["app"]]
        print(f"| {candidate} | " + " | ".join(map(str, sizes)) + f" | {sum(sizes)} |")
    print("\n## c/s0 against a/s0 (the plugin form, once)\n")
    print("| crate | +added -removed |")
    print("|---|---|")
    for crate in CRATES[:5] + ["app"]:
        a, r, shown = diff(source("a", "s0-base", crate), source("c", "s0-base", crate))
        print(f"| {crate} | +{a} -{r} |")
        if show and shown:
            details.append(("c vs a", "s0-base", crate, shown))
    if show:
        print("\n## Changed lines\n")
        for candidate, stage, crate, shown in details:
            if len(shown) > 40:
                shown = shown[:40] + [f"... {len(shown) - 40} more"]
            print(f"### {candidate} {stage} {crate}")
            print("```diff")
            print("\n".join(shown))
            print("```")


if __name__ == "__main__":
    main()
