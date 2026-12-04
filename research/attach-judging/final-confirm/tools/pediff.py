"""Counts the bytes in which two Windows executables differ, per section.

usage: python pediff.py <a.exe> <b.exe>

Prints one line: the total, and for each section of the first file the number of differing
bytes. Two links of the same object code differ in the time stamps of the header and of the
debug directory and in the identifier of the debug file, about twenty bytes outside `.text`;
executables whose functions lie at other addresses differ in `.text`.
"""

import struct
import sys


def sections(data: bytes) -> list[tuple[str, int, int]]:
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count = struct.unpack_from("<H", data, pe + 6)[0]
    optional = struct.unpack_from("<H", data, pe + 20)[0]
    offset = pe + 24 + optional
    found = []
    for _ in range(count):
        name = data[offset : offset + 8].rstrip(b"\0").decode()
        raw_size, raw_start = struct.unpack_from("<II", data, offset + 16)
        found.append((name, raw_start, raw_size))
        offset += 40
    return found


def main() -> None:
    first = open(sys.argv[1], "rb").read()
    second = open(sys.argv[2], "rb").read()
    length = min(len(first), len(second))
    differing = [index for index in range(length) if first[index] != second[index]]
    parts = []
    covered = 0
    for name, start, size in sections(first):
        inside = sum(1 for index in differing if start <= index < start + size)
        covered += inside
        parts.append(f"{name} {inside}")
    parts.append(f"headers {len(differing) - covered}")
    sizes = f"{len(first)} bytes" if len(first) == len(second) else f"{len(first)} and {len(second)} bytes"
    print(f"{len(differing)} of {sizes} differ: " + ", ".join(parts))


main()
