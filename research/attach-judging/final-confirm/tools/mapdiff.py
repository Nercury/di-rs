"""Compares the addresses of the functions in two linker map files (MSVC `/MAP`).

usage: python mapdiff.py <a.map> <b.map>

Prints one line: how many code symbols both maps name, how many of them lie at another address
in the second, and how many at another offset within a 64-byte cache line. Symbols are matched
by their full name, so a build whose symbol hashes differ (`-C metadata=..`) is compared on the
symbols that carry no such hash, the standard library's, and the line says how many those are.
"""

import re
import sys

entry = re.compile(r"\s*0001:[0-9a-f]{8}\s+(\S+)\s+([0-9a-f]{16})\s")


def load(path: str) -> dict[str, int]:
    table: dict[str, int] = {}
    for line in open(path, encoding="utf-8", errors="replace"):
        found = entry.match(line)
        if found:
            table.setdefault(found.group(1), int(found.group(2), 16))
    return table


first, second = load(sys.argv[1]), load(sys.argv[2])
common = [name for name in first if name in second]
moved = sum(1 for name in common if first[name] != second[name])
in_line = sum(1 for name in common if first[name] % 64 != second[name] % 64)
print(
    f"{len(common)} code symbols named in both maps (of {len(first)} and {len(second)}): {moved} at another address, "
    f"{in_line} at another offset within a 64-byte line"
)
